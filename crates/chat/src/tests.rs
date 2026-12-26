//! The chat as a page uses it: names, settings, history, and what a page shows. A scripted model
//! stands in; the files are held in memory.

use std::sync::{Arc, Mutex};

use engine::cycle::{Cycle, KIND, Request, built_in, cycle};
use engine::{Files, Markdown, Memory, Role, Scripted, Sqlite, Store, Toolbox};

use crate::mission::cycle::Managing;
use crate::{self as chat, Desk, Settings, Themes, Wish};

/// Where nothing is kept yet, as files a test can look at.
pub(crate) fn files() -> Arc<dyn Files> {
    Arc::new(Memory::default())
}

/// What ships under what these files keep.
pub(crate) fn store_over(files: &Arc<dyn Files>) -> Arc<dyn Store> {
    chat::over_shipped(Arc::new(Markdown::new(files.clone())))
}

/// What ships, under nothing kept yet.
pub(crate) fn store() -> Arc<dyn Store> {
    store_over(&files())
}

/// The same test over each place the data can be kept in.
pub(crate) fn on_every_place(test: impl Fn(&Arc<dyn Store>)) {
    test(&store());
    test(&chat::over_shipped(Arc::new(Sqlite::in_memory().unwrap())));
}

/// A folder of a test's own, removed after it.
pub(crate) struct Scratch(pub std::path::PathBuf);

impl Scratch {
    pub fn new(test: &str) -> Scratch {
        let folder = std::env::temp_dir().join(format!("dry-chat-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder); // there is none, but for a run that was stopped
        std::fs::create_dir_all(&folder).unwrap();
        Scratch(folder)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0); // the system empties its own folder in the end
    }
}

fn themes() -> Arc<Mutex<Themes>> {
    Arc::new(Mutex::new(Themes::of(vec![("Default".into(), vec!["light".into(), "dark".into()]), ("Terminal".into(), vec!["light".into(), "dark".into(), "amber".into()])])))
}

/// A model that reads 8,192 tokens, three letters each.
pub(crate) struct Small(pub Scripted);

impl engine::Inference for Small {
    fn ask<'a>(&'a self, prompt: &'a str, picture: Option<&'a engine::Picture>) -> engine::inference::Asked<'a, Result<String, engine::Error>> {
        self.0.ask(prompt, picture)
    }

    fn window(&self) -> Option<usize> {
        Some(8_192)
    }

    fn about(&self) -> Vec<(String, String)> {
        Vec::new()
    }
}

/// Nothing that no request has asked for yet is told. (Who works in a mission has the tools of its
/// place there: `mission/tests.rs`.)
#[test]
fn the_first_prompt_of_all_that_ship_has_the_goal_the_skills_and_the_reply_alone() {
    let store = store();
    let of_agent = |name: &String| chat::engine(&store, &tools(), name, model(&[])).unwrap();
    let of_role = |name: &str| engine::ReactEngine::new(chat::roles::worker(&store, name, name, &[]).unwrap(), model(&[]), store.clone(), &tools()).unwrap();
    let every = chat::agents(&store).iter().map(of_agent).chain(["app", "builder", "designer", "tester"].map(of_role)).collect::<Vec<_>>();
    assert_eq!(every.len(), 7);
    for mut engine in every {
        pollster::block_on(engine.prompt());
        let stand: Vec<String> = engine.tools.every().into_iter().map(|tool| tool.name).filter(|call| engine.tools.stands(call)).collect();
        // (`developer` has the goal it works towards over many chats before it: skipped once, it is lost.)
        let has_goal_file = engine.name == "developer";
        let first: &[&str] = if has_goal_file { &["goal.write", "skills.open", "skills.close", "files.open", "files.write", "files.edit", "reply"] } else { &["goal.write", "skills.open", "reply"] };
        assert_eq!(stand, first, "{}", engine.name);
        assert!(engine.skills.skills.len() > 1 && engine.write().contains("\n# Open") == has_goal_file, "{}", engine.write());
    }
}

/// Every tool there is, with no app behind them.
pub(crate) fn tools() -> Toolbox {
    chat::toolbox(themes(), &Desk::closed())
}

fn model(answers: &[&str]) -> Arc<Scripted> {
    Arc::new(Scripted::new(answers.iter().copied()))
}

fn history(store: &Arc<dyn Store>, name: &str) -> Vec<engine::Message> {
    store.messages(name).unwrap()
}

#[test]
fn a_new_chat_is_an_engine_file_with_only_its_instructions() {
    let files = files();
    let store = store_over(&files);
    assert!(chat::new_chat(&store, "talk", "Be kind.").unwrap());
    assert_eq!(files.read("agents/talk/agent.md").unwrap().unwrap(), "---\ndescription: A chat with the model, that can see the app, change it, and write and run programs in a folder of its own.\ntools: by skill\nskills: theme, app, app-agents, elements, live, files, python-app, web-app, bun-app, change-code, write-code, design, look-back\nmemory: on\nnew_folder: on\n---\nBe kind.\n");
    assert_eq!(chat::engine(&store, &tools(), "talk", model(&[])).unwrap().tools.every().len(), 42);
}

#[test]
fn the_shipped_chat_is_there_before_anything_is_kept() {
    let store = store();
    assert_eq!(chat::agents(&store), ["builder", "chat", "developer"]);
    assert!(!chat::new_chat(&store, "chat", "Other.").unwrap());
    assert_eq!(chat::engine(&store, &tools(), "chat", model(&[])).unwrap().tools.every().len(), 42);
}

#[test]
fn starting_a_chat_that_is_there_keeps_its_file() {
    let files = files();
    let store = store_over(&files);
    chat::new_chat(&store, "talk", "First.").unwrap();
    assert!(!chat::new_chat(&store, "talk", "Second.").unwrap());
    assert!(files.read("agents/talk/agent.md").unwrap().unwrap().contains("First."));
}

#[test]
fn a_name_that_could_leave_its_folder_is_refused() {
    let store = store();
    for name in ["../settings", "a b", "", "x/y", "chat.md"] {
        let refused = chat::new_chat(&store, name, "").unwrap_err().to_string();
        assert!(refused.contains("not a name"), "{name}: {refused}");
    }
    assert!(chat::engine(&store, &tools(), "../agents/chat", model(&[])).is_err());
}

#[test]
fn a_chat_has_the_built_in_tools_reply_and_the_react_response_by_default() {
    let store = store();
    chat::new_chat(&store, "talk", "").unwrap();
    let engine = chat::engine(&store, &tools(), "talk", model(&[])).unwrap();
    assert_eq!(engine.tools.every().iter().map(|tool| tool.name.clone()).collect::<Vec<_>>(), ["goal.write", "skills.open", "skills.close", "theme.current", "theme.list", "theme.apply", "theme.apply_specific", "screen.viewport", "screen.page", "app.list", "app.read", "app.create", "app.update", "app.delete", "app.set", "app.tools", "app.call", "live.show", "live.update", "live.set", "live.remove", "files.open", "files.write", "files.edit", "terminal.run", "terminal.start", "terminal.output", "terminal.suspend", "terminal.resume", "terminal.stop", "preview.look", "preview.press", "preview.fill", "canvas.show", "canvas.step", "canvas.remove", "memory.add", "memory.remove", "env.list", "env.create", "reply", "history.read"]);
    assert_eq!(engine.response.spec.name, "React");
    assert_eq!(engine.response.spec.key_names(), ["think", "act"]);
    assert_eq!(engine.response.format.name(), "TOON");
}

#[test]
fn each_chat_keeps_its_own_history_named_after_it() {
    let files = files();
    let store = store_over(&files);
    for name in ["alpha", "beta"] {
        chat::new_chat(&store, name, "").unwrap();
    }
    pollster::block_on(chat::send(&store, &tools(), model(&["think [hi]\nact [reply(Hello, alpha)]"]), "alpha", "hi alpha", &chat::Stop::default()));
    pollster::block_on(chat::send(&store, &tools(), model(&["think [hi]\nact [reply(Hello beta)]"]), "beta", "hi beta", &chat::Stop::default()));
    let alpha: Vec<String> = history(&store, "alpha").into_iter().map(|m| m.words).collect();
    assert_eq!(alpha, ["hi alpha", "think [hi]\nact [reply(Hello, alpha)]", "replied"]);
    assert_eq!(history(&store, "beta").iter().map(|m| m.role).collect::<Vec<_>>(), [Role::Person, Role::Model, Role::Ended]);
    assert!(!files.read("agents/beta/history.jsonl").unwrap().unwrap().contains("alpha"));
}

#[test]
fn the_page_sees_the_reply_and_the_history_in_order() {
    let store = store();
    chat::new_chat(&store, "talk", "").unwrap();
    let sent = pollster::block_on(chat::send(&store, &tools(), model(&["think [greet]\nact [reply(Hello, there)]"]), "talk", "hi", &chat::Stop::default()));
    assert_eq!(sent.reply.unwrap(), "Hello, there");
    assert_eq!(sent.steps.iter().filter(|(what, _)| what == "prompt").count(), 1);
    let seen = pollster::block_on(chat::view(&store, &tools(), model(&[]), "talk", "and now?")).unwrap();
    let shown: Vec<(Role, Option<String>)> = seen.history.iter().map(|m| (m.role, m.reply.clone())).collect();
    assert_eq!(shown, [(Role::Person, None), (Role::Model, Some("Hello, there".into()))]);
    assert!(seen.rendered.contains("# Asked\nand now?"));
    assert!(seen.rendered.contains("person: hi"));
    assert!(seen.template.contains("<!-- what the person said that started this request -->"));
    assert_eq!(seen.length.unwrap().to_string(), format!("{} tokens", seen.rendered.split_whitespace().count()));
}

#[test]
fn no_model_is_connected_until_the_person_says_which() {
    on_every_place(|store| {
        let first = chat::settings(store).unwrap();
        assert_eq!((first.base.as_str(), first.model.as_str(), first.is_connected()), ("", "", false));
        let picked = Settings { api: "messages".into(), base: "https://models.example/v1".into(), model: "small".into(), ..Settings::default() };
        chat::save_settings(store, &picked).unwrap();
        // What is not set is still not set when it is read again.
        assert_eq!(chat::settings(store).unwrap(), picked);
        assert!(picked.is_connected());
        assert!(chat::save_settings(store, &Settings { api: "other".into(), ..picked.clone() }).is_err());
        assert!(chat::save_settings(store, &Settings { temperature: "hot".into(), ..picked }).is_err());
    });
}

#[test]
fn settings_from_before_a_model_was_connected_from_the_page_mean_what_they_did() {
    let files = files();
    let before = "---\nbase: http://127.0.0.1:1234/v1\nmodel: small\nreasoning: medium\nmax_tokens: 100\ncontext: 32K\n---\n";
    files.write("settings.md", before).unwrap();
    let read = chat::settings(&store_over(&files)).unwrap();
    assert!(read.is_connected() && !read.needs_key);
    // The temperature that was always sent, and is now a setting.
    assert_eq!((read.api.as_str(), read.reasoning.as_str(), read.temperature.as_str()), ("chat", "medium", "0.2"));
    assert_eq!(files.read("settings.md").unwrap().as_deref(), Some(before), "the file is only read");
}

/// A server that asks for the key and repeats it in its answer; then everything that is kept, shown
/// or sent is looked through for it.
#[test]
fn the_key_is_in_no_file_prompt_step_or_printed_line() {
    const KEY: &str = "dummy-key-1";
    for place in [chat::Place::Markdown, chat::Place::Sqlite] {
        let scratch = Scratch::new(&format!("key-{place:?}"));
        the_key_is_kept_nowhere(KEY, &scratch.0, &chat::keep_in(&scratch.0, place).unwrap());
    }
}

fn the_key_is_kept_nowhere(key: &'static str, folder: &std::path::Path, store: &Arc<dyn Store>) {
    let (base, came) = repeats_the_key(key);
    let settings = Settings { base, model: "small".into(), needs_key: true, key: engine::inference::key::Key::of(key).unwrap(), ..Settings::default() };
    chat::save_settings(store, &settings).unwrap();
    let again = chat::settings(store).unwrap();
    assert!(again.needs_key && !again.key.is_set() && !again.is_connected(), "after a restart the key is asked for again");

    let asked = |said: &str| pollster::block_on(chat::send(store, &tools(), chat::inference(&settings), "chat", said, &chat::Stop::default()));
    let sent = asked("hi");
    assert!(sent.reply.is_ok(), "{:?}", sent.reply);
    let view = pollster::block_on(chat::view(store, &tools(), chat::inference(&settings), "chat", "and now?")).unwrap();
    let files = every_file(folder);
    assert!(!files.is_empty());
    for (path, bytes) in files {
        assert!(!bytes.windows(key.len()).any(|part| part == key.as_bytes()), "{path:?}");
    }
    for (place, text) in [("steps", format!("{sent:?}")), ("page", format!("{view:?}")), ("settings", format!("{settings:?}"))] {
        assert!(!text.contains(key), "in the {place}: {text}");
    }
    let came = came.lock().unwrap();
    assert!(came.iter().all(|request| request.contains(&format!("Bearer {key}")) || request.contains(&format!("bearer {key}"))), "it was asked with the key");
    assert!(came.iter().all(|request| request.matches(key).count() == 1), "in its header, and not in what was asked: {came:?}");
}

/// Every file under a folder, and its bytes.
fn every_file(folder: &std::path::Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(every_file(&path));
        } else {
            found.push((path.clone(), std::fs::read(&path).unwrap()));
        }
    }
    found
}

/// Answers every request with a reply that has the key in it; gives its address and the requests.
fn repeats_the_key(key: &'static str) -> (String, Arc<Mutex<Vec<String>>>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/v1", listener.local_addr().unwrap());
    let came: Arc<Mutex<Vec<String>>> = Arc::default();
    let kept = came.clone();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().map_while(Result::ok) {
            let mut request = Vec::new();
            let mut chunk = [0; 4096];
            // Until its body is whole: as long as its head says.
            loop {
                let size = stream.read(&mut chunk).unwrap();
                request.extend_from_slice(&chunk[..size]);
                let text = String::from_utf8_lossy(&request).to_string();
                let Some((head, _)) = text.split_once("\r\n\r\n") else { continue };
                let length: usize = head.lines().find_map(|line| line.to_lowercase().strip_prefix("content-length: ").map(|length| length.parse().unwrap())).unwrap_or(0);
                if size == 0 || request.len() >= head.len() + 4 + length {
                    kept.lock().unwrap().push(text);
                    break;
                }
            }
            let answer = serde_json::json!({"choices": [{"message": {"content": format!("think [{key}]\nact [reply(it is {key})]")}}]}).to_string();
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len());
        }
    });
    (base, came)
}

#[test]
fn an_old_file_holds_64k_unless_it_names_another_length() {
    let files = files();
    let store = store_over(&files);
    assert_eq!(chat::settings(&store).unwrap().context, "", "no file, nothing said");
    files.write("settings.md", "---\nmodel: m\n---\n").unwrap();
    assert_eq!(chat::settings(&store).unwrap().context, "64K");
    assert_eq!(chat::inference(&chat::settings(&store).unwrap()).window(), Some(65_536));
    for (name, tokens) in chat::CONTEXTS {
        chat::save_settings(&store, &Settings { context: name.into(), ..Settings::default() }).unwrap();
        assert_eq!(chat::inference(&chat::settings(&store).unwrap()).window(), Some(tokens));
    }
    assert_eq!(chat::CONTEXTS.map(|(name, _)| name), ["32K", "64K", "128K", "256K", "1M"]);
    files.write("settings.md", "---\ncontext: 100K\n---\n").unwrap();
    assert!(chat::settings(&store).unwrap_err().to_string().contains("not one of 32K, 64K, 128K, 256K, 1M"));
    assert!(chat::save_settings(&store, &Settings { context: "2M".into(), ..Settings::default() }).is_err());
}

/// Of what a model holds the answer has its share, once, also asked as the app asks (by the agent's own choice of
/// a model): never more than the person set.
#[test]
fn an_answer_has_its_share_of_a_small_window_and_the_prompt_the_other() {
    let (base, came) = repeats_the_key("dummy-key-1");
    let (store, settings) = (store(), Settings { base, model: "small".into(), holds: Some(8_192), ..Settings::default() });
    let inference = chat::inference_of(&store, &chat::Choices::only(settings), "chat").unwrap();
    assert_eq!((inference.window(), inference.longest_answer()), (Some(8_192), Some(16_384)));
    let sent = pollster::block_on(chat::send(&store, &tools(), inference, "chat", "hi", &chat::Stop::default()));
    assert!(sent.reply.is_ok(), "{:?}", sent.reply);
    let asked = came.lock().unwrap().iter().find(|request| request.contains("/chat/completions")).cloned().unwrap();
    assert!(asked.contains("\"max_tokens\":1966"), "{asked}");
}

/// One agent is pinned to a program (`printf` stands for one): it is asked for the agent, and for the work of a
/// quest, as a server would be.
#[cfg(unix)]
#[test]
fn a_program_is_asked_for_an_agent_and_for_the_work_of_a_quest_as_a_server_is() {
    let answer = "think [It is known.]\\nact [reply(\"It is 51.\")]".to_string();
    let program = chat::Program { file: "/usr/bin/printf".into(), arguments: vec![answer], ..chat::Program::default() };
    let settings = Settings { program: Some(program), holds: Some(8_192), ..Settings::default() };
    assert!(settings.is_connected() && settings.place() == "printf" && !settings.stays_here());
    let mine = chat::Choice { name: "mine".into(), settings, may_be_picked: true, why_not: None };
    let choices = chat::Choices { others: vec![mine], ..chat::Choices::only(Settings { base: "http://127.0.0.1:9".into(), model: "m".into(), ..Settings::default() }) };
    let store = store();
    chat::agents::set(&store, "chat", "model", "mine").unwrap();
    let inference = chat::inference_of(&store, &choices, "chat").unwrap();
    assert_eq!(inference.window(), Some(8_192));
    let sent = pollster::block_on(chat::send(&store, &tools(), inference, "chat", "What is 17 times 3?", &chat::Stop::default()));
    assert_eq!(sent.reply.unwrap(), "It is 51.");

    let item = engine::inference::line::Stand { rank: engine::inference::line::Rank::Item, ..Default::default() };
    let asked = chat::inference_in(&choices.choose(None, Some(&chat::which::Pick { model: "mine".into(), why: "it is quick".into() })).settings, item);
    assert!(pollster::block_on(asked.ask("What is 17 times 3?", None)).unwrap().contains("It is 51."));
}

/// The theme tools read the app's themes and pick one: what `list` gives reaches the model, and
/// what `apply` picks is left for the app to show.
#[test]
fn the_model_lists_the_themes_and_applies_one() {
    let store = store();
    let themes = themes();
    let tools = chat::toolbox(themes.clone(), &Desk::closed());
    let answers = ["think [look first]\nact [theme.list()]", "think [terminal]\nact [theme.apply(terminal)]", "think [done]\nact [reply(Now Terminal.)]"];
    let sent = pollster::block_on(chat::send(&store, &tools, model(&answers), "chat", "a darker look", &chat::Stop::default()));
    assert_eq!(sent.reply.unwrap(), "Now Terminal.");
    let words: Vec<String> = history(&store, "chat").into_iter().map(|message| message.words).collect();
    assert!(words.iter().any(|said| said.contains("Default: light, dark (showing: light)\nTerminal: light, dark, amber")), "{words:#?}");
    let picked = themes.lock().unwrap().clone();
    assert_eq!((picked.current, picked.picked), (("Terminal".to_string(), "light".to_string()), true));
}

#[test]
fn a_theme_or_variation_not_there_is_refused_with_what_is() {
    let themes = themes();
    let mut themes = themes.lock().unwrap();
    assert_eq!(themes.current(), "Default, light");
    assert_eq!(themes.apply("Solar"), Err("Solar: no theme by that name (Default, Terminal)".to_string()));
    assert_eq!(themes.apply_specific("Default", "amber"), Err("amber: not a variation Default has (light, dark)".to_string()));
    assert!(!themes.picked);
    assert_eq!(themes.apply_specific("terminal", " Amber"), Ok("showing Terminal, amber".to_string()));
    // A theme that lacks the variation shown opens in its first.
    assert_eq!(themes.apply("Default"), Ok("showing Default, light".to_string()));
}

#[test]
fn list_marks_the_theme_showing() {
    let mut themes = Themes::of(vec![("Default".into(), vec!["light".into(), "dark".into()]), ("Terminal".into(), vec!["light".into(), "dark".into(), "amber".into()])]);
    themes.current = ("Terminal".into(), "dark".into());
    assert_eq!(themes.list(), "Default: light, dark\nTerminal: light, dark, amber (showing: dark)");
}

/// The prompt says the theme shown, under # Open, once the skill of the theme is open.
#[test]
fn the_prompt_shows_the_theme_and_its_tools() {
    let with_theme = store();
    pollster::block_on(chat::send(&with_theme, &tools(), model(&["think [x]\nact [skills.open(theme), reply(Which one?)]"]), "chat", "Another theme.", &chat::Stop::default()));
    let seen = pollster::block_on(chat::view(&with_theme, &tools(), model(&[]), "chat", "hi")).unwrap();
    assert!(seen.rendered.contains("## theme now\nDefault, light"), "{}", seen.rendered);
    let calls: Vec<&str> = seen.tools.iter().map(|(call, _)| call.as_str()).collect();
    assert_eq!(calls[3..7], ["theme.current()", "theme.list()", "theme.apply(name)", "theme.apply_specific(name, variation)"]);
    assert!(calls.contains(&"app.create(kind, name, text)") && calls.contains(&"screen.page(name, width)"), "{calls:?}");
}

/// Runs one answer of the model's with an app behind the desk that says `said` to every wish.
/// Gives the wishes it heard, and what the model was told.
fn with_an_app(act: &str, said: Result<engine::Said, String>) -> (Vec<Wish>, String, Arc<Scripted>) {
    let store = store();
    let (desk, mut asked) = chat::desk::desk();
    let tools = chat::toolbox(themes(), &desk);
    drop(desk);
    let app = std::thread::spawn(move || {
        let mut heard = Vec::new();
        while let Ok(request) = pollster::block_on(asked.recv()) {
            assert!(!matches!(request.wish, Wish::Work(..)), "a chat that never used its folder starts no machine");
            heard.push(request.wish);
            request.answer.give(said.clone());
        }
        heard
    });
    let model = model(&[act, "think [done]\nact [reply(Done.)]"]);
    let sent = pollster::block_on(chat::send(&store, &tools, model.clone(), "chat", "do it", &chat::Stop::default()));
    assert_eq!(sent.reply.unwrap(), "Done.");
    drop(tools);
    let told = history(&store, "chat").into_iter().find(|message| message.role == Role::Tool && !message.words.starts_with("skills.open(")).unwrap().words;
    (app.join().unwrap(), told, model)
}

#[test]
fn a_page_is_made_from_the_lines_the_model_writes() {
    let act = "think [make it]\nact [app.create(page, notes, My notes, kept here.\n\n## content\n- label: Hello, there\n)]";
    let (heard, told, _) = with_an_app(act, Ok("added page notes".to_string().into()));
    assert_eq!(heard, [Wish::Create { kind: "page".into(), name: "notes".into(), text: "My notes, kept here.\n\n## content\n- label: Hello, there\n".into() }]);
    assert!(told.ends_with("→ added page notes"), "{told}");
}

#[test]
fn a_picture_a_tool_gives_is_seen_by_the_model_and_kept_nowhere() {
    let picture = engine::Picture { address: "data:image/png;base64,AAAA".into() };
    let said = engine::Said { words: "the home page".into(), picture: Some(picture.clone()) };
    let (heard, told, model) = with_an_app("think [look]\nact [screen.page(home, 390)]", Ok(said));
    assert_eq!(heard, [Wish::WholePage { name: Some("home".into()), width: Some(390.) }]);
    assert_eq!(*model.saw.lock().unwrap(), [None, Some(picture)]);
    assert_eq!(told, "screen.page(home, 390) → the home page");
}

#[test]
fn an_input_that_cannot_be_read_is_told_back_and_nothing_is_asked() {
    for (act, why) in [("app.create(page, notes)", "text is left out"), ("app.call(set_preferences, page home)", "not JSON"), ("screen.page(home, wide)", "width is to be a number"), ("screen.page(home, 20)", "from 320 to 2560")] {
        let (heard, told, _) = with_an_app(&format!("think [try]\nact [{act}]"), Ok("done".to_string().into()));
        assert_eq!(heard, [], "{act}");
        assert!(told.contains("error: ") && told.contains(why), "{act}: {told}");
    }
}

#[test]
fn a_tool_with_no_app_behind_it_says_so() {
    let store = store();
    let answers = ["think [look]\nact [screen.viewport()]", "think [no]\nact [reply(I cannot see it.)]"];
    pollster::block_on(chat::send(&store, &tools(), model(&answers), "chat", "look", &chat::Stop::default()));
    assert!(history(&store, "chat")[3].words.contains("error: no app is open behind this chat"));
}

#[test]
fn a_cleared_chat_has_said_nothing_and_keeps_its_file() {
    let files = files();
    let store = store_over(&files);
    chat::new_chat(&store, "talk", "Be kind.").unwrap();
    pollster::block_on(chat::send(&store, &tools(), model(&["think [hi]\nact [reply(Hello)]"]), "talk", "hi", &chat::Stop::default()));
    assert_eq!(history(&store, "talk").len(), 3);
    chat::clear(&store, "talk").unwrap();
    assert_eq!(history(&store, "talk"), []);
    assert!(files.read("agents/talk/agent.md").unwrap().unwrap().contains("Be kind."));
    assert!(chat::clear(&store, "../settings").is_err());
}

// ── What a request and a mission go by ─────────────────────────────────────

/// The numbers are said here once more on purpose: whoever changes one in the shipped file is told that
/// what is built in, for a key left out, is another then.
#[test]
fn the_shipped_cycles_say_what_is_built_in() {
    let (request, refused) = cycle::<Request>(store().as_ref());
    assert_eq!(refused, None);
    assert_eq!((request.prompt, request.answer, request.result, request.history, request.goal, request.short, request.choice_at), (73, 24, 15, 20, 12, 300, 50));
    assert_eq!((request.shorten_at, request.keep_last, request.worth, request.whole, request.long, request.named, request.same), (80, 6, 10, 12, 800, 4, 3));
    assert_eq!(Request { description: String::new(), ..request }, built_in());
    let (mission, refused) = cycle::<Managing>(store().as_ref());
    assert_eq!(refused, None);
    assert_eq!((mission.status_every, mission.status_within, mission.at_once, mission.same, mission.silent, mission.keep_free, mission.back), (15, 5, 3, 3, 5, 8, 2));
    assert_eq!(Managing { description: String::new(), ..mission }, built_in());
}

/// The table a person looks a key up in has each of them, as it ships and with its range.
#[test]
fn every_key_of_a_cycle_is_in_the_shipped_file_and_in_the_docs() {
    fn has<C: Cycle>() {
        let docs = include_str!("../../../docs/lifecycles.md");
        let section = docs.split_once(&format!("### {}/{}.md", C::KIND.name, C::NAME)).unwrap().1.split("\n#").next().unwrap();
        let shipped = store().record(C::KIND, C::NAME).unwrap().unwrap();
        for (key, value) in C::DEFAULTS {
            assert!(shipped.keys.iter().any(|written| written.key == *key), "{key} is not in the shipped file");
            let row = match C::NUMBERS.iter().find(|(name, _)| name == key) {
                Some((_, range)) => format!("| `{key}` | {value} | {} to {} |", range.start(), range.end()),
                None => format!("| `{key}` |"),
            };
            assert!(section.contains(&row), "docs/lifecycles.md has no {row}");
        }
    }
    has::<Request>();
    has::<Managing>();
}

/// The same store all along, as in an app that was not started again.
#[test]
fn a_cycle_that_is_changed_counts_from_the_next_request_on() {
    on_every_place(|store| {
        chat::new_chat(store, "talk", "").unwrap();
        let told = |sentence: &str| {
            pollster::block_on(chat::send(store, &tools(), model(&["think [x]\nact []", "think [y]\nact [reply(ok)]"]), "talk", "hi", &chat::Stop::default())).reply.unwrap();
            history(store, "talk").iter().filter(|message| message.role == Role::Engine && message.words == sentence).count()
        };
        assert_eq!(told("Call one."), 0);
        store.write(KIND, "request", &chat::values(&[("no-tool", "Call one.")])).unwrap();
        assert_eq!(told("Call one."), 1);
        store.remove(KIND, "request").unwrap();
        assert_eq!(told("Call one."), 1, "what ships is there again");
    });
}

#[test]
fn a_cycle_with_a_mistake_is_told_and_the_chat_answers_by_what_ships() {
    let files = files();
    let store = store_over(&files);
    chat::new_chat(&store, "talk", "").unwrap();
    files.write("cycles/request.md", "---\nshorten-at: 80\nkeep-last: 500\n---\n").unwrap();
    let sent = pollster::block_on(chat::send(&store, &tools(), model(&["think [x]\nact [reply(ok)]"]), "talk", "hi", &chat::Stop::default()));
    assert_eq!(sent.reply.unwrap(), "ok");
    let refused = |store| pollster::block_on(chat::view(store, &tools(), model(&[]), "talk", "")).unwrap().refused.map(|problem| problem.to_string());
    assert_eq!(refused(&store).as_deref(), Some("cycles/request.md:3: keep-last: \"500\" is not a whole number from 2 to 50"));
    files.write("cycles/request.md", "---\nkeep-last: 5\n---\n").unwrap();
    assert_eq!(refused(&store), None);
}
