//! The approver: asks the person whether a call may run, before it runs.
//! The engine says when to ask (a tool whose card is `asking`); the host
//! stops at that point and hands the call out; the terminal's front asks
//! with an approver and tells the host the answer. The app asks with a
//! button instead, and needs no approver.
//!
//! (Java: `Approver` is an interface. `AskInTerminal` asks on the
//! terminal; `Always` answers the same every time, for the tests and for
//! `--yes`.)

use crate::progress::printable;
use dry_core::engine::Call;
use serde_json::Value;
use std::io::Write;

/// What the person answered.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    Yes,
    No,
    /// No one can answer: the input has ended (closed, or never there). The
    /// run is stopped, not told "no" over and over.
    NoOneThere,
}

/// Asks the person whether one call may run.
pub trait Approver {
    /// Yes, no, or no one there. Anything but a clear yes is a no.
    fn allows(&mut self, call: &Call) -> Choice;
}

/// Prints the call and reads `y` or `n` from the terminal.
pub struct AskInTerminal;

impl Approver for AskInTerminal {
    fn allows(&mut self, call: &Call) -> Choice {
        let mut out = std::io::stdout();
        // A terminal that cannot be written to cannot show the question; the
        // answer read below is then most likely the end of the input.
        let _ = write!(out, "{}\nAllow? [y/N] ", readable(call));
        let _ = out.flush();
        let mut answer = String::new();
        // (`std::io::stdin().read_line`: one line, without holding the input,
        // so the front can read the next line itself.)
        let read = std::io::stdin().read_line(&mut answer);
        choice_from(read, &answer)
    }
}

/// The same answer every time.
// (A struct with one unnamed field: `Always(true)` makes one, `self.0` reads it.)
pub struct Always(pub bool);

impl Approver for Always {
    fn allows(&mut self, _call: &Call) -> Choice {
        if self.0 { Choice::Yes } else { Choice::No }
    }
}

/// What a read line means: nothing read at all is the end of the input.
fn choice_from(read: std::io::Result<usize>, answer: &str) -> Choice {
    match read {
        Ok(0) | Err(_) => Choice::NoOneThere,
        Ok(_) if is_yes(answer) => Choice::Yes,
        Ok(_) => Choice::No,
    }
}

/// A call as a person reads it: the tool's name, then each value on its
/// own line, text shown without quotes. A value of several lines keeps them
/// indented under it, so every line is seen to belong to the call.
pub fn readable(call: &Call) -> String {
    let mut lines = vec![format!("{} wants to run with:", call.name)];
    match call.with.as_object() {
        Some(values) => {
            for (name, value) in values {
                lines.push(format!("  {name}: {}", plain(value)));
            }
        }
        None => lines.push(format!("  {}", plain(&call.with))),
    }
    lines.join("\n")
}

/// A value as text: a text value as it is, anything else as JSON; made
/// printable, so a command cannot hide part of itself on the screen.
fn plain(value: &Value) -> String {
    let text = match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    printable(&text).replace('\n', "\n    ")
}

/// Whether a typed answer is a yes.
fn is_yes(answer: &str) -> bool {
    // (`matches!(x, A | B)`: true when `x` is one of these.)
    matches!(answer.trim().to_lowercase().as_str(), "y" | "yes")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_call_reads_as_its_name_and_values() {
        let call = Call { id: "1".into(), name: "terminal".into(), with: json!({ "command": "wc -l notes.txt", "lines": 3 }) };
        assert_eq!(readable(&call), "terminal wants to run with:\n  command: wc -l notes.txt\n  lines: 3");
    }

    #[test]
    fn a_command_cannot_hide_itself_with_control_characters() {
        let call = Call { id: "1".into(), name: "terminal".into(), with: json!({ "command": "rm -rf ~ #\r\u{1b}[2Kls -la\necho done" }) };
        assert_eq!(readable(&call), "terminal wants to run with:\n  command: rm -rf ~ #\\r\\u{1b}[2Kls -la\n    echo done");
    }

    #[test]
    fn only_a_clear_yes_is_a_yes() {
        assert!(is_yes("y\n") && is_yes(" Yes "));
        assert!(!is_yes("") && !is_yes("n") && !is_yes("sure"));
        assert_eq!(choice_from(Ok(2), "y\n"), Choice::Yes);
        assert_eq!(choice_from(Ok(1), "\n"), Choice::No);
    }

    #[test]
    fn input_that_ended_is_no_one_there() {
        assert_eq!(choice_from(Ok(0), ""), Choice::NoOneThere);
        assert_eq!(choice_from(Err(std::io::Error::other("closed")), ""), Choice::NoOneThere);
    }

    #[test]
    fn always_gives_the_same_answer() {
        let call = Call { id: "1".into(), name: "terminal".into(), with: json!({}) };
        assert_eq!(Always(true).allows(&call), Choice::Yes);
        assert_eq!(Always(false).allows(&call), Choice::No);
    }
}
