//! trace.rs: what passes while one works, and would be gone after it: each prompt's length, what it waited
//! for, the last one whole, and what became of the files. For whoever wants to know how it went: no model is
//! told of it, and no rule goes by it.
//!
//! ```text
//!   the engine tells what goes by ─► Keeps, in memory ─► traces/shop-1.3.2, beside the quest's own record:
//!                                                         once a minute at the most, and when the turn is over
//! ```
//!
//! It is a record of its own, so that a long text makes no page read a quest anew. It goes with its quest
//! (`super::forget`). No model's key is in it, and of a file whose name begins with a dot (`.env`) only that it
//! changed. What cannot be kept is left out: the work goes on.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use engine::inference::key::Key;
use engine::inference::took::Took;
use engine::message::seconds_between;
use engine::{Error, Kind, Record, Sent, Store, read};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::now;
use crate::values;

/// The seconds between two writes while the turn goes on.
const EACH: u32 = 60;
/// What is kept of one turn, beside its messages.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trace {
    /// Each prompt that was sent, the first one first.
    #[serde(default)]
    pub prompts: Vec<Prompt>,
    /// The last of them as it was sent, to the letter.
    #[serde(default)]
    pub last: String,
    /// The files that were other when the turn was over; none: it was not looked at, or not over.
    #[serde(default)]
    pub changed: Option<Vec<Changed>>,
    /// The checklist of its phases, of one from when work went in those. Read, and shown nowhere.
    #[serde(default, skip_serializing)]
    pub checked: serde::de::IgnoredAny,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Prompt {
    pub at: String,
    /// It asked for a summary of what no longer fitted.
    #[serde(default)]
    pub is_summary: bool,
    pub sent: Sent,
    /// The seconds until its server took it up, and from then until the answer was there; none: that never came.
    #[serde(default)]
    pub waited: u32,
    #[serde(default)]
    pub answered: Option<u32>,
    /// What its answer took, as whoever gave it says; none of one from before there was this.
    #[serde(default)]
    pub took: Option<Took>,
    /// Why there was no answer, or none that could be read.
    #[serde(default)]
    pub failed: Option<String>,
}

/// One file that is other than it was.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Changed {
    pub file: String,
    /// How many bytes it had, and has; none: it was not there, or is gone.
    pub was: Option<u64>,
    pub is: Option<u64>,
    /// The lines that are other, with a few around them, and the number of the first; none where it is no text, too
    /// long, or not shown.
    #[serde(default)]
    pub lines: Option<Lines>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lines {
    pub from: usize,
    pub before: String,
    pub after: String,
}

/// As the store keeps it.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Kept {
    name: String,
    trace: String,
}

pub(crate) const KIND: Kind = Kept::KIND;

impl Record for Kept {
    const KIND: Kind = Kind::many("traces").with_text("trace");
}

/// What was kept of this turn, by its chat; none of one from before there was this.
pub fn trace(store: &Arc<dyn Store>, chat: &str) -> Result<Option<Trace>, Error> {
    if store.record(KIND, chat)?.is_none() {
        return Ok(None);
    }
    let kept: Kept = read(store.as_ref(), chat)?;
    serde_json::from_str(&kept.trace).map(Some).map_err(|problem| Error::file(chat, format!("its trace cannot be read: {problem}")))
}

/// Keeps it as that of this turn, in the place of what was kept.
pub fn put(store: &Arc<dyn Store>, chat: &str, trace: &Trace) -> Result<(), Error> {
    let text = serde_json::to_string(trace).map_err(|problem| Error::file(chat, problem.to_string()))?;
    store.write(KIND, chat, &values(&[("trace", &text)])).map(|_| ())
}

pub(crate) fn forget(store: &Arc<dyn Store>, chat: &str) -> Result<(), Error> {
    store.remove(KIND, chat)
}

// ── While it goes on ─────────────────────────────────────────────────────

/// Holds the trace of one turn until it is over. Every clone is the same one.
#[derive(Clone)]
pub(crate) struct Keeps(Arc<Mutex<Held>>);

struct Held {
    store: Arc<dyn Store>,
    chat: String,
    keys: Vec<Key>,
    trace: Trace,
    /// How long the next prompt is, told just before it.
    sent: Sent,
    /// When the server took the last one up.
    began: Option<String>,
    wrote: String,
}

impl Keeps {
    pub fn of(store: &Arc<dyn Store>, chat: &str, keys: Vec<Key>) -> Keeps {
        Keeps(Arc::new(Mutex::new(Held { store: store.clone(), chat: chat.to_string(), keys, trace: Trace::default(), sent: Sent::default(), began: None, wrote: now() })))
    }

    /// The same for one whose chat goes on over many turns: what was kept of those before stays.
    pub fn going_on(store: &Arc<dyn Store>, chat: &str, keys: Vec<Key>) -> Keeps {
        let keeps = Keeps::of(store, chat, keys);
        keeps.held().trace = trace(store, chat).ok().flatten().unwrap_or_default();
        keeps
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What the engine tells of itself, as it tells it.
    pub fn sees(&self, what: &str, text: &str) {
        let held = &mut *self.held();
        match what {
            "size" => held.sent = serde_json::from_str(text).unwrap_or_default(),
            "prompt" => held.asked(text, false),
            "summing up" => {
                held.sent = Sent { parts: vec![("Summary".to_string(), text.chars().count())], ..Sent::default() };
                held.asked(text, true);
            }
            "took" => {
                let took = serde_json::from_str(text).ok();
                held.trace.prompts.last_mut().into_iter().for_each(|prompt| prompt.took = took.clone());
            }
            "the model's words" | "summed up" => held.came(None),
            "unread" | "no answer" => held.came(Some(text)),
            _ => {}
        }
    }

    /// It waits in its server's line, or is answered from now on.
    pub fn waits(&self, is_waiting: bool) {
        let held = &mut *self.held();
        if let Some(prompt) = held.trace.prompts.last_mut().filter(|prompt| !is_waiting && prompt.answered.is_none()) {
            let began = now();
            prompt.waited = seconds_between(&prompt.at, &began).unwrap_or(0);
            held.began = Some(began);
        }
    }

    /// The turn is over.
    pub fn is_over(&self, changed: Option<Vec<Changed>>) {
        let held = &mut *self.held();
        held.trace.changed = changed;
        held.write();
    }
}

impl Held {
    fn asked(&mut self, text: &str, is_summary: bool) {
        self.trace.prompts.push(Prompt { at: now(), is_summary, sent: std::mem::take(&mut self.sent), ..Prompt::default() });
        self.began = None;
        self.trace.last = text.to_string();
        if seconds_between(&self.wrote, &now()).unwrap_or(0) >= EACH {
            self.write();
        }
    }

    fn came(&mut self, failed: Option<&str>) {
        let Some(prompt) = self.trace.prompts.last_mut() else { return };
        // (An answer that cannot be read did come.)
        prompt.answered = prompt.answered.or_else(|| seconds_between(self.began.as_ref().unwrap_or(&prompt.at), &now()));
        prompt.failed = failed.map(str::to_string);
    }

    /// (What cannot be kept, on a full disk say, is not kept: it is no reason to end the work.)
    fn write(&mut self) {
        self.wrote = now();
        if let Ok(mut trace) = serde_json::to_value(&self.trace) {
            hide(&mut trace, &self.keys);
            let _ = self.store.write(KIND, &self.chat, &values(&[("trace", &trace.to_string())]));
        }
    }
}

/// Takes the keys out of every text in it. (Not out of the JSON itself: a key may be as short as `1`.)
fn hide(value: &mut Value, keys: &[Key]) {
    match value {
        Value::String(text) => keys.iter().for_each(|key| *text = key.hidden_in(text)),
        Value::Array(values) => values.iter_mut().for_each(|value| hide(value, keys)),
        Value::Object(values) => values.values_mut().for_each(|value| hide(value, keys)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::on_every_place;

    #[test]
    fn it_is_written_once_a_turn_and_no_key_is_in_it() {
        on_every_place(|store| {
            let keeps = Keeps::of(store, "shop-1.1.1", vec![Key::of("sk-secret").unwrap(), Key::of("0").unwrap(), Key::default()]);
            let sent = Sent { tokens: 1200, window: Some(8000), is_counted: true, parts: vec![("Role".into(), 40)] };
            for prompt in ["one", "two", "the key is sk-secret"] {
                keeps.sees("size", &serde_json::to_string(&sent).unwrap());
                keeps.sees("prompt", prompt);
                keeps.waits(true);
                keeps.waits(false);
                if prompt == "two" {
                    keeps.sees("the model's words", "?");
                    keeps.sees("unread", "missing key act, not sk-secret");
                }
            }
            keeps.sees("no answer", "it does not run");
            assert_eq!(trace(store, "shop-1.1.1").unwrap(), None, "nothing is written while a minute is not over");
            keeps.is_over(Some(Vec::new()));
            let kept = trace(store, "shop-1.1.1").unwrap().unwrap();
            assert_eq!((kept.last.as_str(), kept.prompts.len(), &kept.prompts[0].sent), ("the key is [the key]", 3, &sent));
            let failed: Vec<Option<&str>> = kept.prompts.iter().map(|prompt| prompt.failed.as_deref()).collect();
            assert_eq!(failed, [None, Some("missing key act, not [the key]"), Some("it does not run")]);
            forget(store, "shop-1.1.1").unwrap();
            assert_eq!(trace(store, "shop-1.1.1").unwrap(), None);
        });
    }
}
