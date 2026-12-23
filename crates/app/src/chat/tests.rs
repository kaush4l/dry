//! What the chat page does with a request that cannot be answered, in a window of GPUI's own for
//! tests. No model is asked: at the address they name, on this computer, nothing answers.

use std::sync::atomic::{AtomicBool, Ordering};

use chat::over_shipped;
use dry_core::Look;
use engine::{Files, Markdown, Memory};
use gpui::{TestAppContext, WindowHandle};

use super::*;

/// What a page reads of the app before it can be drawn.
pub(crate) fn ready(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_component::init(cx);
        cx.set_global(CurrentLook(Look::new(dry_core::Theme::built_in())));
    });
}

pub(crate) fn store_over(files: Arc<dyn Files>) -> Arc<dyn Store> {
    over_shipped(Arc::new(Markdown::new(files)))
}

/// Files with no room for more, once that is said.
#[derive(Default)]
struct Room(Memory, AtomicBool);

impl Files for Room {
    fn bytes(&self, path: &str) -> Result<Option<Vec<u8>>, Error> {
        self.0.bytes(path)
    }
    fn write(&self, path: &str, text: &str) -> Result<(), Error> {
        if self.1.load(Ordering::Relaxed) { Err(Error::file(path, "no room")) } else { self.0.write(path, text) }
    }
    fn names(&self, folder: &str) -> Vec<String> {
        self.0.names(folder)
    }
    fn folders(&self, folder: &str) -> Vec<String> {
        self.0.folders(folder)
    }
    fn remove(&self, path: &str) -> Result<(), Error> {
        self.0.remove(path)
    }
}

/// The page, open on ada with bo beside, and a model connected that will not answer. Neither works in
/// the instance: getting its folder ready would wait for this page, and here all is one thread.
fn page(store: &Arc<dyn Store>, cx: &mut TestAppContext) -> WindowHandle<Page> {
    ready(cx);
    chat::save_settings(store, &Settings { base: "http://127.0.0.1:9/v1".into(), model: "m".into(), ..Settings::default() }).unwrap();
    for name in ["ada", "bo"] {
        chat::agents::make(store, name, "", "").unwrap();
        chat::agents::set(store, name, "tools", "theme").unwrap();
    }
    let page = cx.add_window(|window, cx| Page::new(store.clone(), window, cx));
    open(&page, "ada", cx);
    page
}

/// Another agent is pressed in the strip; what was asked goes on.
fn show(page: &WindowHandle<Page>, name: &str, cx: &mut TestAppContext) {
    page.update(cx, |page, window, cx| page.open_chat(name.into(), window, cx)).unwrap();
}

/// The same, and what it reads is there.
fn open(page: &WindowHandle<Page>, name: &str, cx: &mut TestAppContext) {
    show(page, name, cx);
    cx.run_until_parked();
}

fn typed(page: &WindowHandle<Page>, words: &str, cx: &mut TestAppContext) {
    page.update(cx, |page, window, cx| {
        page.said.update(cx, |said, cx| said.set_value(words.to_string(), window, cx));
        page.send(window, cx);
    })
    .unwrap();
}

/// The problem shown, and what the box holds.
fn shows(page: &WindowHandle<Page>, cx: &mut TestAppContext) -> (Option<String>, String) {
    page.update(cx, |page, _, cx| (page.problem.clone(), page.said.read(cx).value().to_string())).unwrap()
}

/// Until the request has ended: it asks a few times before it gives up.
fn wait_for_the_end(page: &WindowHandle<Page>, cx: &mut TestAppContext) {
    for _ in 0..200 {
        cx.executor().advance_clock(FOLLOW);
        cx.run_until_parked();
        if page.update(cx, |page, _, _| page.running.is_none()).unwrap() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("the request goes on");
}

#[gpui::test]
fn why_a_request_stopped_is_there_when_its_agent_is_opened_again(cx: &mut TestAppContext) {
    let store = store_over(Arc::new(Memory::default()));
    let page = page(&store, cx);
    typed(&page, "Say hello.", cx);
    show(&page, "bo", cx);
    wait_for_the_end(&page, cx);
    assert_eq!(shows(&page, cx), (None, String::new()), "the agent shown did not stop");
    open(&page, "ada", cx);
    let (problem, held) = shows(&page, cx);
    assert!(problem.is_some_and(|problem| problem.contains("127.0.0.1:9")));
    assert_eq!(held, "", "what was said is in the chat, not in the box");
    assert_eq!(store.messages("ada").unwrap()[0].words, "Say hello.");

    typed(&page, "Again.", cx);
    assert_eq!(shows(&page, cx).0, None, "the next request begins without it");
    wait_for_the_end(&page, cx);
}

#[gpui::test]
fn what_could_not_be_kept_is_back_in_the_box_of_its_agent(cx: &mut TestAppContext) {
    let files = Arc::new(Room::default());
    let store = store_over(files.clone());
    let page = page(&store, cx);
    files.1.store(true, Ordering::Relaxed);
    typed(&page, "A long request.", cx);
    wait_for_the_end(&page, cx);
    let (problem, held) = shows(&page, cx);
    assert!(problem.is_some_and(|problem| problem.contains("no room")));
    assert_eq!(held, "A long request.");

    // The same while another agent is shown; and what was typed meanwhile is not written over.
    typed(&page, "A long request.", cx);
    show(&page, "bo", cx);
    wait_for_the_end(&page, cx);
    assert_eq!(shows(&page, cx).1, "", "it is not for this agent");
    open(&page, "ada", cx);
    assert_eq!(shows(&page, cx).1, "A long request.");
}

#[gpui::test]
fn nothing_is_said_for_the_person_while_no_model_is_connected(cx: &mut TestAppContext) {
    let store = store_over(Arc::new(Memory::default()));
    let page = page(&store, cx);
    let said = page.update(cx, |page, _, cx| {
        page.settings = Settings::default();
        // As a button in an old reply does.
        page.say("Yes, go on.".into(), cx)
    });
    assert!(!said.unwrap());
    typed(&page, "Typed.", cx);
    cx.run_until_parked();
    let (problem, held) = shows(&page, cx);
    assert_eq!((problem.as_deref(), held.as_str()), (Some(cx.update(|cx| language(cx).say(word::CONNECT_FIRST))), "Typed."));
    assert_eq!(store.messages("ada").unwrap(), []);
}

/// One whose files cannot be read is not lost: it can be cleared.
#[gpui::test]
fn a_chat_that_cannot_be_read_can_be_cleared(cx: &mut TestAppContext) {
    let files: Arc<dyn Files> = Arc::new(Memory::default());
    files.write("agents/ada/history.jsonl", "no message\n").unwrap();
    let store = store_over(files);
    let page = page(&store, cx);
    let can_clear = |cx: &mut TestAppContext| page.update(cx, |page, _, _| page.view.is_none() && page.problem.is_some() && !page.has_nothing_to_clear()).unwrap();
    assert!(can_clear(cx));
    page.update(cx, |page, _, cx| page.clear(cx)).unwrap();
    cx.run_until_parked();
    assert!(page.update(cx, |page, _, _| page.view.is_some() && page.problem.is_none()).unwrap());
}

#[gpui::test]
fn a_chat_is_not_cleared_while_its_agents_maker_works(cx: &mut TestAppContext) {
    let store = store_over(Arc::new(Memory::default()));
    let page = page(&store, cx);
    typed(&page, "Say hello.", cx);
    wait_for_the_end(&page, cx);
    chat::agents::set(&store, "ada", "team", "bo").unwrap();
    open(&page, "bo", cx);
    typed(&page, "Go on.", cx);
    show(&page, "ada", cx);
    let clear = |cx: &mut TestAppContext| page.update(cx, |page, _, cx| page.clear(cx)).unwrap();
    clear(cx);
    assert_eq!(store.messages("ada").unwrap()[0].words, "Say hello.", "bo may have asked it");
    wait_for_the_end(&page, cx);
    clear(cx);
    assert!(store.messages("ada").unwrap().is_empty());
}

#[gpui::test]
fn how_the_last_request_ended_is_told_after_the_app_was_closed_unless_by_a_reply(cx: &mut TestAppContext) {
    let store = store_over(Arc::new(Memory::default()));
    let first = page(&store, cx);
    typed(&first, "Say hello.", cx);
    wait_for_the_end(&first, cx);
    // Another page over the same files, as after a reload: it was told nothing.
    let again = cx.add_window(|window, cx| Page::new(store.clone(), window, cx));
    open(&again, "ada", cx);
    let told = |view: &View, cx: &mut TestAppContext| cx.update(|cx| draw::ended(view, &ink::Ink::of(cx)).map(|words| words.to_string()));
    let view = again.update(cx, |page, _, _| page.view.clone()).unwrap().unwrap();
    assert!(told(&view, cx).is_some_and(|words| words.contains("127.0.0.1:9")));
    assert_eq!(told(&View { ended: Some(chat::RequestState::Stopped), ..view.clone() }, cx).as_deref(), Some("You stopped it."));
    assert_eq!(told(&View { ended: Some(chat::RequestState::Replied), ..view }, cx), None);
}
