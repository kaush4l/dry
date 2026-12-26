//! What thinks on this machine, for the devices paired with it: a browser
//! page has no programs and reaches no server beside this one, so it asks
//! here (`dry_server::Thinks` has the routes and who may).
//!
//! ```text
//!   a page's model file: api chat, address https://this-machine/v1/thinks, model `claude`
//!        └─► POST …/chat/completions ─► the preset the person said yes to ─► the program, on this machine
//!                                   └─► `1234/small` ─► the server at that port here, its model `small`:
//!                                       one that is looked for, or that of the model picked here
//! ```
//!
//! It is the same yes, the same file and the same way of asking as when the
//! person chats here (`models/think.rs`): only the words come from the page.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use chat::Settings;
use dry_core::Preferences;
use dry_core::models::kept_as;
use dry_core::remote::{Code, Problem, Thinker};
use dry_server::Thinks;
use engine::inference::Picture;
use engine::inference::address::is_here;
use serde_json::{Value, json};

use crate::models::{AGREED, Current, look, programs, think};
use crate::state;
use super::Shelf;

/// How often an asking looks whether anybody still waits.
const LOOK: Duration = Duration::from_millis(20);

pub struct ForPages {
    pub shelf: Arc<dyn Shelf>,
}

impl ForPages {
    fn current(&self) -> Result<Current, String> {
        let store = self.shelf.open()?;
        let preferences: Preferences = state::read_or_new(store.as_ref(), state::PREFERENCES);
        Ok(Current::read(store.as_ref(), &preferences, "en-US", &mut Vec::new()))
    }

    /// What a request's `model` names, ready to be asked.
    fn settings(&self, name: &str) -> Result<Settings, Problem> {
        let current = self.current().map_err(|why| Problem::new(Code::Internal, why))?;
        if let Some((port, model)) = name.split_once('/') {
            // (A page names no address.)
            let base = port.parse().ok().and_then(|port: u16| beside(&current).remove(&port));
            let base = base.ok_or_else(|| Problem::new(Code::NotFound, format!("{name}: no server is looked for at port {port} here.")))?;
            return Ok(Settings { api: "chat".into(), base, model: model.to_string(), ..Settings::default() });
        }
        let agreed = preset(name).is_some_and(|preset| current.agreed(preset));
        if !agreed {
            return Err(Problem::new(Code::BadRequest, format!("{name}: this computer starts it only after you said yes to its line.")));
        }
        think::by_its_file(name, &current).filter(Settings::is_connected).ok_or_else(|| Problem::new(Code::NotFound, format!("{name}: not found on this computer.")))
    }
}

/// The port of a model's server on this machine, however its address is written.
fn port_here(address: &str) -> Option<u16> {
    let host_and_port = address.strip_prefix("http://").filter(|_| is_here(address))?.trim_end_matches('/').strip_suffix("/v1")?;
    host_and_port.rsplit_once(':')?.1.parse().ok()
}

/// The file of the model that thinks here, where it has one.
fn picked(current: &Current) -> Option<&dry_core::engine::Endpoint> {
    current.endpoints.get(current.picks.think.as_ref()?)
}

/// The servers beside this one that a page may ask, by port: those that are looked for, and the one that thinks here.
fn beside(current: &Current) -> BTreeMap<u16, String> {
    let its = picked(current).map(|picked| picked.address.trim_end_matches('/').to_string());
    look::here().into_iter().chain(its).filter_map(|address| Some((port_here(&address)?, address))).collect()
}

fn preset(name: &str) -> Option<&'static dry_core::engine::Endpoint> {
    dry_core::models::presets().iter().find(|preset| preset.name == name && preset.program.is_some() && !preset.only_steps)
}

impl Thinks for ForPages {
    fn programs(&self) -> Vec<Thinker> {
        let current = self.current().unwrap_or_default();
        programs::known().into_iter().map(|(preset, thinker)| Thinker { agreed: current.agreed(preset), picked: current.picks.think.as_deref() == Some(&*preset.name), ..thinker }).collect()
    }

    fn servers(&self) -> Vec<Thinker> {
        let mut found = Vec::new();
        let current = self.current().unwrap_or_default();
        let picked = picked(&current).and_then(|picked| Some((port_here(&picked.address)?, picked)));
        std::thread::scope(|scope| {
            let asked: Vec<_> = beside(&current).into_iter().map(|(port, base)| (port, scope.spawn(move || pollster::block_on(chat::models(&Settings { base, ..Settings::default() }))))).collect();
            for (port, listed) in asked {
                let its = picked.filter(|(at, _)| *at == port).map(|(_, picked)| picked);
                let one = |model: &str| Thinker { name: format!("{port}/{model}"), agreed: true, picked: its.is_some_and(|picked| picked.model == model), ..Thinker::default() };
                match (listed.join(), its) {
                    (Ok(Ok(models)), _) => found.extend(models.into_iter().map(|model| Thinker {
                        there: true,
                        holds: model.holds.and_then(|holds| u32::try_from(holds).ok()),
                        sees_pictures: model.makes.sees_pictures,
                        ..one(&model.name)
                    })),
                    // (Its server may be off for now: it is still the one that thinks here, and a page is to know it.)
                    (_, Some(picked)) => found.push(Thinker { holds: picked.holds, ..one(&picked.model) }),
                    _ => {}
                }
            }
        });
        found
    }

    /// Only a preset of the app's, and only by the line that was shown.
    fn allow(&self, name: &str, line: &str) -> Result<String, Problem> {
        let own = preset(name).and_then(|preset| preset.program.as_ref()).ok_or_else(|| Problem::new(Code::NotFound, format!("{name}: not a program this app knows.")))?;
        if own.line() != line {
            return Err(Problem::new(Code::Stale, format!("{name}: its line is another one here now: look again before you say yes.")));
        }
        let keep = || -> Result<(), String> {
            let store = self.shelf.open()?;
            let mut preferences: Preferences = state::changeable(state::read_or_new(store.as_ref(), state::PREFERENCES))?;
            preferences.parameters.insert(kept_as(name, AGREED), line.to_string());
            state::write(store.as_ref(), state::PREFERENCES, None, &preferences)
        };
        keep().map_err(|why| Problem::new(Code::Internal, why))?;
        Ok(format!("{name}: it may think here from now on"))
    }

    fn ask(&self, request: Value, gone: Arc<AtomicBool>) -> Result<Receiver<String>, Problem> {
        let settings = self.settings(request["model"].as_str().unwrap_or_default())?;
        let (prompt, picture) = asked(&request);
        if prompt.trim().is_empty() {
            return Err(Problem::new(Code::BadRequest, "There is nothing to answer in it."));
        }
        let in_pieces = request["stream"] == true;
        let (tell, told) = channel();
        std::thread::spawn(move || {
            let thinks = chat::inference(&settings);
            let mut answer = thinks.ask(&prompt, picture.as_ref());
            let mut context = Context::from_waker(Waker::noop());
            let came = loop {
                if let Poll::Ready(came) = answer.as_mut().poll(&mut context) {
                    break came;
                }
                // (Let go of, the asking ends, and a program with all it started.)
                if gone.load(Ordering::Relaxed) {
                    return;
                }
                std::thread::sleep(LOOK);
            };
            // (Nobody may be there to hear it any more.)
            let _ = tell.send(answer_of(came.map_err(|problem| problem.to_string()), in_pieces));
        });
        Ok(told)
    }
}

/// An answer as model servers write one: events, or one JSON text. A program gives it whole either way.
fn answer_of(came: Result<String, String>, in_pieces: bool) -> String {
    let kind = if in_pieces { "delta" } else { "message" };
    let answer = match came {
        Ok(words) => json!({ "choices": [{ "index": 0, kind: { "role": "assistant", "content": words }, "finish_reason": "stop" }] }),
        Err(problem) => json!({ "error": { "message": problem } }),
    };
    if in_pieces { format!("data: {answer}\n\ndata: [DONE]\n\n") } else { answer.to_string() }
}

/// The words of a request's messages, one after the other, and its last picture.
fn asked(request: &Value) -> (String, Option<Picture>) {
    let (mut words, mut picture) = (Vec::new(), None);
    for message in request["messages"].as_array().into_iter().flatten() {
        match &message["content"] {
            Value::String(said) => words.push(said.as_str()),
            Value::Array(parts) => {
                for part in parts {
                    words.extend(part["text"].as_str());
                    // (Only one that is in the request itself: this machine fetches nothing for a page.)
                    let address = part["image_url"]["url"].as_str().filter(|address| address.starts_with("data:image/"));
                    picture = address.map(|address| Picture { address: address.to_string() }).or(picture);
                }
            }
            _ => {}
        }
    }
    (words.join("\n\n"), picture)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::shelf::InMemory;

    fn here() -> ForPages {
        ForPages { shelf: Arc::new(InMemory::new()) }
    }

    fn request(model: &str) -> Value {
        json!({ "model": model, "messages": [{ "role": "user", "content": "Hi" }] })
    }

    #[test]
    fn a_program_is_asked_only_after_the_yes_to_the_very_line_that_was_shown() {
        let here = here();
        let ask = |model: &str| here.ask(request(model), Arc::default()).map(|_| ()).unwrap_err();
        assert!(ask("claude").error.contains("only after you said yes"));
        assert_eq!(here.allow("claude", "claude --anything").unwrap_err().code, Code::Stale);
        assert_eq!(here.allow("rm", "rm -rf").unwrap_err().code, Code::NotFound);
        assert!(ask("claude").error.contains("only after you said yes"), "neither was a yes");
        let line = preset("claude").unwrap().program.as_ref().unwrap().line();
        here.allow("claude", &line).unwrap();
        assert!(here.current().unwrap().agreed(preset("claude").unwrap()));
    }

    #[test]
    fn an_answer_is_written_as_it_was_asked_for() {
        let whole: Value = serde_json::from_str(&answer_of(Ok("51.".into()), false)).unwrap();
        assert_eq!(whole["choices"][0]["message"]["content"], "51.");
        let piece = answer_of(Ok("51.".into()), true);
        let first: Value = serde_json::from_str(piece.lines().next().unwrap().strip_prefix("data: ").unwrap()).unwrap();
        assert_eq!((&first["choices"][0]["delta"]["content"], piece.ends_with("data: [DONE]\n\n")), (&json!("51."), true));
        assert_eq!(serde_json::from_str::<Value>(&answer_of(Err("no".into()), false)).unwrap()["error"]["message"], "no");
    }

    /// What a page is told of the model that is picked here, with this address in its file.
    fn picked_at(address: &str) -> Vec<Thinker> {
        let here = here();
        let store = here.shelf.open().unwrap();
        let file = format!("Mine.\n\n## endpoint\n- api: chat\n- address: {address}\n- model: of-this-test\n");
        store.write_bytes("models/mine.md", file.as_bytes()).unwrap();
        let mut preferences = Preferences::default();
        preferences.models.think = Some("mine".into());
        state::write(store.as_ref(), state::PREFERENCES, None, &preferences).unwrap();
        drop(store);
        here.servers().into_iter().filter(|one| one.picked).collect()
    }

    /// A port of this machine that nothing listens at.
    fn free_port() -> u16 {
        std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
    }

    /// A server of models that has only this one, for as many askings as there may be.
    fn a_server_with(model: &str) -> u16 {
        use std::io::{Read as _, Write as _};
        let listens = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listens.local_addr().unwrap().port();
        let body = json!({ "object": "list", "data": [{ "id": model, "object": "model" }] }).to_string();
        std::thread::spawn(move || {
            for mut asked in listens.incoming().flatten() {
                let _ = asked.read(&mut [0; 4096]);
                let _ = write!(asked, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
            }
        });
        port
    }

    #[test]
    fn the_picked_model_is_told_to_a_page_however_its_address_is_written_and_while_its_server_is_off() {
        let port = free_port();
        for address in [format!("http://127.0.0.1:{port}/v1"), format!("http://localhost:{port}/v1"), format!("http://[::1]:{port}/v1/")] {
            let told: Vec<_> = picked_at(&address).into_iter().map(|one| (one.name, one.agreed, one.there)).collect();
            assert_eq!(told, [(format!("{port}/of-this-test"), true, false)], "{address}");
        }
        assert_eq!(picked_at("https://far.example/v1"), [], "one that is not on this machine is asked by this machine alone");
    }

    #[test]
    fn a_picked_model_is_there_where_its_server_has_it_and_is_not_told_where_it_has_it_no_more() {
        let told = |port: u16| picked_at(&format!("http://localhost:{port}/v1")).into_iter().map(|one| one.there).collect::<Vec<_>>();
        assert_eq!(told(a_server_with("of-this-test")), [true]);
        assert_eq!(told(a_server_with("another")), [false; 0]);
    }

    #[test]
    fn a_page_names_no_address_of_its_own() {
        for model in ["22/small", "1234@far.example/small", "../small", "nobody"] {
            assert!(here().ask(request(model), Arc::default()).is_err(), "{model}");
        }
    }

    #[test]
    fn the_words_of_a_request_are_put_together_and_only_a_picture_that_is_in_it_is_shown() {
        let request = json!({ "messages": [
            { "role": "system", "content": "Be short." },
            { "role": "user", "content": [{ "type": "text", "text": "What is it?" }, { "type": "image_url", "image_url": { "url": "http://127.0.0.1:1/a.png" } }] },
        ] });
        assert_eq!(asked(&request), ("Be short.\n\nWhat is it?".to_string(), None));
        let request = json!({ "messages": [{ "content": [{ "image_url": { "url": "data:image/png;base64,AA==" } }] }] });
        assert_eq!(asked(&request).1.unwrap().address, "data:image/png;base64,AA==");
    }
}
