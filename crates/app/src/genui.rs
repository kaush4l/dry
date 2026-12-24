//! A chat's reply drawn with the app's own elements: a slider, a picture, a
//! table, buttons that answer. The reply is read in
//! `dry_core::ui::reply`; this adds what only the app knows (which tools a
//! button may call) and draws it with the code that draws every page
//! (`elements.rs`).
//!
//! ```text
//!   brief() ──► the model's prompt; guide(), all elements, is the skill reply-elements
//!   the reply's text ──► read ──► Reply ──► draw ──► inside the message's card
//!                          └─► mistakes, a sentence each, to give back to the model
//!   a press on a button with `say` ──► on_say("Set the volume to 7"), as if the person had typed it
//! ```

pub mod live;

use std::rc::Rc;

pub use dry_core::ui::reply::Reply;
use dry_core::ui::reply::{Filled, Shown, brief, said};
use engine::tool::{Tool, at_once};
use gpui::{AnyElement, App, AppContext as _, IntoElement as _, ParentElement as _, SharedString, Styled as _, Window, div};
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
pub fn tool() -> Tool {
    let call = at_once(|words| read_new(words).map(|_| words.to_string()).map_err(|problems| problems.join(" ")));
    Tool { name: "reply".into(), description: format!("Answers the person, and ends the task. {} The skill reply-elements has all the other elements: choices, inputs, tabs, pictures.", brief()), args: vec!["words".into()], call }
}

/// Draw a reply: its words and its elements, in the order written, with no
/// box of their own, since the message is a card already. `id` is the
/// message's own, the same at every drawing: what the person sets is kept
/// in `kept` under it.
pub fn draw(id: &str, reply: &Reply, kept: &mut Typed, on_say: OnSay, window: &mut Window, cx: &mut App) -> AnyElement {
    // Made once, not at each drawing: the elements of a message do not change.
    let filled = kept.get_or_make_from(&format!("{id}, its elements"), reply.text(), || cx.new(|_| Rc::new(reply.fill(id))));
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
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../chat/shipped/skills/reply-elements.md");
        let head = "---\ndescription: Every element a reply or a live piece may hold, with its keys. Open it before you show anything but buttons, a slider or a table.\n---\n";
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
}
