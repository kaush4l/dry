//! An agent's command on this computer, from the question to its end: with a state folder and a home
//! folder of the test's own.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use chat::{Machine, Request, Wish};
use gpui::TestAppContext;

use super::super::{act, does};
use super::*;
use crate::chat::ink;
use crate::{StateSource, tools};

struct Trial {
    root: PathBuf,
    folder: String,
    /// The request of a chat that runs, as the page begins one.
    request: usize,
    asked: Rc<RefCell<Vec<Question>>>,
}

impl Drop for Trial {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root); // the system empties its own folder in the end
    }
}

/// An app whose agents work on this computer and ask as `asks` says.
fn trial(name: &str, asks: &str, cx: &mut TestAppContext) -> Trial {
    cx.executor().allow_parking();
    let root = std::env::temp_dir().join(format!("dry-place-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (state, home) = (root.join("state"), root.join("home"));
    std::fs::create_dir_all(&state).unwrap();
    let store = crate::state::open(&state).unwrap();
    place::set(store.as_ref(), Some("computer"), Some(asks), home.to_str(), None).unwrap();
    cx.update(|cx| cx.set_global(StateSource::Folder(state)));
    Trial { folder: home.join("dev/ada").to_string_lossy().into(), root, request: begins("ada", cx), asked: Rc::default() }
}

/// A request of this agent's begins, in a pane of its own: its number.
fn begins(agent: &str, cx: &mut TestAppContext) -> usize {
    cx.update(|cx| {
        let agents = crate::with_store(cx, |store| store.agents().unwrap()).unwrap();
        ink::begins(&agents, agent, cx)
    })
}

impl Trial {
    fn run(&self, command: &str) -> Work {
        Work::Run { folder: self.folder.clone(), command: command.into(), by: "ada".into() }
    }

    fn there(&self, file: &str) -> bool {
        std::path::Path::new(&self.folder).join(file).exists()
    }

    /// What an agent hears of this work when the person answers `yes`. `stops`: they stop the request as
    /// they answer.
    async fn done(&self, work: Work, yes: bool, stops: bool, cx: &mut TestAppContext) -> Result<String, String> {
        self.done_for(Whose::Chat(self.request), work, yes, stops, cx).await
    }

    async fn done_for(&self, whose: Whose, work: Work, yes: bool, stops: bool, cx: &mut TestAppContext) -> Result<String, String> {
        let (desk, mut wishes) = chat::desk::desk();
        // Asked by the tool itself, so that the one who waits is a real one.
        let (tools, given) = (chat::desk::app(&desk), "home");
        let call = tools.parts.iter().find_map(|part| if let engine::Part::Tool(tool) = part && tool.name == "read" { Some(tool.call.clone()) } else { None }).unwrap();
        let mut waits = Some(call(&format!("page, {given}")));
        let Ok(Request { wish: Wish::Read { .. }, mut answer, .. }) = wishes.recv().await else { panic!("another wish") };
        let asked = self.asked.clone();
        let ask = async |question, _: &mut AsyncApp| {
            asked.borrow_mut().push(question);
            if stops {
                drop(waits.take());
            }
            yes
        };
        does(Machine::Computer, &work, whose, &mut answer, ask, &mut cx.to_async()).await
    }
}

#[gpui::test]
async fn a_command_is_not_run_before_the_persons_yes_and_a_no_is_told_to_the_model(cx: &mut TestAppContext) {
    let trial = trial("asks", "every command", cx);
    let no = trial.done(trial.run("touch made"), false, false, cx).await.unwrap_err();
    assert!(no.starts_with("The person said no to this command, so it was not run."), "{no}");
    assert!(!trial.there("made"));
    let yes = trial.done(trial.run("touch made && echo it is there"), true, false, cx).await.unwrap();
    assert!(yes.starts_with("this computer: ") && yes.contains("it is there"), "{yes}");
    assert!(trial.there("made"));
    let asked = trial.asked.borrow();
    assert_eq!(asked.len(), 2, "each command asks");
    assert_eq!((&asked[1].shown["command"], &asked[1].shown["folder"]), (&json!("touch made && echo it is there"), &json!(trial.folder)), "the whole command, and where");
}

#[gpui::test]
async fn a_yes_that_comes_after_a_stop_runs_nothing(cx: &mut TestAppContext) {
    let trial = trial("stopped", "every command", cx);
    let came = trial.done(trial.run("touch made"), true, true, cx).await;
    assert!(came.unwrap_err().contains("the person stopped the request"));
    assert_eq!(trial.asked.borrow().len(), 1);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(!trial.there("made"));
}

#[gpui::test]
async fn once_a_request_the_first_yes_holds_until_the_request_has_ended(cx: &mut TestAppContext) {
    let mut trial = trial("once", "once a request", cx);
    trial.done(trial.run("true"), false, false, cx).await.unwrap_err();
    trial.done(trial.run("true"), true, false, cx).await.unwrap();
    trial.done(trial.run("true"), false, false, cx).await.unwrap();
    assert_eq!(trial.asked.borrow().len(), 2, "a no is no yes to the next, and the third was not asked about");
    assert!(trial.asked.borrow()[0].shown["yes means"].as_str().unwrap().contains("every other one until the request has ended"));
    cx.update(|cx| ink::ends(trial.request, cx));
    trial.done(trial.run("touch made"), false, false, cx).await.unwrap_err();
    assert!(trial.asked.borrow().len() == 3 && !trial.there("made"), "nothing holds for a request that has ended");
    trial.request = begins("ada", cx);
    trial.done(trial.run("true"), false, false, cx).await.unwrap_err();
    assert_eq!(trial.asked.borrow().len(), 4, "the next request asks again");
}

/// Two panes are at work at once, first with two agents and then with the same one.
#[gpui::test]
async fn a_yes_to_one_request_is_none_to_another_and_ends_with_its_own_alone(cx: &mut TestAppContext) {
    for other in ["bo", "ada"] {
        let trial = trial(&format!("two-{other}"), "once a request", cx);
        let first = Whose::Chat(trial.request);
        trial.done_for(first, trial.run("true"), true, false, cx).await.unwrap();
        // The second begins: the yes to the first is there still, and is none to it.
        let begun = begins(other, cx);
        let second = Whose::Chat(begun);
        trial.done_for(first, trial.run("true"), false, false, cx).await.unwrap();
        assert_eq!(trial.asked.borrow().len(), 1, "{other}: the first was said yes to");
        trial.done_for(second, trial.run("touch made"), false, false, cx).await.unwrap_err();
        assert!(trial.asked.borrow().len() == 2 && !trial.there("made"), "{other}: the second asks for itself, and a no holds");
        // It gets a yes of its own, and ends: the first goes on with its own.
        trial.done_for(second, trial.run("true"), true, false, cx).await.unwrap();
        cx.update(|cx| ink::ends(begun, cx));
        trial.done_for(first, trial.run("true"), false, false, cx).await.unwrap();
        assert_eq!(trial.asked.borrow().len(), 3, "{other}: the end of the second took nothing from the first");
        trial.done_for(second, trial.run("true"), false, false, cx).await.unwrap_err();
        cx.update(|cx| ink::ends(trial.request, cx));
        trial.done_for(first, trial.run("touch made"), false, false, cx).await.unwrap_err();
        assert!(trial.asked.borrow().len() == 5 && !trial.there("made"), "{other}: each yes ended with its own");
    }
}

#[gpui::test]
async fn never_asks_about_nothing_and_a_file_is_never_asked_about(cx: &mut TestAppContext) {
    let never = trial("never", "never", cx);
    never.done(never.run("touch made"), false, false, cx).await.unwrap();
    assert!(never.there("made") && never.asked.borrow().is_empty());
    let every = trial("files", "every command", cx);
    let write = Work::Write { folder: every.folder.clone(), path: "a.py".into(), text: "print(1)\n".into() };
    every.done(write, false, false, cx).await.unwrap();
    assert!(every.there("a.py") && every.asked.borrow().is_empty());
}

#[gpui::test]
async fn a_path_out_of_the_folder_is_refused_by_name_by_root_and_by_link(cx: &mut TestAppContext) {
    let trial = trial("outside", "every command", cx);
    let write = |path: &str| Work::Write { folder: trial.folder.clone(), path: path.into(), text: "x".into() };
    trial.done(write("in.txt"), false, false, cx).await.unwrap();
    std::os::unix::fs::symlink(&trial.root, std::path::Path::new(&trial.folder).join("out")).unwrap();
    for path in ["../bo/a.txt", "/tmp/dry-outside.txt", "out/a.txt", "out/state/agents-work.json"] {
        assert!(trial.done(write(path), false, false, cx).await.is_err(), "{path}");
    }
    assert!(!trial.root.join("a.txt").exists() && !trial.root.join("home/dev/bo").exists());
    let elsewhere = Work::Write { folder: trial.root.join("state").to_string_lossy().into(), path: "agents-work.json".into(), text: "{}".into() };
    assert!(trial.done(elsewhere, false, false, cx).await.is_err(), "a folder that is not in the agents' home");
}

/// (Every key of the app is in its environment under some name; one is put there for this test alone.)
#[gpui::test]
async fn a_command_is_not_handed_the_keys_of_the_app(cx: &mut TestAppContext) {
    let trial = trial("keys", "never", cx);
    let handed = trial.done(trial.run("env | cut -d= -f1 | sort | tr '\\n' ' '"), false, false, cx).await.unwrap();
    // What cargo gives this test stands for the app's own variables.
    assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
    assert!(!handed.contains("CARGO_MANIFEST_DIR") && !handed.contains("API_KEY"), "{handed}");
    assert!(handed.contains("PATH") && handed.contains("HOME"), "{handed}");
}

#[gpui::test]
async fn what_goes_on_is_listed_for_the_person_and_ended_by_their_button(cx: &mut TestAppContext) {
    let trial = trial("runs", "every command", cx);
    let name = format!("server-{}", std::process::id());
    let start = Work::Start { folder: trial.folder.clone(), name: name.clone(), command: "sleep 300".into(), by: "ada".into() };
    trial.done(start.clone(), false, false, cx).await.unwrap_err();
    trial.done(start, true, false, cx).await.unwrap();
    let state = |came: Value| came["runs"].as_array().unwrap().iter().find(|run| run["name"] == *name).map(|run| run["state"].as_str().unwrap().to_string());
    let mut app = cx.to_async();
    assert_eq!(state(act(Machine::Computer, &trial.folder, "runs", json!({}), &mut app).await.unwrap()).as_deref(), Some("running"));
    act(Machine::Computer, &trial.folder, "stop", json!({ "name": name }), &mut app).await.unwrap();
    assert_ne!(state(act(Machine::Computer, &trial.folder, "runs", json!({}), &mut app).await.unwrap()).as_deref(), Some("running"));
}

#[test]
fn the_card_hides_no_letter_of_the_command() {
    assert_eq!(told_whole("echo a\nrm b"), "echo a\nrm b");
    assert_eq!(told_whole("echo \u{202e}x\u{200b}\r\u{1b}[8m"), "echo \\u{202e}x\\u{200b}\\u{d}\\u{1b}[8m");
}

/// The agents of the sandbox work in the instance that is open: another agent's terminal leaves it open.
#[test]
fn the_terminal_beside_an_agent_on_the_computer_changes_no_other_agents_sandbox() {
    let folder = std::env::temp_dir().join(format!("dry-place-terminal-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let store = crate::store::Database::in_memory();
    for _ in 0..2 {
        tools::call(&store, "start_session", json!({ "kind": "shell", "mode": "embedded" })).unwrap();
    }
    tools::call(&store, "set_preferences", json!({ "session": "shell-1" })).unwrap();
    let id = new_terminal(&store, folder.to_str().unwrap()).unwrap();
    assert_eq!(sessions::read(&store, &id).unwrap().mode, dry_core::machine::Mode::Native);
    assert_eq!(super::super::picked(&store).map(|session| session.id).as_deref(), Some("shell-1"));
    std::fs::remove_dir_all(&folder).unwrap();
}

/// The chat works in a request that got its yes, and a quest works beside it; then the other way round.
#[gpui::test]
async fn the_chats_yes_holds_for_no_quest_and_a_quests_for_no_chat(cx: &mut TestAppContext) {
    let trial = trial("whose", "once a request", cx);
    trial.done_for(Whose::Quest, trial.run("true"), true, false, cx).await.unwrap();
    trial.done(trial.run("true"), true, false, cx).await.unwrap();
    assert_eq!(trial.asked.borrow().len(), 2, "the quest's yes was none of the chat's");
    trial.done(trial.run("true"), false, false, cx).await.unwrap();
    assert_eq!(trial.asked.borrow().len(), 2, "the chat's own yes holds for its request");
    trial.done_for(Whose::Quest, trial.run("touch made"), false, false, cx).await.unwrap_err();
    assert_eq!(trial.asked.borrow().len(), 3, "and not for the quest");
    assert!(!trial.there("made"));
}
