//! steps.rs: how an agent's work is told among the messages: a line for what it thinks, and one for
//! each call with how it went. A press on a line shows all of it.
//!
//! ```text
//! I write the store first.
//! files.write  store.py … → wrote 812 letters
//! terminal.run  python3 -m unittest -v → [exit 0]
//! ```

use engine::Role;
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div};
use gpui_component::{h_flex, v_flex};

use super::Page;
use super::ink::{Ink, first_line};
use crate::text::InStyle as _;

/// A tool's message, short: the call's name, what it was given and what came of it, a line each.
#[derive(Debug, PartialEq)]
pub struct Step {
    pub name: String,
    pub given: String,
    pub came: String,
}

/// `name(given) → result` in short; none for a message not written so.
pub fn step(words: &str) -> Option<Step> {
    let (name, rest) = words.split_once('(')?;
    let (given, came) = rest.split_once(") → ")?;
    Some(Step { name: name.trim().to_string(), given: first_line(given), came: first_line(came) })
}

/// One step among the messages; `at` is its message's place. `whole`: all of it is shown under it.
pub fn drawn(at: usize, message: &chat::Shown, whole: bool, ink: &Ink, cx: &mut Context<Page>) -> AnyElement {
    let line = h_flex()
        .id(("step", at))
        .flex_shrink_0()
        .w_full()
        .min_w_0()
        .gap(ink.gap[0])
        .rounded(ink.round)
        .in_style(&ink.note)
        .text_color(ink.soft)
        .cursor_pointer()
        .hover(|line| line.bg(ink.hover))
        .on_click(cx.listener(move |page, _, _, cx| page.unfold(at, cx)));
    let rest = |words: String| div().flex_1().min_w_0().truncate().child(words);
    let line = match (message.role, step(&message.words)) {
        (Role::Model, _) => line.italic().child(rest(first_line(message.think.as_deref().unwrap_or(&message.words)))),
        (Role::Engine, _) => line.text_color(ink.attention).child(rest(first_line(&message.words))),
        (_, Some(step)) => {
            let colour = if step.came.starts_with("error") { ink.warn } else { ink.accent };
            line.child(div().flex_none().in_style(&ink.note_code).text_color(colour).child(step.name)).child(rest(format!("{} → {}", step.given, step.came)))
        }
        (_, None) => line.child(rest(first_line(&message.words))),
    };
    if !whole {
        return line.into_any_element();
    }
    let all = v_flex().w_full().p(ink.inset[0]).rounded(ink.round).bg(ink.quiet).children(ink.prompt_lines(&message.words));
    v_flex().flex_shrink_0().w_full().gap(ink.gap[0]).child(line).child(all).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_step_is_told_in_one_line_of_what_was_called_and_how_it_went() {
        let wrote = step("files.write(store.py, import sqlite3\n\nprint(1)) → wrote store.py\nIt has 3 lines.").unwrap();
        assert_eq!(wrote, Step { name: "files.write".into(), given: "store.py, import sqlite3 …".into(), came: "wrote store.py …".into() });
        assert_eq!(step("terminal.run(ls) → \n[exit 0]").unwrap().came, "[exit 0]");
        assert_eq!(step("no call at all"), None);
    }
}
