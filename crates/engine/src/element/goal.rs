//! element/goal.rs: # Goal. What the model wants to reach, in its own words, written from # Asked before
//! anything else is done, and again as the work goes on. It stands in every prompt, so it is what is taken
//! along of all that has left # Done so far (`element/history.rs`).
//!
//! ```text
//! what the person says ─► goal.write(text) ─► the work ─► goal.write(text) ─► …
//!                                              what was found out joins it
//!                                                                   │
//!      the next request starts clean ◄─ every skill and file is closed ◄─ a reply that asks nothing
//! ```
//!
//! What the person says while the work goes on is a direction: it stands under # Asked until the goal was written
//! anew with it, or `goal.write(no change, because …)` says why it stays as it is (`History::directions`).
//!
//! One that is written takes the place of the one before. It is kept nowhere: it is read back from the
//! history's `goal.…` lines, as the plan is.

use std::sync::Arc;

use crate::element::Element;
use crate::element::history::cut;
use crate::format::block;
use crate::message::{Message, Role};
use crate::room::Free;
use crate::tool::{Artifact, Called, Does, Live, Part, Tool, at_once};

/// The artifact's name, which its lines in the history begin with.
pub const GOAL: &str = "goal";

/// What a result says, which is read back from the history. (`; opened a, b`: from before 2026-12-25.)
const WRITTEN: &str = "written";
const OPENED: &str = "; opened ";
const KEPT: &str = "kept as it is";
const REACHED: &str = "reached, so the engine cleared it";

#[derive(Default)]
pub struct Goal {
    pub text: Option<String>,
    /// It was written before the person said what # Asked holds now.
    pub is_before: bool,
    /// The most characters it may have in this prompt, when there is no room for all.
    pub most: Option<usize>,
}

impl Element for Goal {
    fn title(&self) -> &'static str {
        "Goal"
    }
    fn hint(&self) -> &'static str {
        "what the model wrote that it wants to reach, until it is reached"
    }
    fn write(&self) -> String {
        self.text.as_ref().map_or(String::new(), |text| cut(text, self.most.unwrap_or(usize::MAX), None))
    }
}

/// What a message did to the goal.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    /// Written; in a history from before 2026-12-25 perhaps with skills that were opened by it.
    Written { text: String, opened: Vec<String> },
    /// Looked at again, and left as it is.
    Kept,
    Cleared,
}

pub fn change(message: &Message) -> Option<Change> {
    let called = Called::done_in(message, GOAL)?;
    if called.name != "write" {
        return Some(Change::Cleared);
    }
    if called.result == KEPT {
        return Some(Change::Kept);
    }
    let opened = called.result.split_once(OPENED).map_or("", |(_, rest)| rest.split([';', '.']).next().unwrap_or_default());
    let opened: Vec<String> = opened.split(", ").filter(|name| !name.is_empty()).map(str::to_string).collect();
    let is_named = |name: &str| opened.iter().any(|open| open == name) || called.result.contains(&format!("; {name} is not open: "));
    let (text, _) = read(&called.input, is_named);
    Some(Change::Written { text, opened })
}

/// The goal that stands, and which message wrote it; none before the first, and after it was cleared.
pub fn standing(messages: &[Message]) -> Option<(usize, String)> {
    match messages.iter().enumerate().rev().find_map(|(at, message)| change(message).filter(|change| *change != Change::Kept).map(|change| (at, change)))? {
        (at, Change::Written { text, .. }) => Some((at, text)),
        _ => None,
    }
}

/// `no change, because the colour is as it was`: what is written where the goal stays as it is.
fn is_no_change(text: &str) -> bool {
    let text = text.to_lowercase();
    text.strip_prefix("no change").is_some_and(|rest| rest.trim_start_matches([',', ':', '.', '-', ' ']).starts_with("because"))
}

/// Which message last wrote the goal, or looked at it again.
pub fn looked_at(messages: &[Message]) -> Option<usize> {
    messages.iter().rposition(|message| matches!(change(message), Some(Change::Written { .. } | Change::Kept)))
}

/// The place of the message that cleared the last goal: what was done until then is over.
pub fn cleared(messages: &[Message]) -> Option<usize> {
    messages.iter().rposition(|message| change(message) == Some(Change::Cleared))
}

/// Closes all that is open. In words, what that was; empty when nothing was.
fn close_all(lives: &[Arc<dyn Live>]) -> String {
    let open: Vec<String> = lives.iter().flat_map(|live| live.close_all()).collect();
    if open.is_empty() { String::new() } else { format!("; closed {}", open.join(", ")) }
}

/// The line that clears a goal once a reply has reached it, as if the model had.
pub fn reached(lives: &[Arc<dyn Live>]) -> String {
    Called::new(&format!("{GOAL}.clear"), "", Ok(format!("{REACHED}{}", close_all(lives)))).write()
}

/// Whether this message is that line: it comes after the reply, which a page shows last.
pub fn is_reached(message: &Message) -> bool {
    message.role == Role::Tool && Called::done_in(message, GOAL).is_some_and(|called| called.result.starts_with(REACHED))
}

/// Whether a reply waits for the person: it ends with a question, whatever buttons or choices stand
/// under it. The goal then stays until they have answered.
pub fn asks(reply: &str) -> bool {
    let last = reply.lines().map(str::trim).rfind(|line| !line.is_empty() && !line.starts_with(['-', '|', '`']) && !line.starts_with("* "));
    last.is_some_and(|line| line.trim_end_matches(['*', '_', '"', ')', ' ']).ends_with(['?', '？', '؟']))
}

/// `the text, web-app, brief`: the text, and the names of skills after it. Commas in the text stay there.
fn read(input: &str, is_skill: impl Fn(&str) -> bool) -> (String, Vec<String>) {
    let input = input.trim();
    // `text, <<<…`: the argument's own name before it, as if it were one more.
    let input = input.strip_prefix("text").map(|rest| rest.trim_start_matches([',', ':', '=', ' '])).filter(|rest| rest.starts_with(['<', '"'])).unwrap_or(input);
    // After a text that has its end, what stands there can only be meant as a skill.
    if let Ok(Some(block)) = block::read(input) {
        return (block.text.trim().to_string(), names(&input[block.length..]));
    }
    if input.starts_with('"') && let Ok(parts) = block::parts(input, 2) && parts[0].exact {
        return (parts[0].text.trim().to_string(), parts.get(1).map_or(Vec::new(), |rest| names(&rest.text)));
    }
    let (mut text, mut found) = (input, Vec::new());
    while let Some((before, last)) = text.rsplit_once(',') {
        let mut named = names(last);
        if named.is_empty() || !named.iter().all(|name| is_skill(name)) {
            break;
        }
        named.append(&mut found);
        (text, found) = (before.trim_end(), named);
    }
    (block::unwrapped(text).trim().to_string(), found)
}

/// `skills: [web-app, brief]` or `web-app, brief`: each name.
fn names(written: &str) -> Vec<String> {
    let written = block::unwrapped(written.trim().trim_start_matches(',').trim());
    let written = written.trim().trim_start_matches("skills").trim_start_matches([':', '=', ' ']);
    written.split([',', '\n']).map(|name| name.trim_matches([' ', '[', ']', '"', '\''])).filter(|name| !name.is_empty()).map(str::to_string).collect()
}

/// `goal.write(text)`.
pub fn artifact(free: &Free) -> Artifact {
    let free = free.clone();
    let write = at_once(move |input| {
        let (text, _) = read(input, |_| false);
        if text.is_empty() {
            return Err("give its text: goal.write(what is to be there, and how one sees it)".to_string());
        }
        if is_no_change(&text) {
            return Ok(KEPT.to_string());
        }
        free.may_be_goal(text.chars().count())?;
        Ok(WRITTEN.to_string())
    });
    let tool = Tool::new("write", "your goal: what is to be there, how one sees it, and what you found out since. Where the person said more and it stays as it is: no change, because …", &["text"], write).that(Does::Tidies);
    Artifact { name: GOAL.into(), description: String::new(), parts: vec![Part::Tool(tool)], context: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_an_old_history_the_skills_after_a_text_are_read_and_its_own_commas_stay() {
        let of = |input: &str| read(input, |name| ["web-app", "brief"].contains(&name));
        assert_eq!(of("A page: list, add, remove"), ("A page: list, add, remove".into(), vec![]));
        assert_eq!(of("A page: list, add, web-app, brief"), ("A page: list, add".into(), vec!["web-app".into(), "brief".into()]));
        for skills in ["skills: [web-app]", "web-app", "\"web-app\"", "<<<\nweb-app\n>>>"] {
            for text in ["<<<\nA page,\nin two files\n>>>", "\"A page,\\nin two files\""] {
                assert_eq!(of(&format!("{text}, {skills}")), ("A page,\nin two files".into(), vec!["web-app".into()]), "{text}, {skills}");
            }
        }
        assert_eq!(of("text, <<<\nA page\n>>>, skills: [web-app, brief]"), ("A page".into(), vec!["web-app".into(), "brief".into()]));
        assert_eq!(of("text, in two colours").0, "text, in two colours");
        assert_eq!(of("<<<\nA page\n>>>, webapp").1, ["webapp"], "said, so that it can be told that there is none");
    }

    #[test]
    fn what_was_written_is_read_back_with_the_skills_that_were_opened_and_no_other() {
        let of = |input: &str, came: &str| change(&Message::now(Role::Tool, Called::new("goal.write", input, Ok(came.into())).write()));
        let written = |opened: &[&str]| Some(Change::Written { text: "A page".into(), opened: opened.iter().map(|name| name.to_string()).collect() });
        assert_eq!(of("A page", "written"), written(&[]));
        assert_eq!(of("A page", "written; opened web-app, brief. Put on your checklists: build: a; b; app is not open: no room"), written(&["web-app", "brief"]));
        assert_eq!(of("A page", "written; app is not open: opened late"), written(&[]));
        assert_eq!(of("A page, web-app, app", "written; opened web-app; app is not open: no room"), written(&["web-app"]));
    }

    #[test]
    fn a_reply_that_ends_with_a_question_waits_whatever_it_shows_under_it() {
        assert!(asks("Two ways.\nWhich one do you want?\n- button: The first\n- button: The second") && asks("**¿Rojo o azul?**"));
        assert!(!asks("You asked: why?\nBecause it was late.") && !asks("Done."));
    }
}
