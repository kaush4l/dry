//! The pages and routes. Each request: read what is kept, render, done. Nothing here is kept.
//!
//!   GET  /                          the dashboard: the look, every engine, every instance
//!   POST /look                      pick the theme, its variation and the pet: every page changes
//!   GET  /look/events               server-sent events: each new look, for every open page
//!   POST /engines/{name}/new        a new instance of an engine: its own history, its own machine
//!   GET  /instances/{id}            an instance's page: its history, and its Linux machine
//!   POST /instances/{id}/say        words: start a task, or steer the one that runs
//!   POST /instances/{id}/stop       stop the task
//!   GET  /instances/{id}/events     server-sent events: every new entry, from where the page left off
//!   GET  /healthz                   {"ok": true}

use std::collections::VecDeque;
use std::sync::Arc;

use futures_core::Stream;
use serde::Deserialize;
use tokio::sync::broadcast;
use topcoat::{
    Error, Result,
    context::{Cx, context},
    router::{
        content::{
            Form, Json,
            sse::{Event, KeepAlive, Sse, last_event_id},
        },
        error::{SeeOther, not_found, see_other},
        page, path_param, route,
    },
    view::{Unescaped, View, view},
};

use crate::engine::Response;
use crate::history::{Entry, Kind, unfinished};
use crate::kernel::{Kernel, engine_of};
use crate::look::{self, Look, SYSTEM};

path_param!(name);
path_param!(id);

fn kernel(cx: &Cx) -> &Arc<Kernel> {
    context(cx)
}

/// What a person reads for an entry: the model's `say` rather than its JSON.
fn shown(entry: &Entry) -> String {
    match entry.kind {
        Kind::Model => Response::say_and_done().parse(&entry.text).map(|a| a.say).unwrap_or(entry.text.clone()),
        _ => entry.text.clone(),
    }
}

fn state(entries: &[Entry]) -> &'static str {
    if unfinished(entries) { "working" } else { "idle" }
}

/// The instance `id` of this request's path, or 404.
fn instance_id(cx: &Cx) -> Result<String> {
    let id = id(cx).to_string();
    kernel(cx).runner(&id).map_err(|_| Error::from(not_found()))?;
    Ok(id)
}

/// What every page's head holds: the theme, the page's script, and the look the pet starts in.
fn head(look: &Look) -> String {
    let data = serde_json::json!({ "theme": look.theme, "variation": look.variation, "pet": look.pet });
    format!(
        "<meta name=\"viewport\" content=\"width=device-width\"><link rel=\"stylesheet\" id=\"theme\" href=\"/theme.css\"><style>{STYLE}</style>\
         <script type=\"module\" src=\"/page.js\"></script><script type=\"application/json\" id=\"look\">{}</script>",
        data.to_string().replace('<', "\\u003c")
    )
}

#[page("/")]
pub async fn dashboard(cx: &Cx) -> Result<impl View> {
    let k = kernel(cx);
    let look = k.look();
    let mut engines = Vec::new();
    for name in k.reader.names().map_err(Error::msg)? {
        let about = k.reader.read(&name).map_err(Error::msg)?.description;
        engines.push((format!("/engines/{name}/new"), name, about));
    }
    let mut tiles = Vec::new();
    for id in k.instances().map_err(Error::msg)? {
        let entries = k.store.read(&id).map_err(Error::msg)?;
        let last = entries.iter().rev().find(|e| matches!(e.kind, Kind::Model | Kind::User)).map(shown);
        let engine = engine_of(&id).unwrap_or_default().to_string();
        tiles.push((format!("/instances/{id}"), id, engine, state(&entries), last.unwrap_or_default()));
    }
    let themes: Vec<(String, bool)> = look::themes().iter().map(|t| (t.name.clone(), t.name == look.theme)).collect();
    let variations: Vec<(String, bool)> = std::iter::once(SYSTEM)
        .chain(look::theme(&look.theme).map(|t| t.variations()).unwrap_or_default())
        .map(|v| (v.to_string(), v == look.variation))
        .collect();
    let pets: Vec<(String, bool)> = std::iter::once("none").chain(look::pets()).map(|p| (p.to_string(), p == look.pet)).collect();
    Ok(view! {
        <!DOCTYPE html>
        <html>
            <head>
                <title>"dry"</title>
                (Unescaped::new_unchecked(head(&look)))
            </head>
            <body>
                <canvas id="pet"></canvas>
                <main>
                    <h1>"Dashboard"</h1>
                    <form class="glass look" method="post" action="/look">
                        <label>"Theme" <select name="theme">
                            for (name, picked) in themes {
                                <option value=(name.clone()) selected=(picked)>(name)</option>
                            }
                        </select></label>
                        <label>"Variation" <select name="variation">
                            for (name, picked) in variations {
                                <option value=(name.clone()) selected=(picked)>(name)</option>
                            }
                        </select></label>
                        <label>"Pet" <select name="pet">
                            for (name, picked) in pets {
                                <option value=(name.clone()) selected=(picked)>(name)</option>
                            }
                        </select></label>
                        <button>"Apply"</button>
                    </form>
                    <h2>"Engines"</h2>
                    <div class="tiles">
                        for (action, name, about) in engines {
                            <form class="tile glass" method="post" action=(action)>
                                <b>(name)</b>
                                <p>(about)</p>
                                <button class="accent">"New instance"</button>
                            </form>
                        }
                    </div>
                    <h2>"Instances"</h2>
                    <div class="tiles">
                        for (href, id, engine, state, last) in tiles {
                            <a class="tile glass" href=(href)>
                                <b>(id)</b>
                                <span class=(state)>(state)</span>
                                <p>(engine)</p>
                                <p class="last">(last)</p>
                            </a>
                        }
                    </div>
                </main>
            </body>
        </html>
    })
}

#[page("/instances/{id}")]
pub async fn instance_page(cx: &Cx) -> Result<impl View> {
    let id = instance_id(cx)?;
    let k = kernel(cx);
    let engine = engine_of(&id).unwrap_or_default().to_string();
    let about = k.reader.read(&engine).map_err(Error::msg)?.description;
    let entries = k.store.read(&id).map_err(Error::msg)?;
    let after = entries.last().map_or(0, |e| e.seq);
    let shown_entries: Vec<(&str, String)> = entries.iter().map(|e| (e.kind.as_str(), shown(e))).collect();
    Ok(view! {
        <!DOCTYPE html>
        <html>
            <head>
                <title>(id.clone())</title>
                (Unescaped::new_unchecked(head(&k.look())))
            </head>
            <body>
                <canvas id="pet"></canvas>
                <main>
                    <a href="/">"← Dashboard"</a>
                    <h1>(id.clone()) " " <span id="state" class=(state(&entries))>(state(&entries))</span></h1>
                    <p>(engine) ": " (about)</p>
                    <ol id="log" class="glass" data-events=(format!("/instances/{id}/events?after={after}"))>
                        for (kind, text) in shown_entries {
                            <li class=(kind)><b>(kind)</b> <span>(text)</span></li>
                        }
                    </ol>
                    <form method="post" action=(format!("/instances/{id}/say"))>
                        <input name="words" placeholder="Say something, or steer the task that runs">
                        <button class="accent">"Say"</button>
                    </form>
                    <form method="post" action=(format!("/instances/{id}/stop"))>
                        <button>"Stop"</button>
                    </form>
                    <section class="machine glass">
                        <h2>"Its Linux machine " <span id="machine">"off"</span></h2>
                        <p>"A real Linux kernel (unkernel) with Alpine, running in this page. It is the instance's own: nothing reaches out of it, and no network."</p>
                        <button id="boot" class="accent" data-id=(id.clone())>"Start it and open a shell"</button>
                        <pre id="screen" tabindex="0" style="display: none"></pre>
                    </section>
                </main>
            </body>
        </html>
    })
}

#[route(POST "/engines/{name}/new")]
pub async fn new_instance(cx: &Cx) -> Result<SeeOther> {
    let name = name(cx).to_string();
    let id = kernel(cx).new_instance(&name).map_err(|_| Error::from(not_found()))?;
    Ok(see_other(format!("/instances/{id}")))
}

#[derive(Deserialize)]
struct Picked {
    theme: String,
    variation: String,
    pet: String,
}

#[route(POST "/look")]
pub async fn set_look(cx: &Cx, Form(picked): Form<Picked>) -> Result<SeeOther> {
    let look = Look { theme: picked.theme, variation: picked.variation, pet: picked.pet };
    kernel(cx).set_look(look).map_err(Error::msg)?;
    Ok(see_other("/"))
}

/// Each look from now on, as JSON. Every open page listens, so a pick on one changes all.
#[route(GET "/look/events")]
pub async fn look_events(cx: &Cx) -> Result<Sse<impl Stream<Item = Result<Event>> + use<>>> {
    let k = kernel(cx);
    let mut looks = k.looks();
    looks.mark_unchanged();
    let closing = k.closing();
    let stream = futures_util::stream::unfold((looks, closing), |(mut looks, mut closing)| async move {
        tokio::select! {
            changed = looks.changed() => changed.ok()?,
            _ = closing.wait_for(|closing| *closing) => return None,
        }
        let look = looks.borrow_and_update().clone();
        let data = serde_json::json!({ "theme": look.theme, "variation": look.variation, "pet": look.pet });
        Some((Ok(Event::new().data(data.to_string())), (looks, closing)))
    });
    Ok(Sse::new(stream).keep_alive(KeepAlive::new()))
}

#[derive(Deserialize)]
struct Words {
    words: String,
}

#[route(POST "/instances/{id}/say")]
pub async fn say(cx: &Cx, Form(input): Form<Words>) -> Result<SeeOther> {
    let id = instance_id(cx)?;
    let words = input.words.trim();
    if !words.is_empty() {
        kernel(cx).runner(&id).map_err(Error::msg)?.say(words);
    }
    Ok(see_other(format!("/instances/{id}")))
}

#[route(POST "/instances/{id}/stop")]
pub async fn stop(cx: &Cx) -> Result<SeeOther> {
    let id = instance_id(cx)?;
    kernel(cx).runner(&id).map_err(Error::msg)?.stop();
    Ok(see_other(format!("/instances/{id}")))
}

/// Where the page left off: the browser's `Last-Event-ID` when it reconnects, else `?after=`.
fn after(cx: &Cx) -> usize {
    let query = |cx: &Cx| {
        let uri = topcoat::router::request::uri(cx);
        uri.query()?.split('&').find_map(|pair| pair.strip_prefix("after="))?.parse().ok()
    };
    last_event_id(cx).and_then(|id| id.parse().ok()).or_else(|| query(cx)).unwrap_or(0)
}

#[route(GET "/instances/{id}/events")]
pub async fn events(cx: &Cx) -> Result<Sse<impl Stream<Item = Result<Event>> + use<>>> {
    let name = instance_id(cx)?;
    let k = kernel(cx).clone();
    // Listen first, then read the file: an entry written in between comes twice and is skipped,
    // never lost.
    let live = k.runner(&name).map_err(Error::msg)?.subscribe();
    let after = after(cx);
    let missed: VecDeque<Entry> = k.store.read(&name).map_err(Error::msg)?.into_iter().filter(|e| e.seq > after).collect();
    let last = missed.back().map_or(after, |e| e.seq);
    let closing = k.closing();
    let feed = Feed { kernel: k, name, live, closing, last, ready: missed };
    let stream = futures_util::stream::unfold(feed, |mut feed| async move {
        let entry = feed.next().await?;
        let data = serde_json::json!({ "seq": entry.seq, "kind": entry.kind.as_str(), "shown": shown(&entry) });
        Some((Ok(Event::new().id(entry.seq.to_string()).data(data.to_string())), feed))
    });
    Ok(Sse::new(stream).keep_alive(KeepAlive::new()))
}

/// The entries one open page has not seen yet, in order.
struct Feed {
    kernel: Arc<Kernel>,
    name: String,
    live: broadcast::Receiver<Entry>,
    closing: tokio::sync::watch::Receiver<bool>,
    last: usize,
    ready: VecDeque<Entry>,
}

impl Feed {
    /// The next entry, or `None` when the stream is to end (the process is stopping).
    async fn next(&mut self) -> Option<Entry> {
        loop {
            if let Some(entry) = self.ready.pop_front() {
                self.last = entry.seq;
                return Some(entry);
            }
            let received = tokio::select! {
                received = self.live.recv() => received,
                _ = self.closing.wait_for(|closing| *closing) => return None,
            };
            match received {
                Ok(entry) if entry.seq > self.last => self.ready.push_back(entry),
                Ok(_) => {} // already sent
                // Fell behind the broadcast: the file has everything.
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    let all = self.kernel.store.read(&self.name).ok()?;
                    self.ready.extend(all.into_iter().filter(|e| e.seq > self.last));
                }
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    }
}

#[route(GET "/healthz")]
pub async fn healthz(cx: &Cx) -> Result<Json<serde_json::Value>> {
    Ok(Json(serde_json::json!({ "ok": true })))
}

/// The look, all in the theme's tokens (`/theme.css`): change the theme and every rule follows.
const STYLE: &str = r#"
@font-face { font-family: Amarante; src: url(/fonts/amarante.ttf); }
@font-face { font-family: DryMono; src: url(/fonts/mono.ttf); }
@font-face { font-family: DryMono; font-weight: bold; src: url(/fonts/mono-bold.ttf); }
@font-face { font-family: DryMono; src: url(/fonts/mono-more.ttf); unicode-range: U+2500-25FF, U+0370-03FF; }
html { background: var(--color-background-body) var(--picture-background) center top / cover no-repeat; min-height: 100%; }
body { margin: 0; font: var(--font-size-body) system-ui; color: var(--color-text-primary); }
main { position: relative; z-index: 1; max-width: 860px; margin: 0 auto; padding: 2rem var(--space-margin) 160px; }
#pet { position: fixed; left: 0; top: 0; width: 0; height: 0; z-index: 0; pointer-events: none; will-change: transform; }
#pet.lane { z-index: 2; }
h1, h2 { font-family: Amarante, serif; font-weight: normal; } h2 { margin-top: 1.6em; }
a { color: var(--color-text-accent); }
/* Glass without a live blur: a blur behind each panel is redrawn by the compositor at every change
   under it, and costs it a buffer per panel. The tint, rim and light line stay. */
.glass { background: var(--color-glass); border: 1px solid var(--color-glass-edge); border-radius: var(--radius-lg);
  box-shadow: 0 8px 24px var(--color-shadow), inset 0 1px 0 var(--color-highlight); }
.look { display: flex; flex-wrap: wrap; gap: var(--space-gap-lg); align-items: center; padding: var(--space-inset-md) var(--space-inset-lg); }
.look label { color: var(--color-text-secondary); display: flex; gap: 6px; align-items: center; }
.tiles { display: grid; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); gap: var(--space-gap-lg); }
.tile { display: block; padding: var(--space-inset-lg); color: inherit; text-decoration: none; }
a.tile:hover { background: var(--color-overlay-hover); }
.tile p { margin: 6px 0 0; color: var(--color-text-secondary); } .tile .last { color: var(--color-text-primary); }
.tile b { margin-right: 8px; } .tile button { margin-top: 10px; }
.working { color: var(--color-warning); } .idle { color: var(--color-success); }
#log { padding: var(--space-inset-sm); list-style: none; } #log:empty { display: none; }
#log li { padding: 6px 10px; border-radius: var(--radius-md); margin: 4px 0; }
#log b { display: inline-block; width: 70px; color: var(--color-text-secondary); font-weight: 500; }
#log .user b, #log .steer b { color: var(--color-text-accent); } #log .asking { opacity: .55; } #log .failed b { color: var(--color-error); }
form { display: inline-flex; gap: 8px; margin-top: 8px; } main > form input { width: 420px; }
input, select, button { font: inherit; padding: 8px 12px; border-radius: var(--radius-md); border: 1px solid var(--color-border-control);
  background: var(--color-background-surface); color: var(--color-text-primary); }
button { cursor: pointer; } button:hover { background: var(--color-overlay-hover); }
button.accent { background: var(--color-accent); color: var(--color-on-accent); border-color: transparent; }
button.accent:hover { background: var(--color-accent-hover); }
.machine { margin-top: 2rem; padding: var(--space-inset-lg); } .machine h2 { margin-top: 0; } .machine p { color: var(--color-text-secondary); }
#machine { font: 14px system-ui; color: var(--color-text-secondary); }
#screen { margin: 0; padding: var(--space-inset-md); min-height: 24em; font: var(--font-size-code) DryMono, monospace; line-height: 1.25;
  background: var(--color-background-surface); border-radius: var(--radius-md); outline: none; white-space: pre; overflow-x: auto; }
#screen.focused { box-shadow: 0 0 0 2px var(--color-accent); }
.keys { position: absolute; opacity: 0; width: 1px; height: 1px; resize: none; pointer-events: none; }
.machine { position: relative; }
#screen .cursor { background: var(--color-accent); color: var(--color-on-accent); }
"#;
