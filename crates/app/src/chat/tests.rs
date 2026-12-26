//! What the chat page does with a request that cannot be answered, in a window of GPUI's own for
//! tests. No model is asked: at the address they name, on this computer, nothing answers.

use std::sync::atomic::{AtomicBool, Ordering};

use chat::over_shipped;
use dry_core::Look;
use engine::{Files, Markdown, Memory};
use gpui::{Render as _, TestAppContext, WindowHandle};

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

/// A box is made once: its hint follows the language all the same.
#[gpui::test]
fn the_hint_of_a_box_follows_the_language(cx: &mut TestAppContext) {
    let language = |code: &str| dry_core::ui::Language::named(code).unwrap();
    let page = page(&store_over(Arc::new(Memory::default())), cx);
    let hint = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        page.update(cx, |page, window, cx| {
            let _ = page.render(window, cx);
            page.said.read(cx).presentation().placeholder().to_string()
        }).unwrap()
    };
    assert_eq!(hint(cx), language("en").say(word::CHAT_SAY));
    cx.update(|cx| cx.global_mut::<CurrentLook>().0.language = language("es"));
    assert_eq!(hint(cx), language("es").say(word::CHAT_SAY));
}

/// How long the prompt is stands in the language too.
#[test]
fn the_length_of_the_prompt_is_said_in_the_language() {
    let said = |language: &str, length: Option<engine::compact::Length>| draw::length_of(length.as_ref(), dry_core::ui::Language::named(language).unwrap());
    let length = |window| Some(engine::compact::Length { tokens: 2914, window, is_counted: false });
    assert_eq!((said("en", length(None)), said("es", length(Some(65536)))), ("about 2914 tokens".into(), "unos 2914 tokens de 65536".into()));
    assert_eq!(said("en", length(Some(9))), length(Some(9)).unwrap().to_string());
    assert_eq!(said("es", None), "no se sabe");
}

/// The page, open on ada with bo beside, and a model connected that will not answer. Neither works in
/// the instance: getting its folder ready would wait for this page, and here all is one thread.
pub(super) fn page(store: &Arc<dyn Store>, cx: &mut TestAppContext) -> WindowHandle<Page> {
    ready(cx);
    cx.update(|cx| crate::models::stands_in("http://127.0.0.1:9/v1", cx));
    for name in ["ada", "bo"] {
        chat::agents::make(store, name, "", "").unwrap();
        chat::agents::set(store, name, "tools", "theme").unwrap();
    }
    let page = cx.add_window(|window, cx| Page::new(store.clone(), window, cx));
    open(&page, "ada", cx);
    page
}

/// Another agent is pressed in the strip; what was asked goes on.
pub(super) fn show(page: &WindowHandle<Page>, name: &str, cx: &mut TestAppContext) {
    page.update(cx, |page, window, cx| page.open_chat(name.into(), window, cx)).unwrap();
}

/// The same, and what it reads is there.
pub(super) fn open(page: &WindowHandle<Page>, name: &str, cx: &mut TestAppContext) {
    show(page, name, cx);
    cx.run_until_parked();
}

pub(super) fn typed(page: &WindowHandle<Page>, words: &str, cx: &mut TestAppContext) {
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
pub(super) fn wait_for_the_end(page: &WindowHandle<Page>, cx: &mut TestAppContext) {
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

/// What is said while it works is kept for it, and goes to nobody else.
#[gpui::test]
fn what_is_said_while_it_works_goes_along_with_it(cx: &mut TestAppContext) {
    let store = store_over(Arc::new(Memory::default()));
    let page = page(&store, cx);
    let said = |name: &str| store.messages(name).unwrap().into_iter().filter(|message| message.role == Role::Person).map(|message| message.words).collect::<Vec<_>>();
    let stop = Stop::default();
    page.update(cx, |page, _, _| page.running = Some(Running { agent: "ada".into(), stop: stop.clone(), number: 0, said: String::new(), kept_before: 0 })).unwrap();
    typed(&page, "Blue, not red.", cx);
    assert_eq!((said("ada"), shows(&page, cx)), (vec!["Blue, not red.".to_string()], (None, String::new())));
    // Another agent is open, or it is being stopped: the words stay in the box.
    open(&page, "bo", cx);
    typed(&page, "Hello bo.", cx);
    open(&page, "ada", cx);
    stop.now();
    typed(&page, "Go on.", cx);
    assert_eq!((said("ada").len(), said("bo").len(), shows(&page, cx).1.as_str()), (1, 0, "Go on."));
    // What came as it ended was read by nobody.
    assert_eq!(missed(&store, "ada"), None);
    store.append("ada", &[engine::Message::now(Role::Ended, "replied"), engine::Message::now(Role::Person, "One more.")]).unwrap();
    assert_eq!(missed(&store, "ada").as_deref(), Some("One more."));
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

/// What came is no answer of an agent's: the person is told what to do, and the rest is behind a press.
#[gpui::test]
fn a_model_that_does_not_answer_as_an_agent_must_is_said_to_be_that_in_plain_words(cx: &mut TestAppContext) {
    let store = store_over(Arc::new(Memory::default()));
    let page = page(&store, cx);
    typed(&page, "Say hello.", cx);
    let why = "no answer could be read, 3 times running; the last: missing key: act";
    page.update(cx, |page, _, cx| page.ended(Sent { reply: Err(engine::Error::Unread(why.into())), steps: Vec::new() }, cx)).unwrap();
    let plain = cx.update(|cx| language(cx).say(word::CHAT_NOT_AN_AGENT));
    assert_eq!(shows(&page, cx).0.as_deref(), Some(plain));
    assert_eq!(page.update(cx, |page, _, _| page.stopped["ada"].why.clone()).unwrap().as_deref(), Some(why));
    let view = page.update(cx, |page, _, _| page.view.clone()).unwrap().unwrap();
    let told = cx.update(|cx| draw::ended(&View { ended: Some(chat::RequestState::Unread(why.into())), ..view }, &ink::Ink::of(cx)));
    assert_eq!(told.as_deref(), Some(plain), "also after the app was closed");
}

/// The agents are a choice only once there is one: until then the Agents page has them.
#[gpui::test]
fn the_strip_is_there_once_there_is_an_agent_of_ones_own_or_another_was_talked_with(cx: &mut TestAppContext) {
    ready(cx);
    let has_strip = |store: &Arc<dyn Store>, cx: &mut TestAppContext| {
        let page = cx.add_window(|window, cx| Page::new(store.clone(), window, cx));
        cx.run_until_parked();
        page.update(cx, |page, _, _| page.has_strip).unwrap()
    };
    let store = store_over(Arc::new(Memory::default()));
    assert!(!has_strip(&store, cx));
    store.append("builder", &[engine::Message::now(Role::Person, "Build it.")]).unwrap();
    assert!(has_strip(&store, cx), "builder was talked with");
    let store = store_over(Arc::new(Memory::default()));
    chat::agents::make(&store, "ada", "", "").unwrap();
    assert!(has_strip(&store, cx), "ada is the person's");
    let store = store_over(Arc::new(Memory::default()));
    let page = cx.add_window(|window, cx| Page::new(store.clone(), window, cx));
    open(&page, "developer", cx);
    open(&page, FIRST, cx);
    assert!(page.update(cx, |page, _, _| page.has_strip).unwrap(), "it does not go from under the person's hand");
}

/// What the model is sent is shown by the line that says how long it is, and put away there.
#[gpui::test]
fn the_prompt_stands_with_the_chat_once_it_is_asked_for(cx: &mut TestAppContext) {
    let store = store_over(Arc::new(Memory::default()));
    let page = page(&store, cx);
    let shown = |cx: &mut TestAppContext| page.update(cx, |page, _, _| page.shown_tab(&page.view.clone().unwrap()) == Tab::Prompt).unwrap();
    // With nothing beside the messages in any room, that is no tab to look for.
    for room in [draw::Room::One, draw::Room::Two, draw::Room::Project] {
        page.update(cx, |page, _, _| page.room = room).unwrap();
        assert!(!shown(cx));
    }
    page.update(cx, |page, _, cx| page.show_prompt(true, cx)).unwrap();
    assert!(shown(cx), "seen at once");
    page.update(cx, |page, _, cx| page.show_prompt(false, cx)).unwrap();
    assert!(!shown(cx));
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

/// The same call is asked about anew, and a press meant for the question before it comes late: nobody said yes
/// to what is shown now.
#[gpui::test]
fn a_late_press_answers_no_question_but_its_own(cx: &mut TestAppContext) {
    let page = page(&store_over(Arc::new(Memory::default())), cx);
    let mut asks = || {
        let (answer, waited) = oneshot::channel();
        let question = Question { tool: "remove".into(), ..Question::default() };
        (page.update(cx, |page, _, cx| page.ask_the_person(question, answer, cx)).unwrap(), waited)
    };
    let (first, _) = asks();
    let (second, mut waited) = asks();
    page.update(cx, |page, _, cx| page.answer(first, true, cx)).unwrap();
    assert_eq!(waited.try_recv(), Ok(None), "it still waits");
    page.update(cx, |page, _, cx| page.answer(second, true, cx)).unwrap();
    assert_eq!(waited.try_recv(), Ok(Some(true)));
}

/// Two panes have a request each, first of two agents and then of the same: one ends, or its pane is closed,
/// and the other's agent is at work still.
#[gpui::test]
fn each_pane_has_a_request_of_its_own_and_ends_no_other(cx: &mut TestAppContext) {
    let store = store_over(Arc::new(Memory::default()));
    let first = page(&store, cx);
    let second = cx.add_window(|window, cx| Page::new(store.clone(), window, cx));
    open(&second, "bo", cx);
    typed(&first, "Say hello.", cx);
    typed(&second, "Go on.", cx);
    assert_eq!(ink::at_work(&store), ["ada", "bo"]);
    let ends = |page: &WindowHandle<Page>, cx: &mut TestAppContext| page.update(cx, |page, _, cx| page.ended(Sent { reply: Ok("Hello.".into()), steps: Vec::new() }, cx)).unwrap();
    ends(&second, cx);
    assert_eq!(ink::at_work(&store), ["ada"]);
    show(&second, "ada", cx);
    typed(&second, "And you?", cx);
    assert_eq!(ink::at_work(&store), ["ada", "ada"]);
    second.update(cx, |_, window, _| window.remove_window()).unwrap();
    cx.update(|_| {});
    assert_eq!(ink::at_work(&store), ["ada"]);
    ends(&first, cx);
    assert!(ink::at_work(&store).is_empty());
}
