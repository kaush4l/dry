//! topcoat_page.rs: the page as HTML from a server (Topcoat). The engine runs on the server, on a
//! thread of its own for each request, so the server keeps answering while the model thinks.
//!
//! ```text
//! GET  /                    settings: the model, and a chat to start
//! POST /start               the settings kept, the chat made, and opened
//! GET  /chat/{name}         the chat, and beside it what the model would be sent now
//! GET  /chat/{name}?said=…  the same, with what is typed as the quest: the prompt before it is sent
//! POST /chat/{name}/send    one request; then the chat again, with every step it took
//! GET  /style.css           the page's one style sheet
//! ```

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use engine::{Role, Store};
use engine::inference::local::models;
use topcoat::{
    Error, Result,
    context::{Cx, context},
    router::{
        Router,
        content::Form,
        error::{SeeOther, see_other},
        header, page, path_param,
        response::IntoResponse,
        route,
    },
    view::{View, view},
};

use chat::{CHAT, CONTEXTS, REASONING, Sent, Settings};

path_param!(name);

pub const PORT: u16 = 8170;

struct App {
    files: Arc<dyn Store>,
    tools: engine::Toolbox,
    /// What the last request of each chat did, shown once under its reply.
    last: Mutex<HashMap<String, Sent>>,
}

fn app(cx: &Cx) -> Arc<App> {
    context::<Arc<App>>(cx).clone()
}

/// Work that waits (the model, its tokenizer, the disk) runs on a thread of its own.
async fn waiting<T: Send + 'static>(work: impl FnOnce() -> std::result::Result<T, engine::Error> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(work).await.map_err(Error::msg)?.map_err(|e| Error::msg(e.to_string()))
}

#[tokio::main]
pub async fn main() {
    let app = Arc::new(App { files: chat::kept(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app")), tools: crate::tools(), last: Mutex::default() });
    let router = Router::builder().with(app).page(settings_page).route(start).page(chat_page).route(send).route(style).build();
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", PORT)).await.unwrap_or_else(|e| panic!("127.0.0.1:{PORT}: {e}"));
    println!("dry chat (Topcoat) on http://127.0.0.1:{PORT}");
    let stopping = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    topcoat::serve_until(listener, router, stopping).await.expect("serve");
}

#[page("/")]
async fn settings_page(cx: &Cx) -> Result<impl View> {
    let files = app(cx).files.clone();
    let (settings, listed) = waiting(move || {
        let settings = chat::settings(&files)?;
        let listed = pollster::block_on(models(&settings.base));
        Ok((settings, listed))
    })
    .await?;
    let engines: Vec<(String, String)> = chat::agents(&app(cx).files).into_iter().map(|name| (format!("/chat/{name}"), name)).collect();
    let mut names = listed.clone();
    if !names.contains(&settings.model) {
        names.insert(0, settings.model.clone());
    }
    let options: Vec<(String, bool)> = names.into_iter().map(|model| (model.clone(), model == settings.model)).collect();
    let reasoning: Vec<(&str, bool)> = REASONING.iter().map(|level| (*level, *level == settings.reasoning)).collect();
    let contexts: Vec<(&str, bool)> = CONTEXTS.iter().map(|(name, _)| (*name, *name == settings.context)).collect();
    let reached = if listed.is_empty() { format!("Could not reach {}. Is oMLX running?", settings.base) } else { format!("Reached {}: {} models.", settings.base, listed.len()) };
    Ok(view! {
        <!DOCTYPE html>
        <html>
            <head>
                <meta charset="utf-8" />
                <title>"dry · settings"</title>
                <link rel="stylesheet" href="/style.css" />
            </head>
            <body>
                <header><b>"dry"</b> <span class="grow"></span> <span class="pill">(settings.model.clone())</span> <span class="pill">"Topcoat"</span></header>
                <form class="settings" method="post" action="/start">
                    <section class="card">
                        <h2>"Model"</h2>
                        <p>"Kept in app/settings.md. Glimmer on the local oMLX server is the default."</p>
                        <label>"Server" <input name="base" value=(settings.base.clone()) /></label>
                        <label>"Model" <select name="model"> for (model, picked) in options { <option value=(model.clone()) selected=(picked)>(model)</option> } </select></label>
                        <div class="row">
                            <label>"Reasoning" <select name="reasoning"> for (level, picked) in reasoning { <option value=(level) selected=(picked)>(level)</option> } </select></label>
                            <label>"Most tokens in an answer" <input name="max_tokens" type="number" value=(settings.max_tokens.to_string()) /></label>
                        </div>
                        <label>"Context length (the prompt's length is measured against it; 64K when none is set)" <select name="context"> for (name, picked) in contexts { <option value=(name) selected=(picked)>(name)</option> } </select></label>
                        <p>(reached)</p>
                    </section>
                    <section class="card">
                        <h2>"Start a chat"</h2>
                        <p>"A new engine file, app/engines/{name}.md: no tools but reply, the React response (think, act). An engine already there is opened as it is."</p>
                        <label>"Name" <input name="chat" value="chat" /></label>
                        <label>"Instructions" <textarea name="instructions" rows="3">(CHAT)</textarea></label>
                        <button class="primary">"Start chat"</button>
                    </section>
                    <section class="card">
                        <h2>"Engines"</h2>
                        <p>"Every file in app/engines/. Its history is app/history/{name}.jsonl."</p>
                        <div class="engines"> for (href, name) in engines { <a class="button" href=(href)>(name)</a> } </div>
                    </section>
                </form>
            </body>
        </html>
    })
}

#[route(POST "/start")]
async fn start(cx: &Cx, Form(given): Form<HashMap<String, String>>) -> Result<SeeOther> {
    let files = app(cx).files.clone();
    let field = |key: &str| given.get(key).cloned().unwrap_or_default();
    let settings = Settings {
        base: field("base").trim().to_string(),
        model: field("model"),
        reasoning: field("reasoning"),
        max_tokens: field("max_tokens").parse().map_err(|_| Error::msg("most tokens in an answer: a whole number"))?,
        context: field("context"),
        ..Settings::default()
    };
    let (name, instructions) = (field("chat").trim().to_string(), field("instructions"));
    let opened = name.clone();
    waiting(move || {
        chat::save_settings(&files, &settings)?;
        chat::new_chat(&files, &name, &instructions)
    })
    .await?;
    Ok(see_other(format!("/chat/{opened}")))
}

#[page("/chat/{name}")]
async fn chat_page(cx: &Cx) -> Result<impl View> {
    let name = name(cx).to_string();
    let said = query(cx, "said").unwrap_or_default();
    let (files, tools) = (app(cx).files.clone(), app(cx).tools.clone());
    let (asked, typed) = (name.clone(), said.clone());
    let shown = waiting(move || {
        let inference = chat::inference(&chat::settings(&files)?);
        pollster::block_on(chat::view(&files, &tools, inference, &asked, &typed))
    })
    .await?;
    let last = app(cx).last.lock().unwrap().remove(&name);
    let model = shown.inference.iter().find(|(what, _)| what == "model").map(|(_, value)| value.clone()).unwrap_or_default();
    let messages: Vec<(&'static str, String, String)> = shown
        .history
        .iter()
        .map(|message| match (message.role, &message.reply) {
            (Role::Model, Some(reply)) => ("model", message.think.clone().unwrap_or_default(), reply.clone()),
            (Role::Person, _) => ("person", String::new(), message.words.clone()),
            (Role::Engine, _) => ("engine", String::new(), message.words.clone()),
            _ => ("step", String::new(), message.words.clone()),
        })
        .collect();
    let empty = if messages.is_empty() { format!("Nothing said yet. The history starts in app/history/{name}.jsonl.") } else { String::new() };
    let (stopped, steps) = match last {
        Some(sent) => (sent.reply.err().map(|e| format!("The engine stopped: {e}")).unwrap_or_default(), sent.steps),
        None => (String::new(), Vec::new()),
    };
    let summary = if steps.is_empty() { String::new() } else { format!("last request: {} prompt(s) sent", steps.iter().filter(|(what, _)| what == "prompt").count()) };
    let rendered: Vec<(&'static str, String)> = lines(&shown.rendered);
    let template: Vec<(&'static str, String)> = lines(&shown.template);
    let keys = shown.keys.clone();
    let tools = shown.tools.clone();
    let skills: Vec<(String, String, &'static str)> = shown.skills.iter().map(|(name, about, open)| (name.clone(), about.clone(), if *open { "open" } else { "" })).collect();
    let mut inference = shown.inference.clone();
    inference.push(("prompt length".into(), shown.length.clone()));
    let prompt_title = format!("Prompt · {}", shown.length);
    let note = format!("What the model is sent if you press Send now ({}). Preview puts what you typed in # Quest.", shown.length);
    let system_note = format!("app/engines/{name}.md, after its metadata. Sent as # Instructions.");
    let response_note = format!("Response: responses/{}.md, written as {}. Sent as # Response Format.", shown.response, shown.format);
    let skills_note = if skills.is_empty() { "No skills in this engine." } else { "Skills, sent as # Skills. The model opens and closes them with skills.open and skills.close." };
    Ok(view! {
        <!DOCTYPE html>
        <html>
            <head>
                <meta charset="utf-8" />
                <title>(format!("dry · {name}"))</title>
                <link rel="stylesheet" href="/style.css" />
            </head>
            <body>
                <header><b>"dry"</b> <span class="pill">(name.clone())</span> <span class="grow"></span> <span class="pill">(model)</span> <span class="pill">"Topcoat"</span> <a class="button" href="/">"Settings"</a></header>
                <main class="chat">
                    <section class="talk">
                        <div class="messages">
                            <div class="msg step">(empty)</div>
                            for (class, think, text) in messages {
                                <div class=(format!("msg {class}"))><span class="think">(think)</span>(text)</div>
                            }
                            <details class="run"><summary>(summary)</summary>
                                for (what, text) in steps { <div>(what)</div> <pre>(text)</pre> }
                            </details>
                        </div>
                        <form class="compose" method="post" action=(format!("/chat/{name}/send"))>
                            <div class="error">(stopped)</div>
                            <textarea name="said" placeholder="Say something. Preview shows the prompt with it; Send sends it.">(said)</textarea>
                            <div class="bar">
                                <span>(format!("Prompt length: {}", shown.length))</span>
                                <span>
                                    <button formmethod="get" formaction=(format!("/chat/{name}"))>"Preview prompt"</button>
                                    <button class="primary">"Send"</button>
                                </span>
                            </div>
                        </form>
                    </section>
                    <section class="inspect">
                        <details open="open"><summary>(prompt_title)</summary>
                            <p class="note">(note)</p>
                            <pre> for (class, line) in rendered { <span class=(class)>(line)</span> "\n" } </pre>
                        </details>
                        <details><summary>"Template"</summary>
                            <p class="note">"The prompt's shape: every section, and what goes in it."</p>
                            <pre> for (class, line) in template { <span class=(class)>(line)</span> "\n" } </pre>
                        </details>
                        <details><summary>"System prompt"</summary>
                            <p class="note">(system_note)</p>
                            <pre>(shown.instructions.clone())</pre>
                            <p class="note">(response_note)</p>
                            <table> for (key, about) in keys { <tr><td><code>(key)</code></td><td>(about)</td></tr> } </table>
                        </details>
                        <details><summary>"Inference"</summary>
                            <p class="note">"Who answers, from app/settings.md. The prompt's length is counted by the model's own tokenizer."</p>
                            <table> for (what, value) in inference { <tr><td><code>(what)</code></td><td>(value)</td></tr> } </table>
                        </details>
                        <details><summary>"Tools"</summary>
                            <p class="note">"Sent as # Tools. Every engine has reply."</p>
                            <pre>(shown.tools_section.clone())</pre>
                            <table> for (call, about) in tools { <tr><td><code>(call)</code></td><td>(about)</td></tr> } </table>
                            <p class="note">(skills_note)</p>
                            <table> for (skill, about, open) in skills { <tr><td><code>(skill)</code></td><td>(about)</td><td>(open)</td></tr> } </table>
                        </details>
                    </section>
                </main>
            </body>
        </html>
    })
}

#[route(POST "/chat/{name}/send")]
async fn send(cx: &Cx, Form(given): Form<HashMap<String, String>>) -> Result<SeeOther> {
    let name = name(cx).to_string();
    let said = given.get("said").cloned().unwrap_or_default();
    if said.trim().is_empty() {
        return Ok(see_other(format!("/chat/{name}")));
    }
    let (files, tools, asked) = (app(cx).files.clone(), app(cx).tools.clone(), name.clone());
    let sent = waiting(move || {
        let inference = chat::inference(&chat::settings(&files)?);
        Ok(pollster::block_on(chat::send(&files, &tools, inference, &asked, said.trim(), &chat::Stop::default())))
    })
    .await?;
    app(cx).last.lock().unwrap().insert(name.clone(), sent);
    Ok(see_other(format!("/chat/{name}")))
}

#[route(GET "/style.css")]
async fn style(cx: &Cx) -> Result<impl IntoResponse> {
    let _ = cx;
    Ok(([(header::CONTENT_TYPE, "text/css")], STYLE))
}

/// Each line of a prompt, with a class: a section's title, a hint, or neither.
fn lines(text: &str) -> Vec<(&'static str, String)> {
    text.lines().map(|line| (if line.starts_with("# ") { "sec" } else if line.starts_with("<!--") { "hint" } else { "" }, line.to_string())).collect()
}

/// One value from the address's query, `?said=…`, as a form sends it.
fn query(cx: &Cx, key: &str) -> Option<String> {
    let uri = topcoat::router::request::uri(cx);
    uri.query()?.split('&').find_map(|pair| pair.strip_prefix(&format!("{key}="))).map(decoded)
}

/// `a+b%2C` → `a b,`.
fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                match u8::from_str_radix(&text[i + 1..i + 3], 16) {
                    Ok(byte) => {
                        out.push(byte);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            byte => out.push(byte),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

const STYLE: &str = r#"
:root { --bg: #f6f5f2; --panel: #fff; --ink: #1d1d1b; --soft: #6b6a66; --line: #e3e1db; --accent: #2f5d50; --accent-soft: #e4eeea; --warn: #8a4b12; --warn-soft: #f7ecdf; --mono: ui-monospace, "SF Mono", Menlo, monospace; }
* { box-sizing: border-box; }
body { margin: 0; font: 14px/1.5 -apple-system, BlinkMacSystemFont, sans-serif; background: var(--bg); color: var(--ink); }
header { display: flex; align-items: center; gap: 10px; padding: 10px 18px; border-bottom: 1px solid var(--line); background: var(--panel); }
.grow { flex: 1; }
.pill { font: 12px var(--mono); padding: 2px 8px; border-radius: 99px; background: var(--accent-soft); color: var(--accent); }
button, .button { font: inherit; border: 1px solid var(--line); background: var(--panel); border-radius: 8px; padding: 6px 12px; cursor: pointer; color: var(--ink); text-decoration: none; }
.primary { background: var(--accent); color: #fff; border-color: var(--accent); }
input, select, textarea { font: inherit; border: 1px solid var(--line); border-radius: 8px; padding: 7px 10px; background: #fff; width: 100%; margin-top: 4px; }
label { display: block; font-size: 12px; color: var(--soft); margin: 12px 0; }
.settings { max-width: 640px; margin: 28px auto; }
.card { background: var(--panel); border: 1px solid var(--line); border-radius: 12px; padding: 18px 20px; margin-bottom: 16px; }
.card h2 { font-size: 14px; margin: 0 0 4px; } .card p { margin: 0 0 6px; color: var(--soft); font-size: 13px; }
.row { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
.engines { display: flex; gap: 8px; flex-wrap: wrap; margin-top: 10px; }
.chat { display: grid; grid-template-columns: minmax(360px, 1fr) minmax(420px, 1.15fr); height: calc(100vh - 49px); }
.talk { display: flex; flex-direction: column; border-right: 1px solid var(--line); min-height: 0; }
.messages { flex: 1; overflow-y: auto; padding: 18px; display: flex; flex-direction: column; gap: 10px; }
.msg { max-width: 85%; padding: 8px 12px; border-radius: 12px; white-space: pre-wrap; }
.msg:empty { display: none; }
.msg.person { align-self: flex-end; background: var(--accent); color: #fff; }
.msg.model { align-self: flex-start; background: var(--panel); border: 1px solid var(--line); }
.msg .think { display: block; font-size: 12px; color: var(--soft); font-style: italic; } .msg .think:empty { display: none; }
.msg.step { align-self: flex-start; font: 12px var(--mono); color: var(--soft); padding: 0 4px; max-width: 100%; }
.msg.engine { align-self: center; font-size: 12px; color: var(--warn); background: var(--warn-soft); }
details.run { font-size: 12px; color: var(--soft); } details.run summary:empty { display: none; }
details.run pre { font: 11.5px/1.45 var(--mono); background: var(--panel); border: 1px solid var(--line); border-radius: 8px; padding: 8px; white-space: pre-wrap; max-height: 320px; overflow: auto; }
.compose { padding: 12px 18px 16px; border-top: 1px solid var(--line); background: var(--panel); }
.compose textarea { min-height: 64px; }
.bar { display: flex; justify-content: space-between; align-items: center; margin-top: 8px; color: var(--soft); font-size: 12px; gap: 8px; }
.error { color: var(--warn); } .error:empty { display: none; }
.inspect { overflow: auto; padding: 10px 18px; }
.inspect details { background: var(--panel); border: 1px solid var(--line); border-radius: 10px; padding: 8px 12px; margin-bottom: 10px; }
.inspect summary { font-weight: 600; cursor: pointer; }
.inspect pre { margin: 0; font: 12.5px/1.55 var(--mono); white-space: pre-wrap; }
.note { font-size: 12px; color: var(--soft); }
.sec { color: var(--accent); font-weight: 700; } .hint { color: var(--soft); }
table { border-collapse: collapse; width: 100%; font-size: 13px; } td { padding: 5px 8px; border-bottom: 1px solid var(--line); vertical-align: top; }
"#;
