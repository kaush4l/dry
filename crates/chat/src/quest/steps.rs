//! steps.rs: a turn, step by step, for whoever wants to know how it went: what it was given, and for each answer
//! of its model the prompt before it, what it said, what it did, and what came of that.
//!
//! ```text
//!   its messages ─► think, act ─► the calls, each with its result ─┐
//!   its trace    ─► a prompt for each answer, and for the one that ├─► the steps, the first one first
//!                   could not be read or is not there yet          ┘
//! ```

use std::sync::Arc;

use engine::response::ResponseSpec;
use engine::message::seconds_between;
use engine::{Called, Error, Message, Role, Store, tool};
use engine::format::toon::Toon;

use super::Turn;
use super::trace::{Prompt, Trace, trace};
use super::watch;

/// All of one turn.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Steps {
    /// When it was given its task, and that to the letter.
    pub given: Option<(String, String)>,
    pub each: Vec<Step>,
    pub trace: Trace,
}

/// One answer of its model.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Step {
    pub at: String,
    pub prompt: Option<Prompt>,
    /// What it was told since the one before.
    pub told: Vec<String>,
    pub said: String,
    pub calls: Vec<Called>,
    /// What it handed in.
    pub reply: Option<String>,
    /// Its answer could not be read, or there was none.
    pub problem: Option<String>,
    /// It is not there yet.
    pub goes_on: bool,
}

/// What a model's message says, and its reply; none for words that are no answer.
fn read(words: &str) -> Option<(String, Option<String>)> {
    // (Some models only act, once there is no more to think.)
    let with = |keys: &[&str]| ResponseSpec { name: String::new(), keys: keys.iter().map(|key| (key.to_string(), String::new())).collect() }.parse(&Toon, words).ok();
    let answer = with(&["think", "act"]).or_else(|| with(&["act"]))?;
    let reply = answer.get("act").iter().filter_map(|call| tool::split_call(call)).find(|(name, _)| name == "reply").map(|(_, words)| tool::reply_words(&words));
    Some((answer.get("think").join(" "), reply))
}

/// Whether an answer kept at `at` can be to this prompt: it was sent, and answered, by then. The next prompt is often
/// sent in the second the answer before it is kept in.
fn is_before(prompt: &Prompt, at: &str) -> bool {
    let took = prompt.answered.map(|seconds| seconds + prompt.waited);
    match (seconds_between(&prompt.at, at), took) {
        (Some(between), Some(took)) => between >= took,
        (None, _) => false,
        _ => *prompt.at < *at,
    }
}

pub fn of(store: &Arc<dyn Store>, turn: &Turn) -> Result<Steps, Error> {
    let messages = store.messages(&turn.chat)?;
    let trace = trace(store, &turn.chat)?.unwrap_or_default();
    Ok(Steps { given: messages.iter().find(|one| one.role == Role::Person).map(|one| (one.at.clone(), one.words.clone())), each: each(&messages, &trace, turn.ended.is_none()), trace })
}

fn each(messages: &[Message], trace: &Trace, goes_on: bool) -> Vec<Step> {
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
                if let Some(step) = steps.last_mut() {
                    step.calls.extend(called);
                }
            }
            Role::Summary | Role::Ended | Role::Session => {}
        }
    }
    // Each answer has the last prompt before it. One that has none came to nothing, or is still to come.
    let mut left: Vec<&Prompt> = trace.prompts.iter().filter(|prompt| !prompt.is_summary).collect();
    for step in steps.iter_mut().rev() {
        step.prompt = left.iter().rposition(|prompt| is_before(prompt, &step.at)).map(|at| left.remove(at).clone());
    }
    let last = left.last().map(|prompt| prompt.at.clone());
    let came_to_nothing = left.into_iter().filter_map(|prompt| {
        let goes_on = goes_on && prompt.failed.is_none() && prompt.answered.is_none() && last.as_ref() == Some(&prompt.at);
        (goes_on || prompt.failed.is_some()).then(|| Step { at: prompt.at.clone(), problem: prompt.failed.clone(), goes_on, prompt: Some(prompt.clone()), ..Step::default() })
    });
    steps.extend(came_to_nothing);
    let sent = |step: &Step| step.prompt.as_ref().map_or(step.at.clone(), |prompt| prompt.at.clone());
    steps.sort_by_key(sent);
    if let Some(last) = steps.last_mut().filter(|_| !told.is_empty()) {
        last.told.extend(told);
    }
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_answer_has_its_prompt_and_one_that_was_not_read_is_a_step_too() {
        let message = |role: Role, words: &str, at: &str| Message { role, words: words.into(), at: at.into() };
        let messages = [
            message(Role::Person, "Make the clock.", "2026-12-24T11:27:00+01:00"),
            message(Role::Model, "think [I look first.]\nact [files.open(a.html)]", "2026-12-24T11:28:00+01:00"),
            message(Role::Tool, "files.open(a.html) → error: there is no a.html", "2026-12-24T11:28:01+01:00"),
            message(Role::Engine, "You said nothing new.", "2026-12-24T11:30:00+01:00"),
            message(Role::Model, "think [Done.]\nact [reply(It is made.)]", "2026-12-24T11:32:00+01:00"),
        ];
        let prompt = |at: &str, failed: Option<&str>, answered: Option<u32>| Prompt { at: format!("2026-12-24T{at}:00+01:00"), failed: failed.map(str::to_string), answered, ..Prompt::default() };
        let trace = Trace { prompts: vec![prompt("11:27", None, Some(9)), prompt("11:29", Some("no act"), Some(8)), prompt("11:31", None, Some(5)), prompt("11:33", None, None)], ..Trace::default() };
        let steps = each(&messages, &trace, true);
        let at: Vec<&str> = steps.iter().map(|step| &step.prompt.as_ref().unwrap().at[11..16]).collect();
        assert_eq!(at, ["11:27", "11:29", "11:31", "11:33"]);
        assert_eq!((steps[0].said.as_str(), steps[0].calls[0].has_failed()), ("I look first.", true));
        assert_eq!(steps[1].problem.as_deref(), Some("no act"));
        assert_eq!((steps[2].reply.as_deref(), &steps[2].told[..]), (Some("It is made."), &["You said nothing new.".to_string()][..]));
        assert!(steps[3].goes_on && !each(&messages, &trace, false).iter().any(|step| step.goes_on));
        // The next prompt goes out in the second an answer is kept in: each is still in its own place.
        let quick = [
            message(Role::Person, "Make the clock.", "2026-12-24T11:00:00+01:00"),
            message(Role::Model, "think [I look.]\nact [files.list()]", "2026-12-24T11:00:06+01:00"),
            message(Role::Model, "act [reply(It is made.)]", "2026-12-24T11:00:07+01:00"),
            message(Role::Model, "think [Once more.]\nact [files.list()]", "2026-12-24T11:00:12+01:00"),
        ];
        let sent = |at: &str, answered: u32| Prompt { at: format!("2026-12-24T11:00:{at}+01:00"), answered: Some(answered), ..Prompt::default() };
        let steps = each(&quick, &Trace { prompts: vec![sent("00", 6), sent("06", 1), sent("07", 5)], ..Trace::default() }, false);
        let order: Vec<(&str, &str)> = steps.iter().map(|step| (step.said.as_str(), &step.prompt.as_ref().unwrap().at[17..19])).collect();
        assert_eq!(order, [("I look.", "00"), ("", "06"), ("Once more.", "07")]);
        assert_eq!(steps[1].reply.as_deref(), Some("It is made."));
        // Without a trace the messages alone are the steps.
        assert_eq!(each(&messages, &Trace::default(), false).len(), 2);
    }
}
