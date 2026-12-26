//! run.rs: a request as a row of moments, for a part of the canvas that shows what goes on (`story.rs`).
//! Nothing is noted down for it: the moments are read from what the chat keeps, so one that is over is
//! gone through in the same way as one that goes on, and always comes out the same.
//!
//! ```text
//!  asked ─► thinks ─► decides ─► acts · fails ─► thinks ─► … ─► replies · stopped
//!                         ▲  corrected ┘ (an answer that could not be used)
//! ```

use std::collections::BTreeMap;

use chat::{RequestState, Shown, View};
use engine::Role;

use crate::chat::ink::first_line;
use crate::chat::step;

/// What can be happening.
pub const PHASES: [&str; 9] = ["asked", "thinks", "decides", "acts", "fails", "corrected", "shortens", "replies", "stopped"];

/// What a story can show of a moment.
pub const VALUES: [&str; 18] = ["phase", "said", "thought", "tool", "given", "came", "told", "reply", "answers", "calls", "failed", "at", "all", "goal", "open", "tokens", "window", "full"];

/// Only the prompt that comes next is measured, so what is in it is not known of a moment that is past.
const OF_NOW: [&str; 5] = ["goal", "open", "tokens", "window", "full"];

pub type Moment = BTreeMap<&'static str, String>;

/// The last request of the agent shown, and the drawings beside it on the canvas.
#[derive(Debug, Default)]
pub struct Run {
    /// The place of the person's words it began with: another one begins elsewhere.
    pub began: usize,
    pub moments: Vec<Moment>,
    /// By the part's name.
    pub drawings: BTreeMap<String, String>,
}

impl Run {
    pub fn of(view: &View, is_working: bool) -> Run {
        let mut run = Run::told(&view.history, view.ended.as_ref(), is_working);
        run.drawings = view.canvas.iter().filter(|part| part.kind == "drawing").map(|part| (part.name.clone(), part.text.clone())).collect();
        let Some(now) = run.moments.last_mut() else { return run };
        // (There, and perhaps empty: that none is set is known too.)
        now.insert("goal", short(view.holds.goal.as_deref().unwrap_or_default()));
        now.insert("open", short(&view.holds.open()));
        // While it works the page keeps the length from before it began, which is no longer so.
        if let Some(length) = view.length.as_ref().filter(|_| !is_working) {
            now.insert("tokens", length.tokens.to_string());
            if let Some(window) = length.window.filter(|window| *window > 0) {
                now.insert("window", window.to_string());
                now.insert("full", (length.tokens * 100 / window).to_string());
            }
        }
        run
    }

    fn told(history: &[Shown], ended: Option<&RequestState>, is_working: bool) -> Run {
        let Some(began) = history.iter().rposition(|message| message.role == Role::Person) else { return Run::default() };
        let mut run = Run { began, ..Run::default() };
        // What is known stays known, until something takes its place.
        let mut now = Moment::from([("answers", "0".to_string()), ("calls", "0".to_string()), ("failed", "0".to_string())]);
        for (place, message) in history.iter().enumerate().skip(began) {
            if message.role == Role::Model {
                run.moments.push(at(&mut now, "thinks"));
            }
            let phase = match (message.role, step(&message.words)) {
                (Role::Person, _) => {
                    now.insert("said", short(&message.words));
                    "asked"
                }
                (Role::Model, _) => {
                    count(&mut now, "answers");
                    now.insert("thought", short(message.think.as_deref().unwrap_or_default()));
                    match message.reply.as_ref().filter(|_| !is_held_back(&history[place + 1..])) {
                        Some(reply) => {
                            now.insert("reply", short(reply));
                            "replies"
                        }
                        None => "decides",
                    }
                }
                (Role::Tool, Some(step)) => {
                    let has_failed = step.came.starts_with("error");
                    count(&mut now, "calls");
                    now.extend([("tool", step.name), ("given", short(&step.given)), ("came", short(&step.came))]);
                    if has_failed {
                        count(&mut now, "failed");
                    }
                    if has_failed { "fails" } else { "acts" }
                }
                (Role::Engine | Role::Tool, _) => {
                    // (The engine says it, and no tool gave it.)
                    now.insert("told", short(&message.words));
                    "corrected"
                }
                (Role::Summary, _) => "shortens",
                (Role::Ended | Role::Session, _) => continue,
            };
            run.moments.push(at(&mut now, phase));
        }
        let is_over = |phase: &str| ["replies", "stopped"].contains(&phase);
        let last = run.moments.last().and_then(|moment| moment.get("phase")).cloned().unwrap_or_default();
        match ended.filter(|_| !is_working) {
            // (After its answer the model's calls are made, which is no thinking.)
            None if is_working && last != "decides" && !is_over(&last) => run.moments.push(at(&mut now, "thinks")),
            Some(ended) if *ended != RequestState::Replied => {
                now.insert("told", short(&ended.words()));
                run.moments.push(at(&mut now, "stopped"));
            }
            _ => {}
        }
        let all = run.moments.len();
        for (number, moment) in run.moments.iter_mut().enumerate() {
            moment.extend([("at", (number + 1).to_string()), ("all", all.to_string())]);
        }
        run
    }
}

/// The most letters of a value that are kept: each moment has all the values, and a tool may give a line of megabytes.
const MOST: usize = 200;

/// A value as it is shown: its first line, and of that no more than there is room for.
fn short(words: &str) -> String {
    let first = first_line(words);
    match first.char_indices().nth(MOST) {
        Some((end, _)) => format!("{}…", &first[..end]),
        None => first,
    }
}

/// Whether the engine kept the reply before `after` from the person, and said so to the model, as it does with one
/// written before the model had read what its calls gave.
fn is_held_back(after: &[Shown]) -> bool {
    after.iter().take_while(|message| !matches!(message.role, Role::Model | Role::Person)).any(|message| message.role == Role::Tool && message.words.starts_with("reply → error"))
}

fn at(now: &mut Moment, phase: &str) -> Moment {
    now.insert("phase", phase.to_string());
    now.clone()
}

fn count(now: &mut Moment, what: &'static str) {
    let so_far = now.get(what).and_then(|number| number.parse::<usize>().ok()).unwrap_or_default();
    now.insert(what, (so_far + 1).to_string());
}

/// The words with each `{value}` as it is at this moment, one line of it.
pub fn filled(words: &str, moment: &Moment, not_known: &str) -> String {
    let mut told = String::new();
    let mut rest = words;
    while let Some((before, after)) = rest.split_once('{') {
        let Some((name, after)) = after.split_once('}') else { break };
        told += before;
        told += match moment.get(name.trim()) {
            Some(value) if !value.is_empty() => value,
            None if OF_NOW.contains(&name.trim()) => not_known,
            _ => "–",
        };
        rest = after;
    }
    told + rest
}

/// The same of what is said in sentences: one that names what is not known of this moment is left out, since with a
/// gap in it, it says nothing. None when none is left.
pub fn told_in_full(words: &str, moment: &Moment) -> Option<String> {
    let is_known = |sentence: &&str| named(sentence).iter().all(|name| !OF_NOW.contains(name) || moment.contains_key(name));
    let mut before = ' ';
    let ends = |letter: char| {
        let is_end = "。！？".contains(letter) || letter == ' ' && ".!?".contains(before);
        before = letter;
        is_end
    };
    let left: String = words.split_inclusive(ends).filter(is_known).collect();
    Some(filled(left.trim_end(), moment, "")).filter(|told| !told.is_empty())
}

/// The values the words name, each as it is written.
pub fn named(words: &str) -> Vec<&str> {
    words.split('{').skip(1).filter_map(|rest| rest.split_once('}')).map(|(name, _)| name.trim()).collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    #[cfg(target_family = "wasm")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    fn said(role: Role, words: &str) -> Shown {
        Shown { role, words: words.into(), think: (role == Role::Model).then(|| words.to_string()), reply: None }
    }

    /// One request before, then one with a call that failed and one that did not.
    pub fn a_run(is_working: bool) -> Run {
        let mut history = vec![said(Role::Person, "Hello"), said(Role::Person, "What is in a.txt?"), said(Role::Model, "I open it."), said(Role::Tool, "files.open(b.txt) → error: b.txt: not there"), said(Role::Model, "The name was wrong."), said(Role::Tool, "files.open(a.txt) → opened a.txt")];
        if !is_working {
            history.push(Shown { reply: Some("Two lines.".into()), ..said(Role::Model, "I know it.") });
        }
        Run::told(&history, Some(&RequestState::Replied).filter(|_| !is_working), is_working)
    }

    fn phases(run: &Run) -> Vec<&str> {
        run.moments.iter().map(|moment| moment["phase"].as_str()).collect()
    }

    #[test]
    fn a_reply_the_person_was_not_shown_is_none() {
        let reply = |words: &str| Shown { reply: Some(words.into()), ..said(Role::Model, "It is done.") };
        let held = said(Role::Tool, "reply → error, so the person was shown nothing: read what came first");
        let history = [said(Role::Person, "Write a.txt"), reply("Too soon."), said(Role::Tool, "files.write(a.txt) → wrote a.txt"), held, reply("It is there.")];
        let run = Run::told(&history, Some(&RequestState::Replied), false);
        assert_eq!(phases(&run), ["asked", "thinks", "decides", "acts", "corrected", "thinks", "replies"]);
        assert!(run.moments[4]["came"].starts_with("wrote") && run.moments[4]["told"].starts_with("reply → error"));
        assert_eq!((run.moments[4].get("reply"), run.moments[6]["reply"].as_str()), (None, "It is there."));
    }

    #[test]
    fn a_line_without_end_is_cut_at_a_letter_and_what_is_known_to_be_empty_is_not_lost() {
        let run = Run::told(&[said(Role::Person, &"é".repeat(5_000))], None, true);
        assert_eq!(run.moments[0]["said"].chars().count(), MOST + 1);
        let moment = Moment::from([("open", String::new())]);
        assert_eq!(filled("{open} {goal}", &moment, "not kept"), "– not kept");
    }

    #[test]
    fn a_request_is_read_as_what_happened_in_it_and_no_other_is() {
        let run = a_run(false);
        assert_eq!(phases(&run), ["asked", "thinks", "decides", "fails", "thinks", "decides", "acts", "thinks", "replies"]);
        let last = &run.moments[8];
        assert_eq!((run.began, last["said"].as_str(), last["answers"].as_str(), last["calls"].as_str(), last["failed"].as_str()), (1, "What is in a.txt?", "3", "2", "1"));
        assert_eq!((run.moments[3]["came"].as_str(), last["reply"].as_str()), ("error: b.txt: not there", "Two lines."));
    }

    /// One who looks at the fifth moment still looks at the same one when more has happened.
    #[test]
    fn what_goes_on_is_the_beginning_of_what_is_over() {
        let (now, later) = (a_run(true), a_run(false));
        assert_eq!(phases(&now), phases(&later)[..8]);
    }

    #[test]
    fn a_request_that_was_stopped_ends_so() {
        let run = Run::told(&[said(Role::Person, "Hello")], Some(&RequestState::Stopped), false);
        assert_eq!(phases(&run), ["asked", "stopped"]);
        assert!(Run::told(&[], None, false).moments.is_empty());
    }

    #[test]
    fn a_value_stands_where_it_is_named_and_what_is_not_known_is_said() {
        let run = a_run(false);
        assert_eq!(filled("{tool} gave {came}, {calls} so far", &run.moments[6], "not kept"), "files.open gave opened a.txt, 2 so far");
        assert_eq!(filled("{tool}, {tokens}, {open", &run.moments[0], "not kept"), "–, not kept, {open");
    }

    #[test]
    fn a_sentence_that_would_have_a_gap_is_left_out_and_the_others_stay() {
        let run = a_run(false);
        let told = |words: &str| told_in_full(words, &run.moments[6]);
        assert_eq!(told("The prompt has {tokens} tokens, {full}% of all."), None);
        assert_eq!(told("It made {calls} calls. The prompt has {tokens} tokens. {tool} came last.").as_deref(), Some("It made 2 calls. files.open came last."));
        assert_eq!(told("It made {calls} calls. The prompt has {tokens} tokens.").as_deref(), Some("It made 2 calls."));
        assert_eq!(told("It made {calls} calls! The prompt has {tokens} tokens.").as_deref(), Some("It made 2 calls!"));
        assert_eq!(told("{calls}次。{tokens}个。").as_deref(), Some("2次。"));
        let known = Moment::from([("tokens", "900".to_string())]);
        assert_eq!(told_in_full("The prompt has {tokens} tokens.", &known).as_deref(), Some("The prompt has 900 tokens."));
        // (Of a moment before any call there is no tool, and that is known.)
        assert_eq!(told_in_full("Now {tool}.", &run.moments[0]).as_deref(), Some("Now –."));
    }
}
