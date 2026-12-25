//! steps.rs: a turn, step by step, for whoever wants to know how it went: what it was given, and for each answer of its
//! model what it said, what it did, and what came of that; which files it wrote; and of one who tried something, how
//! they found it. Read from the turn's own messages: nothing else is kept of it.
//!
//! ```text
//!   its messages ─► think, act ─► the calls, each with its result ─► the steps, the first one first
//!                                      └─► files.write, files.edit ─► what it changed
//! ```

use std::sync::Arc;

use chat::quest::Turn;
use chat::quest::how::How;
use chat::quest::watch;
use engine::format::block;
use engine::response::ResponseSpec;
use engine::{Called, Error, Message, Role, Store, Toon, tool};

use super::opened::first_part;

/// All of one turn.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Steps {
    /// When it was given its task, and that to the letter.
    pub given: Option<(String, String)>,
    pub each: Vec<Step>,
}

/// One answer of its model.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Step {
    pub at: String,
    /// What it was told since the one before.
    pub told: Vec<String>,
    pub said: String,
    pub calls: Vec<Called>,
    /// What it handed in.
    pub reply: Option<String>,
    /// It is not there yet, and this goes on now.
    pub now: Option<String>,
}

/// What a call did to a file.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Written(String),
    Edited { before: String, after: String },
}

/// How somebody found what they tried.
#[derive(Debug, Clone, PartialEq)]
pub struct Judged {
    /// The time it was made, from 1.
    pub number: usize,
    pub turn: Option<usize>,
    pub at: String,
    pub by: String,
    pub found: How,
    pub saw: String,
    /// The calls it was seen by, each with its result.
    pub showed: Vec<String>,
}

impl Steps {
    /// What it handed in last.
    pub fn reply(&self) -> Option<&str> {
        self.each.iter().rev().find_map(|step| step.reply.as_deref())
    }

    /// The files it changed, in the order it did so: of one that was written anew only what came then.
    pub fn changes(&self) -> Vec<(String, Change)> {
        let mut found: Vec<(String, Change)> = Vec::new();
        for (file, change) in self.each.iter().flat_map(|step| &step.calls).filter_map(change) {
            if matches!(change, Change::Written(_)) {
                found.retain(|(known, _)| *known != file);
            }
            found.push((file, change));
        }
        found
    }
}

impl Judged {
    /// What the one of this turn, the `n`th, found; none where it is not over, or found nothing.
    pub fn by(store: &Arc<dyn Store>, n: usize, turn: &Turn) -> Option<Judged> {
        let (found, _) = How::read(&turn.came).filter(|(how, _)| turn.is_trying && matches!(how, How::Right | How::Wrong | How::CannotBeTried))?;
        let steps = of(store, turn).unwrap_or_default();
        let showed = steps.each.iter().rfind(|step| !step.calls.is_empty()).map(|step| step.calls.iter().map(Called::brief).collect()).unwrap_or_default();
        Some(Judged { number: 1, turn: Some(n), at: turn.ended.clone().unwrap_or_default(), by: turn.role.clone(), found, saw: steps.reply().map(without_the_verdict).unwrap_or_default(), showed })
    }
}

/// `wrong: it has no king` without its first word: that is said over it.
fn without_the_verdict(reply: &str) -> String {
    match reply.split_once(':') {
        Some((verdict, saw)) if ["right", "wrong", "cannot be tried"].contains(&verdict.trim_matches(|letter: char| !letter.is_alphabetic()).to_lowercase().as_str()) => saw.trim_start_matches(['*', '_']).trim().to_string(),
        _ => reply.trim().to_string(),
    }
}

/// The file a call changed, and how; none for one that failed, or changed none.
pub fn change(call: &Called) -> Option<(String, Change)> {
    let parts = |most: usize| block::parts(&call.input, most).unwrap_or_default().into_iter().skip(1).map(|part| part.text).collect::<Vec<_>>();
    let change = match call.name.as_str() {
        _ if call.has_failed() => return None,
        "files.write" => Change::Written(parts(2).pop().unwrap_or_default()),
        "files.edit" => {
            let [before, after] = <[String; 2]>::try_from(parts(3)).ok()?;
            Change::Edited { before, after }
        }
        _ => return None,
    };
    Some((first_part(&call.input), change))
}

/// What a model's message says, and its reply; none for words that are no answer.
fn read(words: &str) -> Option<(String, Option<String>)> {
    let keys = ["think", "act"].map(|key| (key.to_string(), String::new())).to_vec();
    let answer = ResponseSpec { name: String::new(), keys }.parse(&Toon, words).ok()?;
    let reply = answer.get("act").iter().filter_map(|call| tool::split_call(call)).find(|(name, _)| name == "reply").map(|(_, words)| tool::reply_words(&words));
    Some((answer.get("think").join(" "), reply))
}

pub fn of(store: &Arc<dyn Store>, turn: &Turn) -> Result<Steps, Error> {
    let messages = store.messages(&turn.chat)?;
    Ok(Steps { given: messages.iter().find(|one| one.role == Role::Person).map(|one| (one.at.clone(), one.words.clone())), each: each(&messages) })
}

fn each(messages: &[Message]) -> Vec<Step> {
    let mut steps: Vec<Step> = Vec::new();
    let mut told: Vec<String> = Vec::new();
    let mut is_given = false;
    for message in messages {
        match message.role {
            Role::Person if !is_given => is_given = true,
            Role::Person | Role::Engine => told.push(message.words.clone()),
            Role::Model => {
                let (said, reply) = read(&message.words).unwrap_or_else(|| (message.words.clone(), None));
                steps.push(Step { at: message.at.clone(), told: std::mem::take(&mut told), said, reply, ..Step::default() });
            }
            Role::Tool => {
                let called = watch::calls(std::slice::from_ref(message));
                // (A turn may begin with a call: then nothing was said before it.)
                if steps.is_empty() && !called.is_empty() {
                    steps.push(Step { at: message.at.clone(), ..Step::default() });
                }
                if let Some(step) = steps.last_mut() {
                    step.calls.extend(called);
                }
            }
            Role::Summary | Role::Ended => {}
        }
    }
    if let Some(last) = steps.last_mut() {
        last.told.extend(told);
    }
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_answer_is_a_step_with_what_it_did_and_the_files_it_changed_are_known() {
        let message = |role: Role, words: &str| Message { role, words: words.into(), at: "2026-12-24T11:27:00+01:00".into() };
        let wrote = |name: &str, input: &str| message(Role::Tool, &Called::new(name, input, Ok("done".into())).write());
        let steps = Steps {
            given: None,
            each: each(&[
                message(Role::Person, "Make the clock."),
                message(Role::Model, "think [I look first.]\nact [files.open(a.html)]"),
                message(Role::Tool, "files.open(a.html) → error: there is no a.html"),
                message(Role::Engine, "You said nothing new."),
                message(Role::Model, "think [I write it.]\nact [files.write(a.html, one)]"),
                wrote("files.write", "a.html, one"),
                wrote("files.write", "a.html, <<<\ntwo\n>>>"),
                wrote("files.edit", "a.html, two, three"),
                message(Role::Model, "think [Done.]\nact [reply(It is made.)]"),
            ]),
        };
        assert_eq!((steps.each[0].said.as_str(), steps.each[0].calls[0].has_failed()), ("I look first.", true));
        assert_eq!((&steps.each[1].told[..], steps.reply()), (&["You said nothing new.".to_string()][..], Some("It is made.")));
        let change = |change: Change| ("a.html".to_string(), change);
        assert_eq!(steps.changes(), [change(Change::Written("two".into())), change(Change::Edited { before: "two".into(), after: "three".into() })]);
    }

    #[test]
    fn a_verdict_is_said_over_the_words_and_not_in_them() {
        assert_eq!(["wrong: no king", "**Right:** it is so", "It said: no"].map(without_the_verdict), ["no king", "it is so", "It said: no"]);
    }
}
