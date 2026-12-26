//! The chat's box and its buttons over a scripted listener and speaker, in a window of GPUI's own for
//! tests, with its clock. No microphone is opened and nothing is said.

use std::cell::{Cell, RefCell};

use dry_core::voice::{Heard, Listen, Said, Say, Voice as OneVoice, Why};
use engine::Memory;
use gpui::{TestAppContext, WindowHandle};

use super::super::tests::{open, page as chat_page, store_over, typed};
use super::*;

/// What a test has the two say, and what they were asked.
#[derive(Default)]
struct Script {
    can: Option<Why>,
    sends_away: bool,
    is_open: bool,
    heard: Vec<Heard>,
    said: Vec<Said>,
    asked: Vec<Say>,
    /// How often it was asked which voices there are.
    voices_asked: Cell<usize>,
}

#[derive(Clone, Default)]
struct Scripted(Rc<RefCell<Script>>);

impl Listener for Scripted {
    fn can(&self, _: &str) -> Can {
        self.0.borrow().can.clone().map_or(Can::Ready, Can::NotHere)
    }
    fn goes_to(&self, _: &str) -> Option<Away> {
        self.0.borrow().sends_away.then_some(Away::Maker)
    }
    fn start(&mut self, _: &Listen) -> Result<(), Why> {
        self.0.borrow_mut().is_open = true;
        Ok(())
    }
    fn heard(&mut self) -> Vec<Heard> {
        std::mem::take(&mut self.0.borrow_mut().heard)
    }
    fn stop(&mut self) {
        let mut script = self.0.borrow_mut();
        script.is_open = false;
        script.heard.push(Heard::Ended(None));
    }
}

impl Speaker for Scripted {
    fn can(&self) -> Can {
        Can::Ready
    }
    fn voices(&self) -> Vec<OneVoice> {
        let script = self.0.borrow();
        script.voices_asked.set(script.voices_asked.get() + 1);
        Vec::new()
    }
    fn say(&mut self, what: &Say) -> Result<(), Why> {
        self.0.borrow_mut().asked.push(what.clone());
        Ok(())
    }
    fn said(&mut self) -> Vec<Said> {
        std::mem::take(&mut self.0.borrow_mut().said)
    }
    fn stop(&mut self) {}
}

impl Scripted {
    fn hears(&self, words: &str, is_final: bool) {
        self.0.borrow_mut().heard.push(Heard::Words { words: words.into(), is_final });
    }
}

fn page(cx: &mut TestAppContext) -> (WindowHandle<Page>, Scripted) {
    let page = chat_page(&store_over(Arc::new(Memory::default())), cx);
    let script = Scripted::default();
    page.update(cx, |page, _, cx| page.voice = Voice::new(Box::new(script.clone()), Box::new(script.clone()), Chosen::default(), cx)).unwrap();
    (page, script)
}

fn act<R>(page: &WindowHandle<Page>, cx: &mut TestAppContext, what: impl FnOnce(&mut Page, &mut Window, &mut Context<Page>) -> R) -> R {
    let result = page.update(cx, what).unwrap();
    cx.run_until_parked();
    result
}

/// Time goes by, and the page looks at what came.
fn wait(milliseconds: u64, cx: &mut TestAppContext) {
    for _ in 0..milliseconds.div_ceil(100) {
        cx.executor().advance_clock(TICK);
        cx.run_until_parked();
    }
}

fn holds(page: &WindowHandle<Page>, cx: &mut TestAppContext) -> String {
    page.update(cx, |page, _, cx| page.said.read(cx).value().to_string()).unwrap()
}

/// As the keyboard types it: the box tells the page.
fn types(page: &WindowHandle<Page>, at: usize, words: &str, cx: &mut TestAppContext) {
    act(page, cx, |page, window, cx| {
        page.said.update(cx, |said, cx| {
            said.set_selected_range(at..at, cx);
            said.replace_text_in_range(None, words, window, cx);
        });
    });
}

#[gpui::test]
fn dictated_words_follow_what_was_typed_and_the_open_ones_are_quieter(cx: &mut TestAppContext) {
    let (page, script) = page(cx);
    types(&page, 0, "Note:", cx);
    act(&page, cx, |page, window, cx| page.dictate(window, cx));
    script.0.borrow_mut().heard.push(Heard::Level(0.5));
    script.hears("the plan is ready.", true);
    script.hears("she can", false);
    wait(100, cx);
    assert_eq!(holds(&page, cx), "Note: the plan is ready. she can");
    act(&page, cx, |page, _, cx| {
        assert_eq!(page.voice.senses.levels().len(), 1);
        let said = page.said.read(cx);
        assert_eq!(&said.value()[said.decorations()[0].range.clone()], " she can");
        assert_eq!(said.selected_range(), said.value().len()..said.value().len());
    });
    // They write in what was typed: their caret stays there while more comes.
    types(&page, 4, "s", cx);
    script.hears("she can come", true);
    wait(100, cx);
    assert_eq!(holds(&page, cx), "Notes: the plan is ready. she can come");
    act(&page, cx, |page, window, cx| {
        assert_eq!(page.said.read(cx).selected_range(), 5..5);
        assert!(page.said.read(cx).decorations().is_empty());
        assert!(page.quiet(window, cx), "Escape stops it");
    });
    assert!(!script.0.borrow().is_open);
    wait(200, cx);
    act(&page, cx, |page, window, cx| {
        assert!(!page.voice.is_watched && !page.quiet(window, cx), "nothing is looked at any more");
    });
}

#[gpui::test]
fn a_mending_goes_into_the_box_and_one_undo_takes_it_back(cx: &mut TestAppContext) {
    let (page, script) = page(cx);
    act(&page, cx, |page, window, cx| page.dictate(window, cx));
    // (The test gives the model's answer itself.)
    act(&page, cx, |page, _, _| page.voice.is_mending = true);
    script.hears("the plan is reddy.", true);
    wait(100, cx);
    let asked = act(&page, cx, |page, _, _| page.voice.senses.to_mend().unwrap());
    act(&page, cx, |page, _, cx| {
        page.mended(asked, Ok("The plan is ready.".into()), cx);
        cx.notify();
    });
    assert_eq!(holds(&page, cx), "The plan is ready.");
    act(&page, cx, |page, window, cx| page.said.update(cx, |said, cx| said.focus(window, cx)));
    page.update(cx, |_, window, cx| window.dispatch_action(Box::new(gpui_component::input::Undo), cx)).unwrap();
    cx.run_until_parked();
    assert_eq!(holds(&page, cx), "the plan is reddy.");
}

/// A dictation of two sentences is on its way, and the model has the first one to mend.
fn half_mended(cx: &mut TestAppContext) -> (WindowHandle<Page>, Scripted, ToMend) {
    let (page, script) = page(cx);
    act(&page, cx, |page, window, cx| {
        page.dictate(window, cx);
        page.voice.is_mending = true;
    });
    script.hears("the plan is reddy.", true);
    script.hears("she can", false);
    wait(100, cx);
    let asked = act(&page, cx, |page, _, _| page.voice.senses.to_mend().unwrap());
    (page, script, asked)
}

#[gpui::test]
fn a_mending_leaves_the_caret_before_the_word_it_was_before(cx: &mut TestAppContext) {
    let (page, _, asked) = half_mended(cx);
    let she = holds(&page, cx).find("she").unwrap();
    act(&page, cx, |page, _, cx| page.said.update(cx, |said, cx| said.set_selected_range(she..she, cx)));
    act(&page, cx, |page, _, cx| page.mended(asked, Ok("The plan is ready, Ada.".into()), cx));
    act(&page, cx, |page, window, cx| page.said.update(cx, |said, cx| said.replace_text_in_range(None, "now ", window, cx)));
    assert_eq!(holds(&page, cx), "The plan is ready, Ada. now she can");
}

#[gpui::test]
fn a_mending_waits_while_the_keyboard_composes_letters(cx: &mut TestAppContext) {
    let (page, script, asked) = half_mended(cx);
    script.hears("she can.", true);
    wait(100, cx);
    act(&page, cx, |page, window, cx| page.dictate(window, cx));
    wait(2_200, cx);
    act(&page, cx, |page, window, cx| {
        assert!(!page.voice.is_watched, "nothing looks at it any more");
        page.said.update(cx, |said, cx| said.replace_and_mark_text_in_range(None, "に", None, window, cx));
    });
    act(&page, cx, |page, _, cx| page.mended(asked, Ok("The plan is ready.".into()), cx));
    assert_eq!(holds(&page, cx), "the plan is reddy. she can.に");
    act(&page, cx, |page, window, cx| {
        page.said.update(cx, |said, cx| {
            assert!(said.marked_text_range(window, cx).is_some(), "it is composed still");
            said.replace_text_in_range(None, "日", window, cx);
        });
    });
    assert_eq!(holds(&page, cx), "The plan is ready. she can.日");
}

#[gpui::test]
fn an_example_picked_while_dictating_stays_and_more_words_follow_it(cx: &mut TestAppContext) {
    let (page, script) = page(cx);
    act(&page, cx, |page, window, cx| page.dictate(window, cx));
    script.hears("hello", false);
    wait(100, cx);
    act(&page, cx, |page, window, cx| page.begin_with("Write a page.", window, cx));
    wait(200, cx);
    assert_eq!(holds(&page, cx), "Write a page.");
    script.hears("hello there", true);
    wait(100, cx);
    assert_eq!(holds(&page, cx), "Write a page. there");
}

#[gpui::test]
fn no_page_says_that_it_listens_once_its_window_is_closed(cx: &mut TestAppContext) {
    let (page, _) = page(cx);
    act(&page, cx, |page, window, cx| page.always_listen(true, window, cx));
    assert!(cx.update(|cx| cx.global::<Listening>().0.is_some()));
    act(&page, cx, |_, window, _| window.remove_window());
    wait(300, cx);
    assert!(cx.update(|cx| cx.global::<Listening>().0.is_none()));
}

#[gpui::test]
fn the_voices_are_not_asked_for_while_it_reads(cx: &mut TestAppContext) {
    let (page, script) = page(cx);
    act(&page, cx, |page, _, cx| {
        page.voice.senses.aloud(true, Some("A long reply."), page.voice.now(cx));
        cx.notify();
    });
    act(&page, cx, |page, window, cx| page.hear(window, cx));
    wait(1_000, cx);
    act(&page, cx, |page, _, _| assert!(page.voice.senses.is_speaking()));
    assert_eq!(script.0.borrow().voices_asked.get(), 0, "it takes a moment, and this is drawn ten times a second");
}

#[gpui::test]
fn the_person_is_told_which_model_is_given_their_words_only_when_one_is(cx: &mut TestAppContext) {
    let (page, _) = page(cx);
    act(&page, cx, |page, _, cx| {
        let told = page.who_mends(language(cx), cx).unwrap();
        assert!(told.contains("http://127.0.0.1:9/v1"), "{told}");
        page.voice.senses.follow(Chosen { mends: false, ..Chosen::default() });
        assert_eq!(page.who_mends(language(cx), cx), None);
        page.voice.senses.follow(Chosen::default());
        page.settings.model.clear();
        assert_eq!(page.who_mends(language(cx), cx), None);
    });
}

#[gpui::test]
fn a_model_that_cannot_mend_leaves_the_words_as_they_were_said(cx: &mut TestAppContext) {
    let (page, script) = page(cx);
    act(&page, cx, |page, window, cx| page.dictate(window, cx));
    script.hears("one two three.", true);
    wait(100, cx);
    // Pressed again: it is over, and the model (nothing answers there) is asked.
    act(&page, cx, |page, window, cx| page.dictate(window, cx));
    wait(200, cx);
    for _ in 0..200 {
        if !act(&page, cx, |page, _, _| page.voice.is_mending) {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
        wait(1_000, cx);
    }
    act(&page, cx, |page, _, _| assert!(!page.voice.is_mending && page.voice.senses.to_mend().is_none()));
    assert_eq!(holds(&page, cx), "one two three.");
}

#[gpui::test]
fn a_command_after_the_wake_word_is_said_to_the_agent_and_the_box_is_left_alone(cx: &mut TestAppContext) {
    let (page, script) = page(cx);
    types(&page, 0, "Half a thought", cx);
    act(&page, cx, |page, window, cx| page.always_listen(true, window, cx));
    assert!(cx.update(|cx| cx.global::<Listening>().0.is_some()), "every page says that it listens");
    script.hears("Hey, Dry. Open the door", true);
    wait(1_800, cx);
    act(&page, cx, |page, _, _| assert_eq!(page.files.messages("ada").unwrap()[0].words, "Open the door"));
    assert_eq!(holds(&page, cx), "Half a thought");
    // Another while it works goes along with it; while another agent works it cannot, and is not lost.
    let works = |page: &mut Page, agent: &str| page.running = Some(Running { agent: agent.into(), stop: Stop::default(), number: 0, said: String::new(), kept_before: 0 });
    act(&page, cx, |page, _, _| works(page, "ada"));
    script.hears("hey dry close it again", true);
    wait(1_800, cx);
    act(&page, cx, |page, _, _| assert_eq!(page.files.messages("ada").unwrap().last().unwrap().words, "close it again"));
    act(&page, cx, |page, _, _| works(page, "bo"));
    script.hears("hey dry close it again", true);
    wait(1_800, cx);
    assert_eq!(holds(&page, cx), "Half a thought close it again");
    let stop = cx.update(|cx| cx.global::<Listening>().0.clone().unwrap());
    cx.update_window(page.into(), |_, window, cx| stop(window, cx)).unwrap();
    cx.run_until_parked();
    assert!(!script.0.borrow().is_open && cx.update(|cx| cx.global::<Listening>().0.is_none()));
}

#[gpui::test]
fn sending_the_box_ends_the_dictation(cx: &mut TestAppContext) {
    let (page, script) = page(cx);
    act(&page, cx, |page, window, cx| page.dictate(window, cx));
    script.hears("hello", false);
    wait(100, cx);
    typed(&page, "hello there", cx);
    script.hears("hello there you", true);
    wait(300, cx);
    assert_eq!(holds(&page, cx), "");
    assert!(!script.0.borrow().is_open);
}

#[gpui::test]
fn a_reply_is_read_aloud_until_the_person_dictates(cx: &mut TestAppContext) {
    let (page, script) = page(cx);
    act(&page, cx, |page, window, cx| page.read_aloud(true, window, cx));
    typed(&page, "Say hello.", cx);
    act(&page, cx, |page, _, cx| page.ended(Sent { reply: Ok("Hello.\n\n```\nlet code = 1;\n```\n\nGood day.".into()), steps: Vec::new() }, cx));
    script.0.borrow_mut().said.push(Said::Ended);
    wait(300, cx);
    let said: Vec<String> = script.0.borrow().asked.iter().map(|say| say.words.clone()).collect();
    assert_eq!(said, ["Hello.", "Good day."]);
    act(&page, cx, |page, _, cx| page.change_speed(1., cx));
    wait(100, cx);
    assert_eq!(script.0.borrow().asked.last().map(|say| (say.words.clone(), say.speed)), Some(("Good day.".into(), 1.25)));
    act(&page, cx, |page, window, cx| {
        assert!(page.voice.senses.is_speaking());
        page.dictate(window, cx);
        assert!(!page.voice.senses.is_speaking());
    });
}

/// A server speaks: what its file lets nobody set has no control, and what it does has the file's bounds.
#[gpui::test]
fn a_speaker_has_the_speed_its_file_gives_and_none_when_it_gives_none(cx: &mut TestAppContext) {
    let (page, _) = page(cx);
    let speaks = |parameters: &str, cx: &mut TestAppContext| {
        let text = format!("A server.\n\n## model\n- name: Mouth\n- role: speak\n- runs: server\n- api: speech\n- address: http://127.0.0.1:9/v1\n- model: m\n{parameters}");
        let model = dry_core::models::Model::read("mouth", &text).unwrap();
        cx.update(|cx| {
            let mut current = crate::models::Current { models: vec![model], ..Default::default() };
            current.picks.point(Does::Speak, "mouth");
            cx.set_global(crate::models::CurrentModels(Rc::new(RefCell::new(current))));
        });
    };
    let speed = |cx: &mut TestAppContext| act(&page, cx, |page, _, _| page.voice.senses.settings().speed);
    speaks("", cx);
    act(&page, cx, |page, _, cx| {
        assert_eq!((page.speed_after(1., cx), page.speed_after(-1., cx)), (None, None));
        page.change_speed(1., cx);
    });
    assert_eq!(speed(cx), 1., "nothing says that it is faster now");
    speaks("\n## parameter\n- key: speed\n- name: Speed\n- about: How fast\n- kind: number\n- least: 1\n- most: 3\n- step: 1.5\n", cx);
    act(&page, cx, |page, _, cx| assert_eq!((page.speed_after(1., cx), page.speed_after(-1., cx)), (Some(2.5), None)));
    act(&page, cx, |page, _, cx| page.change_speed(1., cx));
    assert_eq!(speed(cx), 2.5);
}

#[gpui::test]
fn what_is_missing_is_said_in_place_and_sound_leaves_only_after_a_yes(cx: &mut TestAppContext) {
    let (page, script) = page(cx);
    script.0.borrow_mut().can = Some(Why::NoMicrophone);
    act(&page, cx, |page, window, cx| page.dictate(window, cx));
    act(&page, cx, |page, _, _| assert_eq!(page.voice.senses.why(), Some(&Why::NoMicrophone)));
    (script.0.borrow_mut().can, script.0.borrow_mut().sends_away) = (None, true);
    act(&page, cx, |page, window, cx| page.dictate(window, cx));
    assert!(!script.0.borrow().is_open);
    act(&page, cx, |page, _, _| assert!(page.voice.senses.asks_to_send_sound().is_some()));
    act(&page, cx, |page, window, cx| page.send_sound(true, window, cx));
    assert!(script.0.borrow().is_open);
    open(&page, "bo", cx);
    assert!(script.0.borrow().is_open, "another agent is opened over the same box");
}
