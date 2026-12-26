//! held.rs: a program that thinks, held open in a session for the chat and the quests: the same one that holds an
//! instance's (`dry_agent::session`), with the engine's tools and no other. Its file says how it is started so
//! (`session:` in `models/{name}/model.md`); one that has no such line is asked once for each answer.
//!
//! ```text
//!   ReactEngine ─► News ─► here ─► session::ask ─► the program, all the while
//!        ▲                  └ Growing, whole each time ─► Heard, only what is new of it
//!        └── its words, its calls, what it took
//! ```

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use dry_agent::{Stop, session};
use dry_core::engine::wire::{Growing, session as wire};
use dry_core::engine::{Endpoint, KeyAs, Request};
use engine::inference::Heard;
use engine::inference::session::{Held, Holds};
use serde_json::Value;

struct Holder {
    endpoint: Endpoint,
    file: PathBuf,
    line: String,
}

/// Who holds this program open; none where its file has no line for that, or it reads nothing while it goes on.
pub fn holder(endpoint: &Endpoint, file: PathBuf) -> Option<Held> {
    let endpoint = wire::of(endpoint).filter(wire::talks)?;
    let line = format!("{} {}{}", file.display(), endpoint.program.as_ref()?.session, if endpoint.model.is_empty() { String::new() } else { format!(" ({})", endpoint.model) });
    Some(Held(Arc::new(Holder { endpoint, file, line })))
}

impl Holds for Holder {
    fn ask(&self, key: &str, news: &Value, is_let_go: &Arc<AtomicBool>, hears: &mut dyn FnMut(Heard)) -> Result<Value, String> {
        let request = Request { path: String::new(), headers: Vec::new(), key: KeyAs::Bearer, body: news.clone() };
        let mut told = Told::default();
        let reply = session::ask(key, &self.file, &self.endpoint, &request, &Stop::by(is_let_go.clone()), &mut |so_far| told.tells(so_far, hears))?;
        serde_json::from_str(&reply.body).map_err(|problem| format!("{}: its answer could not be read: {problem}", self.endpoint.name))
    }

    fn end(&self, key: &str) {
        session::end(key);
    }

    fn line(&self) -> &str {
        &self.line
    }
}

/// How much of an answer was told already.
#[derive(Default)]
struct Told {
    thought: usize,
    words: usize,
    waits: Option<wire::Limit>,
}

impl Told {
    fn tells(&mut self, so_far: &Growing, hears: &mut dyn FnMut(Heard)) {
        if so_far.waits.is_some() && so_far.waits != self.waits {
            hears(Heard::WaitsForPlan(so_far.waits.as_ref().and_then(|limit| limit.resets)));
        }
        self.waits = so_far.waits.clone();
        for (told, now, heard) in [(&mut self.thought, &so_far.thought, Heard::Thinks as fn(_) -> _), (&mut self.words, &so_far.words, Heard::Writes as fn(_) -> _)] {
            // (Another message began: it is told from its first letter.)
            let from = if now.len() < *told { 0 } else { *told };
            if let Some(new) = now.get(from..).filter(|new| !new.is_empty()) {
                hears(heard(new));
            }
            *told = now.len();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_new_of_an_answer_is_told_and_that_it_waits_once() {
        let (mut told, mut heard) = (Told::default(), Vec::new());
        let limit = wire::Limit { kind: "five_hour".into(), full: None, resets: Some(9), is_reached: true, is_beyond: false };
        let of = |thought: &str, words: &str, waits: bool| Growing { thought: thought.into(), words: words.into(), waits: waits.then(|| limit.clone()), ..Growing::default() };
        for so_far in [of("", "", true), of("", "", true), of("Hm", "", false), of("Hm.", "He", false), of("Hm.", "Hello", false), of("", "A", false)] {
            told.tells(&so_far, &mut |one| heard.push(format!("{one:?}")));
        }
        assert_eq!(heard, ["WaitsForPlan(Some(9))", "Thinks(\"Hm\")", "Thinks(\".\")", "Writes(\"He\")", "Writes(\"llo\")", "Writes(\"A\")"]);
    }

    #[test]
    fn one_that_reads_nothing_while_it_goes_on_is_asked_once_for_each_answer() {
        let of = |line: &str| Endpoint::read("mine", &format!("Mine.\n\n## endpoint\n- api: command\n- program: mine\n- arguments: -p\n{line}")).unwrap();
        assert!(holder(&of("- session: -p --input-format stream-json\n"), "/bin/mine".into()).is_some());
        assert!(holder(&of("- session: exec --json\n"), "/bin/mine".into()).is_none() && holder(&of(""), "/bin/mine".into()).is_none());
    }

    /// The program that stands in, in a folder of its own, asked by the agent ada of a chat.
    #[cfg(unix)]
    struct Chat {
        folder: PathBuf,
        store: Arc<dyn engine::Store>,
        settings: chat::Settings,
    }

    #[cfg(unix)]
    impl Chat {
        fn new(test: &str, steps: &[&str]) -> Chat {
            use std::os::unix::fs::PermissionsExt;
            let folder = std::env::temp_dir().join(format!("dry-held-{}-{test}", std::process::id()));
            std::fs::create_dir_all(&folder).unwrap();
            let file = folder.join("plays");
            std::fs::write(&file, include_str!("../../../agent/src/stand_in/session.sh")).unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o700)).unwrap();
            std::fs::write(folder.join("steps"), steps.join("\n")).unwrap();
            let line = "-p --input-format stream-json --model={model} --resume={id} --address={address} --instructions={instructions}";
            let text = format!("Plays.\n\n## endpoint\n- api: command\n- program: {}\n- model: stand-in-1\n- session: {line}\n", file.display());
            let endpoint = Endpoint::read("plays", &text).unwrap();
            let held = holder(&endpoint, file.clone());
            let program = chat::Program { file: file.display().to_string(), held, ..chat::Program::default() };
            let settings = chat::Settings { api: endpoint.api.clone(), model: endpoint.model.clone(), program: Some(program), ..chat::Settings::default() };
            let store = crate::chat::tests::store_over(Arc::new(engine::Memory::default()));
            chat::agents::make(&store, "ada", "", "").unwrap();
            chat::agents::set(&store, "ada", "tools", "theme").unwrap();
            Chat { folder, store, settings }
        }

        fn says(&self, words: &str, stop: &chat::Stop) -> chat::Sent {
            let themes = chat::Themes::of(vec![("Default".into(), vec!["light".into(), "dark".into()])]);
            let tools = chat::toolbox(Arc::new(std::sync::Mutex::new(themes)), &chat::Desk::closed());
            pollster::block_on(chat::send(&self.store, &tools, chat::inference(&self.settings), "ada", words, stop))
        }

        fn heard(&self) -> String {
            std::fs::read_to_string(self.folder.join("heard")).unwrap_or_default()
        }

        fn runs(&self) -> bool {
            let pid = std::fs::read_to_string(self.folder.join("pid")).unwrap_or_default();
            !pid.trim().is_empty() && std::process::Command::new("kill").args(["-0", pid.trim()]).output().unwrap().status.success()
        }
    }

    #[cfg(unix)]
    impl Drop for Chat {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }

    /// The engine, the session, the server of its tools and the program, together: with one agent's tools and no
    /// other, killed in the middle, and gone on with.
    #[cfg(unix)]
    #[test]
    fn an_agent_works_in_a_session_and_goes_on_in_it_once_its_program_was_killed() {
        let steps = ["call goal.write {\"text\":\"The app is dark\"}", "die", "call theme.apply_specific {\"name\":\"Default\",\"variation\":\"dark\"}", "words It is dark now.", "end"];
        let chat = Chat::new("works", &steps);
        let sent = chat.says("Make it dark", &chat::Stop::default());
        let heard = chat.heard();
        assert_eq!(sent.reply.as_deref(), Ok("It is dark now."), "{heard}");
        let starts: Vec<&str> = heard.lines().filter(|line| line.starts_with("start")).collect();
        assert_eq!((starts.len(), starts[0].contains("--resume"), starts[1].contains("--resume=s-")), (2, false, true), "{heard}");
        let tools = std::fs::read_to_string(chat.folder.join("tools")).unwrap();
        assert!(tools.contains("theme__apply") && !tools.contains("files__") && !tools.contains("terminal__"), "{tools}");
        // What each answer took stands in its steps, for the page.
        let took: Vec<engine::inference::took::Took> = sent.steps.iter().filter(|(what, _)| what == "took").map(|(_, took)| serde_json::from_str(took).unwrap()).collect();
        assert!(took.len() >= 2 && took.iter().all(|took| (took.read, took.cached, took.kept, took.wrote) == (Some(2102), Some(2000), Some(100), Some(40))), "{took:?}");
        assert!(took.iter().any(|took| took.plan.first().is_some_and(|plan| plan.full == Some(27))), "{took:?}");
        assert!(!chat.runs(), "it is over, and so is its program");
    }

    #[cfg(unix)]
    #[test]
    fn a_stop_ends_the_program_of_a_session_in_the_middle_of_an_answer() {
        let chat = Chat::new("stops", &["sleep 60", "words Too late.", "end"]);
        let (stop, began) = (chat::Stop::default(), std::time::Instant::now());
        let (stops, pid) = (stop.clone(), chat.folder.join("pid"));
        let person = std::thread::spawn(move || {
            while !pid.exists() {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            stops.now();
        });
        assert_eq!(chat.says("Wait", &stop).reply, Err(engine::Error::ByPerson));
        person.join().unwrap();
        let is_gone = (0..100).any(|_| !chat.runs() || { std::thread::sleep(std::time::Duration::from_millis(50)); false });
        assert!(is_gone && began.elapsed().as_secs() < 30, "{:?}", began.elapsed());
    }
}
