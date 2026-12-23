//! `dry read`: what a session's screen shows, as text; or an instance's
//! run, turn by turn.
//!
//! ```text
//!   dry read shell-1 [--lines 5]   ──► GET /v1/sessions/shell-1/screen ──► the screen, a line each (the last 5)
//!   dry read helper-1 [--lines 2]  ──► GET /v1/instances/helper-1      ──► its turns (the last 2):
//!                                         you: list the files
//!                                         helper calls terminal {"command":"ls"}
//!                                         terminal: notes.txt [exit 0]
//!                                         helper: There is one file, notes.txt.
//! ```
//!
//! With `--json` it is the host's own answer: a screen as `ScreenText`
//! (`{"id","columns","lines","text","ended","seq"}`), an instance as
//! `Shown` (`{"instance":{…},"run":{…}}`). `--lines` cuts the text, or the
//! run's turns, the same way in both.
//!
//! Only a host has a screen: it is the terminal's, in the host's memory.
//! One whose program ended stays readable until the host stops.

use dry_client::LocalHost;
use dry_core::engine::Turn;
use dry_core::instances::Shown;
use dry_core::remote::ScreenText;

use super::reach::{self, Kind};
use super::{Failed, Says};

/// Say what the session `id` shows, or what the instance `id` has done.
pub fn read(host: &LocalHost, id: &str, lines: Option<usize>, as_json: bool, says: &mut Says) -> Result<(), Failed> {
    match reach::kind_of(host, id)? {
        Kind::Session => {
            let mut screen: ScreenText = reach::get(host, &format!("/v1/sessions/{id}/screen"))?;
            if let Some(count) = lines {
                screen.text = last_lines(&screen.text, count);
            }
            match as_json {
                true => says.json(&screen),
                // A screen with nothing on it is no line at all.
                false if screen.text.is_empty() => Ok(()),
                false => says.line(&screen.text),
            }
        }
        Kind::Instance => {
            let mut shown: Shown = reach::get(host, &format!("/v1/instances/{id}"))?;
            if let Some(count) = lines {
                let from = shown.run.turns.len().saturating_sub(count);
                shown.run.turns.drain(..from);
            }
            if as_json {
                return says.json(&shown);
            }
            if shown.run.turns.is_empty() {
                says.note(&format!("{id}: its run has no turns yet."));
            }
            for turn in &shown.run.turns {
                says.line(&turn_said(&shown.instance.engine, turn))?;
            }
            Ok(())
        }
    }
}

/// The last `count` lines of a text.
fn last_lines(text: &str, count: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(count)..].join("\n")
}

/// One turn of a run, as lines for a person: who spoke, and what.
fn turn_said(engine: &str, turn: &Turn) -> String {
    match turn {
        Turn::Person { words } => format!("you: {words}"),
        Turn::Model(answer) => {
            let mut said = Vec::new();
            if !answer.words.is_empty() || answer.calls.is_empty() {
                said.push(format!("{engine}: {}", answer.words));
            }
            for call in &answer.calls {
                said.push(format!("{engine} calls {} {}", call.name, call.with));
            }
            said.join("\n")
        }
        Turn::Tool(step) => match (&step.came_back, step.failed) {
            (None, _) => format!("{}: (not done yet)", step.call.name),
            (Some(came_back), false) => format!("{}: {came_back}", step.call.name),
            (Some(came_back), true) => format!("{} failed: {came_back}", step.call.name),
        },
        Turn::Notes(notes) => format!("notes: {}", notes.words),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dry_core::engine::{Answer, Call, Step};
    use serde_json::json;

    #[test]
    fn the_last_lines_of_a_screen_are_kept() {
        let screen = "$ echo one\none\n$ echo two\ntwo\n$";
        assert_eq!(last_lines(screen, 2), "two\n$");
        assert_eq!(last_lines(screen, 5), screen);
        assert_eq!(last_lines(screen, 50), screen);
        assert_eq!(last_lines("", 3), "");
    }

    #[test]
    fn a_turn_says_who_spoke_and_what() {
        let call = Call { id: "call-1".into(), name: "terminal".into(), with: json!({ "command": "ls" }) };
        assert_eq!(turn_said("helper", &Turn::Person { words: "list the files".into() }), "you: list the files");
        let asks = Turn::Model(Answer { words: "I will look.".into(), calls: vec![call.clone()], ..Answer::default() });
        assert_eq!(turn_said("helper", &asks), "helper: I will look.\nhelper calls terminal {\"command\":\"ls\"}");
        let silent = Turn::Model(Answer { calls: vec![call.clone()], ..Answer::default() });
        assert_eq!(turn_said("helper", &silent), "helper calls terminal {\"command\":\"ls\"}");
        let reply = Turn::Model(Answer { words: "There is one file.".into(), ..Answer::default() });
        assert_eq!(turn_said("builder", &reply), "builder: There is one file.");
        let step = |came_back: Option<&str>, failed: bool| Turn::Tool(Step { call: call.clone(), allowed: None, came_back: came_back.map(str::to_string), failed });
        assert_eq!(turn_said("helper", &step(Some("notes.txt\n[exit 0]"), false)), "terminal: notes.txt\n[exit 0]");
        assert_eq!(turn_said("helper", &step(Some("no such folder"), true)), "terminal failed: no such folder");
        assert_eq!(turn_said("helper", &step(None, false)), "terminal: (not done yet)");
    }
}
