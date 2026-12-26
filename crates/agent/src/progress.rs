//! What the person sees of each step: a few plain lines, and the model's
//! words as it writes them.
//!
//! | step | shown |
//! |---|---|
//! | the model is writing | the words that are new since the last time; its thought is not shown |
//! | the model answered | the rest of its words, then `→ read {"path":"notes.txt"}` per call, cut at `MOST_CALL_SHOWN` |
//! | the run was shortened | the rest of the model's notes, then a line that says what they were |
//! | a tool ran | the first lines of what came back, indented |
//! | the person is asked | `  asking: terminal` (the approver shows the call itself) |
//! | the person said yes or no | `  yes: terminal`, `  no: terminal` |
//! | a problem | the sentence |
//!
//! Every text from the model or a tool goes through `printable` first, so
//! it cannot move the cursor or hide a part of itself on the screen.

use crate::host::Happened;

/// How many lines of a tool's result are shown.
const FIRST_LINES: usize = 3;

/// How many characters of a call's values are shown (a `write` call carries
/// a whole file).
const MOST_CALL_SHOWN: usize = 200;

/// What is printed, with the model's words remembered as far as they are on
/// the screen, so nothing is printed twice. One for each run of steps.
#[derive(Debug, Default)]
pub struct Progress {
    /// The words of the answer under way that are printed already. While
    /// there are any, the last line is still open.
    printed: String,
}

impl Progress {
    /// The text to print for one step, or for the next words of an answer.
    pub fn text(&mut self, happened: &Happened) -> String {
        match happened {
            // (The space around an answer is not shown: the finished answer has none.)
            Happened::Writing(growing) => self.more_of(growing.words.trim()),
            Happened::Answered(answer) => {
                let rest = self.more_of(&answer.words);
                rest + &self.broke_off() + &as_text(&lines(happened))
            }
            Happened::Shortened(notes) => self.more_of(notes) + &self.broke_off() + &as_text(&lines(happened)),
            _ => self.broke_off() + &as_text(&lines(happened)),
        }
    }

    /// End the line the words were printed on, if it is open: the answer is
    /// whole, or it broke off.
    pub fn broke_off(&mut self) -> String {
        if self.printed.is_empty() {
            return String::new();
        }
        self.printed.clear();
        "\n".to_string()
    }

    /// The part of `words` not printed yet. When they do not carry on from
    /// what is printed, they are another answer, and start on a new line.
    fn more_of(&mut self, words: &str) -> String {
        // (`strip_prefix`: what is left of `words` after the words printed, or
        // `None` when it does not begin with them.)
        let more = match words.strip_prefix(self.printed.as_str()) {
            Some(more) => printable(more),
            None => self.broke_off() + &printable(words),
        };
        self.printed = words.to_string();
        more
    }
}

/// Each line, ended.
fn as_text(lines: &[String]) -> String {
    lines.iter().map(|line| format!("{line}\n")).collect()
}

/// The lines to print for one step. The model's words are not among them:
/// `Progress` prints those as they come.
fn lines(happened: &Happened) -> Vec<String> {
    match happened {
        Happened::Answered(answer) => {
            let mut lines = Vec::new();
            for call in &answer.calls {
                lines.push(format!("→ {} {}", call.name, first_characters(&printable(&call.with.to_string()), MOST_CALL_SHOWN)));
            }
            lines
        }
        Happened::Shortened(_) => vec!["  (the run had grown long: these are the model's notes, and it goes on from them)".to_string()],
        Happened::Ran { came_back, failed, .. } => first_lines(&printable(came_back), *failed),
        Happened::Asking(call) => vec![format!("  asking: {}", call.name)],
        Happened::Allowed(call) => vec![format!("  yes: {}", call.name)],
        Happened::Refused(call) => vec![format!("  no: {}", call.name)],
        Happened::Writing(_) | Happened::Waiting => Vec::new(),
        Happened::Problem(problem) => vec![printable(problem)],
    }
}

/// A text as it is safe to print: control characters (carriage return,
/// escape) and the marks that turn text around are shown as `\r`,
/// `\u{1b}`, `\u{202e}`. A line break stays a line break.
pub fn printable(text: &str) -> String {
    let mut shown = String::new();
    for character in text.chars() {
        if hides_text(character) {
            // (`escape_default`: the character written out as `\r` or `\u{1b}`.)
            shown.push_str(&character.escape_default().to_string());
        } else {
            shown.push(character);
        }
    }
    shown
}

/// Whether a character can move the cursor or reorder what is shown.
fn hides_text(character: char) -> bool {
    let control = character.is_control() && character != '\n' && character != '\t';
    // (`'\u{202A}'..='\u{202E}'`: every character from the first to the last, both included.)
    let turns_text_around = matches!(character, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}');
    control || turns_text_around
}

/// The first characters of a text, with `…` when there were more.
fn first_characters(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_string();
    }
    let first: String = text.chars().take(most).collect();
    format!("{first}…")
}

/// The first lines of a result, indented, and how many more there are.
fn first_lines(came_back: &str, failed: bool) -> Vec<String> {
    let all: Vec<&str> = came_back.lines().collect();
    let mut lines = Vec::new();
    for line in all.iter().take(FIRST_LINES) {
        lines.push(format!("  {line}"));
    }
    if all.len() > FIRST_LINES {
        lines.push(format!("  … {} more lines", all.len() - FIRST_LINES));
    }
    if failed {
        lines.push("  (failed)".to_string());
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use dry_core::engine::wire::Growing;
    use dry_core::engine::{Answer, Call};
    use serde_json::json;

    fn writing(words: &str) -> Happened {
        Happened::Writing(Growing { words: words.into(), thought: "Hm.".into(), calls: Vec::new(), waits: None })
    }

    fn answered(words: &str, calls: Vec<Call>) -> Happened {
        Happened::Answered(Answer { words: words.into(), calls, ..Answer::default() })
    }

    fn call() -> Call {
        Call { id: "1".into(), name: "read".into(), with: json!({ "path": "notes.txt" }) }
    }

    #[test]
    fn notes_are_shown_once_and_said_to_be_notes() {
        let mut progress = Progress::default();
        let shown = progress.text(&writing("They said")) + &progress.text(&Happened::Shortened("They said hi.".into()));
        assert!(shown.starts_with("They said hi.\n  (the run had grown long"), "{shown}");
    }

    #[test]
    fn an_answer_shows_its_words_then_its_calls() {
        let shown = Progress::default().text(&answered("I will look.", vec![call()]));
        assert_eq!(shown, "I will look.\n→ read {\"path\":\"notes.txt\"}\n");
    }

    #[test]
    fn words_shown_as_they_come_are_not_shown_again_at_the_end() {
        let mut progress = Progress::default();
        let mut shown = String::new();
        // The model wrote space around its answer; the finished answer has none.
        for happened in [writing("\n\n"), writing("\n\nI will"), writing("\n\nI will look. \n"), answered("I will look.", vec![call()])] {
            shown.push_str(&progress.text(&happened));
        }
        assert_eq!(shown, "I will look.\n→ read {\"path\":\"notes.txt\"}\n");
    }

    #[test]
    fn a_finished_answer_that_differs_from_what_was_shown_is_shown_whole() {
        let mut progress = Progress::default();
        assert_eq!(progress.text(&writing("Hello w")), "Hello w");
        assert_eq!(progress.text(&answered("Goodbye.", Vec::new())), "\nGoodbye.\n");
    }

    #[test]
    fn an_answer_that_breaks_off_ends_its_line() {
        let mut progress = Progress::default();
        progress.text(&writing("Half an ans"));
        assert_eq!(progress.broke_off(), "\n");
        assert_eq!(progress.broke_off(), "");
        // Asked again, the answer starts from its beginning.
        assert_eq!(progress.text(&writing("Half")), "Half");
    }

    #[test]
    fn a_long_call_is_cut_when_shown() {
        let write = Call { id: "1".into(), name: "write".into(), with: json!({ "path": "a.txt", "text": "x".repeat(1000) }) };
        let answer = Answer { calls: vec![write], ..Answer::default() };
        let shown = &lines(&Happened::Answered(answer))[0];
        assert!(shown.ends_with('…') && shown.chars().count() < 220, "{shown}");
    }

    #[test]
    fn a_result_shows_its_first_lines_and_counts_the_rest() {
        let ran = Happened::Ran { call: call(), came_back: "1\n2\n3\n4\n5".into(), failed: true };
        assert_eq!(lines(&ran), ["  1", "  2", "  3", "  … 2 more lines", "  (failed)"]);
    }

    #[test]
    fn text_that_could_hide_itself_is_shown_written_out() {
        assert_eq!(printable("rm -rf ~ #\r\u{1b}[2Kls"), "rm -rf ~ #\\r\\u{1b}[2Kls");
        assert_eq!(printable("a\u{202e}b\nc\td"), "a\\u{202e}b\nc\td");
    }
}
