//! compact.rs: keeps the prompt within what the model can read. Before every model call the prompt is
//! counted against the window of the model asked; from a share of it on, older messages are summed up by
//! one call of their own. That share, and what is asked, are in `cycles/request.md` (`cycle.rs`).
//!
//! ```text
//! messages kept    0 ……………………… 41 │ 42 … 47 │ 48  [summary] In place of the first 42 messages: …
//! in the prompt    the summary       │ 42 … 47 │
//! ```
//!
//! Nothing is taken from the store: the summary is one more message there, and what is open and what
//! is done are still read back from all of them. The next summary is made from this one and what came
//! after it.

use std::fmt;

use crate::cycle::{Request, fill};
use crate::message::{Message, Role};

/// Characters to a token where the model's own count cannot be had: fewer than most text has, so
/// that a guess is rather too long than too short.
const CHARACTERS: usize = 3;

/// How long a prompt is, against the most the model can read.
#[derive(Debug, Clone, PartialEq)]
pub struct Length {
    pub tokens: usize,
    pub window: Option<usize>,
    /// By the model's own tokenizer; else guessed from its characters.
    pub is_counted: bool,
}

impl Length {
    pub fn counted(tokens: usize, window: Option<usize>) -> Self {
        Length { tokens, window, is_counted: true }
    }

    pub fn guessed(text: &str, window: Option<usize>) -> Self {
        Length { tokens: tokens_of(text), window, is_counted: false }
    }

    /// How many of so many characters there are to a token here.
    pub fn per_token(&self, characters: usize) -> f32 {
        characters as f32 / self.tokens.max(1) as f32
    }

    /// Whether it fills this share of the window, in percent. Never where the window is not known.
    pub fn is_nearly_full(&self, share: usize) -> bool {
        self.window.is_some_and(|window| self.tokens * 100 >= window * share)
    }

}

/// `5120 tokens of 65536`
impl fmt::Display for Length {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.is_counted {
            write!(f, "about ")?;
        }
        write!(f, "{} tokens", self.tokens)?;
        self.window.map_or(Ok(()), |window| write!(f, " of {window}"))
    }
}

/// A letter outside the plain ones is a token more often, or several.
fn tokens_of(text: &str) -> usize {
    let plain = text.chars().filter(char::is_ascii).count();
    plain.div_ceil(CHARACTERS) + (text.len() - plain).div_ceil(2)
}

/// Whether taking so many characters out of the prompt would make room for more than the next few
/// steps. `window` is in characters too.
pub fn is_worth(cycle: &Request, characters: usize, window: usize) -> bool {
    characters * 100 >= window * cycle.worth
}

/// Whether the model can read this question, with as much room left to answer it as any prompt has.
pub fn can_be_asked(cycle: &Request, question: &str, window: usize) -> bool {
    question.chars().count() * 100 <= window * cycle.prompt
}

/// Whether, after a summary up to `failed` that did not come, another up to `covered` is worth
/// asking for: only once there is clearly more to sum up.
pub fn is_worth_another(cycle: &Request, failed: Option<usize>, covered: usize) -> bool {
    failed.is_none_or(|failed| covered >= failed + cycle.keep_last)
}

/// How a summary's message begins. It is read back (`last`), so it is no sentence of the file.
const BEGINS: &str = "In place of the first ";

/// The words of a summary's message: how many messages it stands for, then what they come to.
pub fn written(covered: usize, summary: &str) -> String {
    format!("{BEGINS}{covered} messages:\n{}", summary.trim())
}

/// The last summary, and how many messages it stands for; none before the first.
pub fn last(messages: &[Message]) -> Option<(&Message, usize)> {
    let summary = messages.iter().rev().find(|message| message.role == Role::Summary)?;
    let covered = summary.words.strip_prefix(BEGINS)?.split_once(' ')?.0.parse().ok()?;
    Some((summary, covered))
}

/// How many of the first messages the next summary may stand for, the fewest first: at the most all
/// but the `keep` last. An answer of the model's stays with what its calls gave. None is no more than
/// the last summary stands for.
pub fn ends(messages: &[Message], keep: usize) -> Vec<usize> {
    let before = last(messages).map_or(0, |(_, covered)| covered);
    let begins = |at: &usize| matches!(messages[*at].role, Role::Person | Role::Model);
    (before + 1..=messages.len().saturating_sub(keep)).filter(begins).collect()
}

/// What the model is asked for a summary.
pub fn question(cycle: &Request, quest: &str, before: Option<&str>, lines: &[String]) -> String {
    let before = before.map_or(String::new(), |summary| format!("# The summary until now\n{summary}\n\n"));
    fill(&cycle.text, &[("{summary-so-far}", &before), ("{messages}", &lines.join("\n")), ("{asked}", quest)])
}

/// What could make room, in words: `takes` is each thing that can leave the prompt, with its tokens.
pub fn filled(named: usize, takes: &[(String, usize)]) -> String {
    let named: Vec<String> = takes.iter().take(named).map(|(what, tokens)| format!("{what} frees {tokens} tokens")).collect();
    if named.is_empty() { "nothing that is open: its instructions, tools and last messages fill it".to_string() } else { named.join("; ") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(roles: &str) -> Vec<Message> {
        let role = |letter| match letter {
            'p' => Role::Person,
            'm' => Role::Model,
            _ => Role::Tool,
        };
        roles.chars().map(|letter| Message::now(role(letter), "x")).collect()
    }

    #[test]
    fn the_last_messages_stay_and_an_answer_is_never_parted_from_what_its_calls_gave() {
        assert_eq!(ends(&said("pmtmtmtmt"), 6), [1, 3]);
        assert_eq!(ends(&said("pmtttttttt"), 6), [1], "the last answer made many calls");
        assert!(ends(&said("pmtmt"), 6).is_empty());
    }

    #[test]
    fn the_next_summary_begins_where_the_last_one_ended() {
        let mut messages = said("pmtmtmtmt");
        messages.push(Message::now(Role::Summary, written(3, " So far. \n")));
        assert_eq!(last(&messages).map(|(message, covered)| (message.words.as_str(), covered)), Some(("In place of the first 3 messages:\nSo far.", 3)));
        assert!(ends(&messages, 6).is_empty(), "one more message is no reason for another");
        messages.extend(said("mtmt"));
        assert_eq!(ends(&messages, 6).last(), Some(&7));
    }

    #[test]
    fn a_prompt_is_nearly_full_from_its_share_of_the_window_on() {
        assert!(!Length::counted(799, Some(1000)).is_nearly_full(80) && Length::counted(800, Some(1000)).is_nearly_full(80));
        assert!(!Length::counted(1_000_000, None).is_nearly_full(80));
        assert_eq!(Length::guessed("four words of text", Some(1000)).to_string(), "about 6 tokens of 1000");
    }
}
