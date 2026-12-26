//! A chat's reply drawn with the app's own elements: a slider, a picture, a
//! table, buttons that answer. The reply is read in
//! `dry_core::ui::reply`; this adds what only the app knows (which tools a
//! button may call) and draws it with the code that draws every page
//! (`elements.rs`).
//!
//! ```text
//!   brief() ──► the model's prompt; guide(), all elements, is the skill elements
//!   the reply's text ──► read ──► Reply ──► draw ──► inside the message's card
//!                          └─► mistakes, a sentence each, to give back to the model
//!   a press on a button with `say` ──► on_say("Set the volume to 7"), as if the person had typed it
//! ```

pub mod live;

use std::rc::Rc;

pub use dry_core::ui::reply::Reply;
use dry_core::ui::reply::{self, Filled, Shown, brief, said};
use dry_core::ui::{Data, Ui};
use engine::EngineSpec;
use engine::tool::{Tool, at_once};
use gpui::{AnyElement, App, AppContext as _, Global, IntoElement as _, ParentElement as _, SharedString, Styled as _, Window, div};
use gpui_component::v_flex;

use crate::components::Typed;
use crate::elements;
use crate::tools::may::{self, Marks};
use crate::tools::model::on_a_reply;

/// Hears what a button said, with what the person set in its place.
pub type OnSay = Rc<dyn Fn(String, &mut Window, &mut App)>;

/// Read what a model wrote, to draw it: plain words are always right. `Err`: it shows
/// elements and has mistakes, each a sentence the model can act on. A button for a tool the
/// person closed since is drawn as it was, and says so when it is pressed (`may_press`).
pub fn read(text: &str) -> Result<Reply, Vec<String>> {
    read_by(text, &Marks::default())
}

/// The same, of what a model writes now: judged by the marks as the person has them.
pub fn read_new(text: &str) -> Result<Reply, Vec<String>> {
    read_by(text, &may::in_force())
}

/// Whether a press on a reply's button may still make this call.
pub fn may_press(call: &dry_core::ui::Call) -> Result<(), String> {
    on_a_reply(&may::in_force(), call)
}

fn read_by(text: &str, marks: &Marks) -> Result<Reply, Vec<String>> {
    let reply = Reply::read(text)?;
    let problems: Vec<String> = reply.calls().iter().filter_map(|call| on_a_reply(marks, call).err()).map(|why| format!("the reply: {why}")).collect();
    if problems.is_empty() { Ok(reply) } else { Err(problems) }
}

/// The chat's `reply` tool: it tells the model what a reply may hold, and gives the mistakes in
/// one back to it, so the person only sees a reply that can be drawn.
pub fn tool(spec: &EngineSpec) -> Tool {
    // (One whose tools come by skill reads of the elements in the skill of that name, when it needs them.)
    let about = match spec.is_by_skill() {
        true => "your answer to the person. It ends the task.".to_string(),
        false => format!("Answers the person, and ends the task. {} The skill elements has all the other elements: choices, inputs, tabs, pictures.", brief()),
    };
    let call = at_once(|words| read_new(words).map(|_| words.to_string()).map_err(|problems| problems.join(" ")));
    Tool::new("reply", &about, &["words"], call)
}

/// Draw a reply: its words and its elements, in the order written, with no
/// box of their own, since the message is a card already. `id` is the
/// message's own, the same at every drawing: what the person sets is kept
/// in `kept` under it.
pub fn draw(id: &str, reply: &Reply, kept: &mut Typed, on_say: OnSay, window: &mut Window, cx: &mut App) -> AnyElement {
    // Made once, not at each drawing: the elements of a message change only with what the person keeps.
    let theirs = cx.try_global::<Kept>().filter(|_| reply.is_of_kept()).cloned().unwrap_or_default();
    let made_of = format!("{} {}", theirs.times, reply.text());
    let filled = kept.get_or_make_from(&format!("{id}, its elements"), &made_of, || cx.new(|_| Rc::new(reply.fill_with(id, &theirs.data))));
    let filled = filled.read(cx).clone();
    let mut heard = kept.heard_by(hears(filled.clone(), kept.clone(), on_say));
    let mut drawn = Vec::new();
    for shown in &filled.shown {
        drawn.push(match shown {
            Shown::Words(words) => div().w_full().min_w_0().child(SharedString::from(words.to_string())).into_any_element(),
            Shown::Element(node) => elements::draw(node, &mut heard, window, cx),
        });
    }
    v_flex().w_full().min_w_0().gap(elements::gap(cx)).children(drawn).into_any_element()
}

/// What the person keeps, as the state was read last, and how often it was another: a reply that shows it is
/// made again only then.
#[derive(Clone, Default)]
struct Kept {
    data: Rc<Data>,
    times: usize,
}

impl Global for Kept {}

/// What a reply may show of what the person keeps, and what a model is told of it: two lines at most.
pub fn tell(ui: &Ui, data: &Data, page: &str) {
    reply::keep(ui);
    let theirs = reply::told_of(ui, data);
    let theirs = if theirs.is_empty() { theirs } else { format!("\nKept by the person: {theirs}") };
    chat::desk::now(format!("Page open: {page}{theirs}"));
}

/// Every time the app reads its state.
pub fn follow(ui: &Ui, data: &Data, page: &str, cx: &mut App) {
    tell(ui, data, page);
    let (now, before) = (data.theirs(ui), cx.try_global::<Kept>().cloned().unwrap_or_default());
    if *before.data != now {
        cx.set_global(Kept { data: Rc::new(now), times: before.times + 1 });
    }
}

/// What hears the buttons of one reply: each name in what one says is
/// replaced by what the person set there, at the moment of the press.
fn hears(filled: Rc<Filled>, kept: Typed, on_say: OnSay) -> crate::components::Hears {
    Rc::new(move |words, window, cx| {
        let value = |name: &str| {
            let (_, control) = filled.controls.iter().find(|(known, _)| **known == *name)?;
            elements::value_of(control, &kept, cx)
        };
        let words = said(words, &value);
        on_say(words, window, cx);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_family = "wasm")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    /// The skill's file, written again from the elements when they are others.
    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn the_skill_has_every_element_a_reply_may_hold() {
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../chat/shipped/skills/elements.md");
        let head = "---\ndescription: buttons, choices, tables and charts in a reply\n---\n";
        let wanted = format!("{head}{}", dry_core::ui::reply::guide());
        if std::fs::read_to_string(file).unwrap() != wanted {
            std::fs::write(file, wanted).unwrap();
            panic!("{file} was not what the elements are now. It is written again: run this again.");
        }
    }

    fn button(tool: &str, with: &str) -> Result<Reply, Vec<String>> {
        read(&format!("Here.\n- button: Do it\n  - call: {tool}\n{with}"))
    }

    #[test]
    fn a_button_calls_only_a_tool_the_model_may_call_itself() {
        let reply = button("set-preferences", "    - theme: cat\n").unwrap();
        assert_eq!(reply.calls()[0].written(), "set_preferences (theme: cat)");
        assert!(button("allow-typing", "").unwrap_err()[0].contains("the person's own"));
        assert!(button("no-such-tool", "").unwrap_err()[0].contains("no tool by that name"));
    }

    /// Every one of the person's tools, by the table the app keeps.
    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn no_button_calls_a_tool_of_the_persons() {
        use crate::tools::may::May;
        for tool in crate::tools::list().iter().map(|tool| tool.name).filter(|name| may::shipped(name) == May::Person) {
            let problems = button(tool, "").unwrap_err();
            assert!(problems[0].contains("the person's own"), "{tool}: {problems:?}");
        }
    }

    #[test]
    fn a_button_for_what_the_person_closed_is_refused_to_the_model_and_still_drawn() {
        use crate::store::Store as _;
        let store = crate::store::Database::in_memory();
        store.write(crate::state::PREFERENCES, None, &serde_json::json!({ "marks": { "set_preferences": "never", "save_data": "freely" } }), &serde_json::Value::Null).unwrap();
        let marks = Marks::read(&store);
        let text = "Here.\n- button: Dark\n  - call: set-preferences\n    - variation: dark\n";
        assert!(read_by(text, &marks).unwrap_err()[0].contains("the person's own"));
        assert!(read(text).is_ok());
    }

    #[test]
    fn a_button_does_not_change_a_file_or_go_round_the_marks() {
        assert!(button("save-ui", "").unwrap_err()[0].contains("a whole file"));
        assert!(button("start-instance", "    - model: other\n").unwrap_err()[0].contains("the person's to choose"));
    }

    /// The boxes the page has as it is drawn now.
    #[cfg(not(target_family = "wasm"))]
    fn boxes(cx: &mut gpui::VisualTestContext) -> Vec<(String, gpui::Bounds<gpui::Pixels>)> {
        cx.update(|window, cx| {
            let size = window.viewport_size();
            cx.set_global(crate::view::Probe::of(size.width.into(), size.height.into()));
            window.refresh();
        });
        cx.run_until_parked();
        cx.update(|_, cx| cx.remove_global::<crate::view::Probe>().boxes)
    }

    /// A window with nothing in it but one reply.
    #[cfg(not(target_family = "wasm"))]
    struct Alone(Reply, Typed);

    #[cfg(not(target_family = "wasm"))]
    impl gpui::Render for Alone {
        fn render(&mut self, window: &mut Window, cx: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
            draw("chat/1", &self.0, &mut self.1, Rc::new(|said, _, _| panic!("said to the model: {said}")), window, cx)
        }
    }

    /// A reply shows the films that are kept; a switch on one and the form act as on a page, and the same reply
    /// then shows what is kept since.
    #[cfg(not(target_family = "wasm"))]
    #[gpui::test]
    fn what_the_person_keeps_is_shown_and_added_to_in_a_reply(cx: &mut gpui::TestAppContext) {
        use crate::tools::call;
        use serde_json::json;
        let folder = std::env::temp_dir().join(format!("dry-reply-{}", std::process::id()));
        let store = crate::store::Files::new(&folder);
        call(&store, "save", json!({ "kind": "list", "name": "films", "text": "Films.\n\n## data\n- title: text\n- seen: yes or no\n" })).unwrap();
        call(&store, "save_data", json!({ "place": "films", "id": "heat", "values": { "title": "Heat" } })).unwrap();
        // Closed to every model: these presses are the person's own all the same.
        call(&store, "set_mark", json!({ "tool": "change record", "mark": "never" })).unwrap();
        cx.update(|cx| {
            gpui_component::init(cx);
            cx.set_global(crate::StateSource::Folder(folder.clone()));
            cx.set_global(crate::view::Asked(None));
            crate::reload(cx).unwrap();
        });
        // (By this state: another test may have read its own by now, and what `read` goes by is one for the whole program.)
        let reply = cx.update(|cx| Reply::read_of("Yours:\n- films-card: films\n- form: films\n  - button: Add", &cx.global::<crate::view::CurrentUi>().ui)).unwrap();
        let window = cx.add_window(|window, cx| {
            let alone = cx.new(|_| Alone(reply, Typed::default()));
            gpui_component::Root::new(alone, window, cx)
        });
        let cx = gpui::VisualTestContext::from_window(window.into(), cx).into_mut();
        cx.simulate_resize(gpui::size(gpui::px(600.), gpui::px(900.)));
        cx.run_until_parked();
        let press = |cx: &mut gpui::VisualTestContext, id: &str, at: &dyn Fn(gpui::Bounds<gpui::Pixels>) -> gpui::Point<gpui::Pixels>| {
            let boxes = boxes(cx);
            let (_, found) = boxes.iter().find(|(known, _)| known.contains(id)).unwrap_or_else(|| panic!("{id}: {boxes:#?}"));
            cx.simulate_click(at(*found), gpui::Modifiers::default());
            cx.run_until_parked();
        };
        let record = |id: &str| crate::kinds::read(&store, "films", id, None).unwrap_or_default();
        press(cx, "kept:heat/1/1/1/1/1 (change)", &|found| found.center());
        assert!(record("Heat").contains("seen: yes"), "{}", record("Heat"));
        press(cx, "chat/1/2/title (input)", &|found| found.center());
        cx.simulate_input("Alien");
        // The button is the last thing in the form.
        press(cx, "chat/1/2 (form)", &|found| found.bottom_left() + gpui::point(gpui::px(12.), gpui::px(-12.)));
        assert!(record("films-1").contains("title: Alien"), "{}", record("films-1"));
        let shown = boxes(cx);
        assert!(shown.iter().any(|(id, _)| id == "chat/1/1/kept:films-1/1 (card)"), "{shown:#?}");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
