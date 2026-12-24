//! cycle.rs: `cycles/{name}.md`, the numbers and the sentences of something that goes round. The steps
//! and their order are code; what they count to and what they say is in the file.
//!
//! ```text
//! what the person says ─► the prompt ─► fits? ─► the model ─► read? ─► its calls ─► what each gave ─┐
//!                              ▲       shorten-at          unread      no-tool      same            │
//!                              │       keep-last                                    same-again      │
//!                              │       worth, whole, long                                           │
//!                              └────────────────────────────────────────────────────────────────────┘
//!                                             a reply ─► work left undone? ─► the person
//!                                                        hold-reply, held-back
//! ```
//!
//! A key left out is as built in (`DEFAULTS`). A file with a mistake in it is refused whole, with the
//! line, and what is built in is used: no request waits for a file to be mended.

use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use crate::Error;
use crate::read::typed;
use crate::record::{Record, written};
use crate::store::{Kind, Store, Written};

/// Every cycle is of this kind. Its text is the longest thing it says.
pub const KIND: Kind = Kind::many("cycles").with_text("text");

pub trait Cycle: Record {
    /// Its file, `cycles/{NAME}.md`.
    const NAME: &'static str;
    /// The keys that are numbers, each with what it may be.
    const NUMBERS: &'static [(&'static str, RangeInclusive<u32>)];
    /// The keys that are sentences with something put into them, and what each must have a place for.
    const HOLES: &'static [(&'static str, &'static [&'static str])];
}

/// What the store has, over what is built in; and why not, where its file is refused.
pub fn cycle<C: Cycle>(store: &dyn Store) -> (C, Option<Error>) {
    match store.record(C::KIND, C::NAME).and_then(|found| found.map(|written| checked(store, &written)).transpose()) {
        Ok(found) => (found.unwrap_or_else(built_in), None),
        Err(problem) => (built_in(), Some(problem)),
    }
}

/// The cycle with every key left out.
pub fn built_in<C: Cycle>() -> C {
    let nowhere = crate::Markdown::new(std::sync::Arc::new(crate::Memory::default()));
    typed(&nowhere, C::NAME, &Written { place: C::NAME.to_string(), keys: Vec::new() }).expect("what is built in can be read")
}

/// A cycle as its type, or what is wrong with it and in which line.
pub fn checked<C: Cycle>(store: &dyn Store, written: &Written) -> Result<C, Error> {
    for key in &written.keys {
        let refused = |why: String| Err(Error::file(&key.place, format!("{}: {why}", key.key)));
        if let Some((_, range)) = C::NUMBERS.iter().find(|(name, _)| *name == key.key)
            && !key.value.parse().is_ok_and(|number| range.contains(&number))
        {
            return refused(format!("{:?} is not a whole number from {} to {}", key.value, range.start(), range.end()));
        }
        let holes = C::HOLES.iter().find(|(name, _)| *name == key.key).map_or(&[][..], |(_, holes)| holes);
        if let Some(lost) = holes.iter().find(|hole| !key.value.contains(**hole)) {
            return refused(format!("{lost} is not in it, and what is told there would be lost"));
        }
    }
    typed(store, C::NAME, written)
}

/// The words with each hole filled. What is put in is not looked at again: it may have braces of its own.
pub fn fill(words: &str, holes: &[(&str, &str)]) -> String {
    let (mut said, mut rest) = (String::new(), words);
    while let Some(at) = rest.find('{') {
        said += &rest[..at];
        rest = &rest[at..];
        let (put, after) = holes.iter().find_map(|(hole, value)| Some((*value, rest.strip_prefix(hole)?))).unwrap_or(("{", &rest[1..]));
        said += put;
        rest = after;
    }
    said + rest
}

/// `cycles/request.md`: from what the person says to the reply.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Request {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// The share of what the model can read, in percent, from which older messages are summed up.
    #[serde(deserialize_with = "written::number")]
    pub shorten_at: usize,
    /// How many of the last messages are never summed up.
    #[serde(deserialize_with = "written::number")]
    pub keep_last: usize,
    /// The least share, in percent, that the older messages must fill to be worth a call: less, and the
    /// prompt would soon be full again.
    #[serde(deserialize_with = "written::number")]
    pub worth: usize,
    /// How many of the last messages are written whole.
    #[serde(deserialize_with = "written::number")]
    pub whole: usize,
    /// The most letters an older one has in the prompt.
    #[serde(deserialize_with = "written::number")]
    pub long: usize,
    /// How many of the things that fill a prompt are named.
    #[serde(deserialize_with = "written::number")]
    pub named: usize,
    /// How often running a call may give the same before the model is told so.
    #[serde(deserialize_with = "written::number")]
    pub same: u32,
    /// Whether a reply that leaves begun work undone is sent back, once.
    #[serde(deserialize_with = "written::switch")]
    pub hold_reply: bool,
    pub unread: String,
    pub no_tool: String,
    pub same_again: String,
    pub held_back: String,
    pub nearly_full: String,
    /// What the model is asked for a summary.
    pub text: String,
}

impl Record for Request {
    const KIND: Kind = KIND;
    const DEFAULTS: &'static [(&'static str, &'static str)] = &[
        ("shorten-at", "80"),
        ("keep-last", "6"),
        ("worth", "10"),
        ("whole", "12"),
        ("long", "800"),
        ("named", "4"),
        ("same", "3"),
        ("hold-reply", "on"),
        ("unread", "Your answer could not be read: {error}. Write the keys of the response format and nothing before or after them."),
        ("no-tool", "You called no tool. Call the next one, or reply(words) to answer the person."),
        ("same-again", "Once more will not change it: try something else."),
        ("held-back", "{undone}. Go on with the work; if you need the person's answer to go on, reply again."),
        ("nearly-full", "This prompt is nearly as long as you can read. Close what you do not need now; closed files stay as they are. What fills it: {filled}."),
        ("text", "Below are the older messages between a person and an agent that works with tools. They are about to be taken away: write what the agent must still know to go on.\n\n{summary-so-far}# The messages, oldest first\n{messages}\n\n# What the person asked last\n{asked}\n\n# Your answer\nPlain lines, 300 words at the most, nothing else, and no tool call:\n- what the person asked for and said they want, in their own words\n- what was decided, and why\n- what is done: each file by its name and what it holds, and what a tool showed\n- what went wrong, and what mended it\n- what was being done just now\nKeep what the summary until now says, where it still holds. Add nothing of your own."),
    ];
}

impl Cycle for Request {
    const NAME: &'static str = "request";
    const NUMBERS: &'static [(&'static str, RangeInclusive<u32>)] =
        &[("shorten-at", 50..=95), ("keep-last", 2..=50), ("worth", 1..=50), ("whole", 1..=100), ("long", 100..=20_000), ("named", 1..=20), ("same", 2..=20)];
    const HOLES: &'static [(&'static str, &'static [&'static str])] =
        &[("unread", &["{error}"]), ("held-back", &["{undone}"]), ("nearly-full", &["{filled}"]), ("text", &["{summary-so-far}", "{messages}", "{asked}"])];
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::{Files, Markdown, Memory};

    fn of(text: &str) -> (Request, Option<String>) {
        let files: Arc<dyn Files> = Arc::new(Memory::of([("cycles/request.md", text)]));
        let (request, problem) = cycle(&Markdown::new(files));
        (request, problem.map(|problem| problem.to_string()))
    }

    #[test]
    fn a_key_left_out_is_as_built_in_and_one_that_is_there_counts() {
        let (request, problem) = of("---\nshorten-at: 60\nhold-reply: off\n---\n");
        assert_eq!((request.shorten_at, request.hold_reply, problem), (60, false, None));
        assert_eq!(Request { shorten_at: 80, hold_reply: true, ..request }, built_in());
    }

    #[test]
    fn a_file_with_a_mistake_is_refused_with_its_line_and_what_is_built_in_is_used() {
        for (text, told) in [
            ("---\nkeep-last: 6\nshorten-at: 99\n---\n", "cycles/request.md:3: shorten-at: \"99\" is not a whole number from 50 to 95"),
            ("---\nlong: many\n---\n", "cycles/request.md:2: long: \"many\" is not a whole number from 100 to 20000"),
            ("---\nhold-reply: 1\n---\n", "cycles/request.md:2: hold-reply: \"1\" is neither on nor off"),
            ("---\nunread: Write it again.\n---\n", "cycles/request.md:2: unread: {error} is not in it, and what is told there would be lost"),
            ("---\nsame: 4\n---\nSum up {messages} for {asked}.\n", "cycles/request.md:4: text: {summary-so-far} is not in it, and what is told there would be lost"),
            ("---\nsame: 3\nsteps: ask, act\n---\n", "cycles/request.md:3: steps: unknown field `steps`"),
            ("---\nsame 3\n---\n", "cycles/request.md:2: expected 'key: value'"),
        ] {
            let (request, problem) = of(text);
            assert!(problem.as_ref().is_some_and(|problem| problem.starts_with(told)), "{problem:?}");
            assert_eq!(request, built_in(), "{text}");
        }
    }

    #[test]
    fn what_is_put_into_a_hole_is_not_looked_at_again() {
        assert_eq!(fill("{a} and {b}, {c} {", &[("{a}", "{b}"), ("{b}", "two")]), "{b} and two, {c} {");
    }
}
