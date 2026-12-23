//! talk.rs: one request that can be talked with. Two futures share this: the worker's (`work`), and
//! one for each thing the person says (`heard`). On a computer each may have a thread; in a browser
//! both run in the page, in turns, since each only waits for a server.

use std::sync::{Arc, Mutex};

use engine::{EngineSpec, Error, Inference, Live, Part, ReactEngine, Stop, Store, Toolbox};

use crate::inbox::{self, Inbox};
use crate::now;
use crate::speaker::{self, Act, Heard, Speaks};
use crate::work::{self, Doing, Work};

/// Something that happened, for the person to see. Only what they said and the reply are kept in the
/// agent's history; the rest is gone with the page.
#[derive(Debug, Clone, PartialEq)]
pub enum Shown {
    Person(String),
    /// Their words are in the inbox, at once. Made by code: no model is asked.
    Acknowledged,
    /// The work was over before they were read: they begin a new request.
    TooLate(String),
    /// The worker has read them: from here on they count.
    Taken(String),
    /// The first words of the speaker's answer, the moment they come.
    FirstWord(String),
    /// The speaker's answer, whole.
    Spoken(Heard),
    /// The speaker was cut off: the words that were said of it.
    CutOff(String),
    /// `talk.say`: the worker's own words, while it works on.
    Told(String),
    /// What the worker says it does in this step: part of the answer it gives anyway.
    Means(String),
    Did(String),
    Reply(String),
    Ended(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub at: i64,
    pub shown: Shown,
}

#[derive(Clone, Default)]
pub struct Talk {
    pub inbox: Inbox,
    pub stop: Stop,
    state: Arc<Mutex<State>>,
}

#[derive(Debug, Clone, Default)]
struct State {
    work: Work,
    lines: Vec<Line>,
}

impl Talk {
    pub fn add(&self, shown: Shown) {
        self.state.lock().unwrap().lines.push(Line { at: now(), shown });
    }

    pub fn lines(&self) -> Vec<Line> {
        self.state.lock().unwrap().lines.clone()
    }

    pub fn work_now(&self) -> Work {
        self.state.lock().unwrap().work.clone()
    }

    pub fn change(&self, change: impl FnOnce(&mut Work)) {
        let mut state = self.state.lock().unwrap();
        let before = state.work.doing.clone();
        change(&mut state.work);
        if state.work.doing != before {
            state.work.since = now();
        }
    }

    pub fn facts(&self) -> String {
        self.work_now().facts(now(), &self.inbox.letters().unread)
    }

    /// The worker: the app's own engine, with the parts that let it be talked with.
    pub async fn work(&self, spec: EngineSpec, model: Arc<dyn Inference>, store: Arc<dyn Store>, tools: Vec<Part>, said: &str) -> Result<String, Error> {
        let mut parts: Vec<Part> = tools.into_iter().map(|part| inbox::heeding(part, self)).collect();
        parts.push(inbox::part(self, store.clone(), &spec.name));
        parts.push(inbox::reply(self));
        let mut engine = self.watched(ReactEngine::new(spec, model, store, &Toolbox::of(parts))?);
        self.change(|work| *work = Work { quest: said.to_string(), doing: Doing::Thinking, began: now(), ..Work::default() });
        let ended = engine.run(said).await;
        // A stop or a failure can leave words nobody read: they begin a new request.
        for words in self.inbox.end() {
            self.add(Shown::TooLate(words));
        }
        match &ended {
            Ok(words) => self.add(Shown::Reply(words.clone())),
            Err(error) => self.add(Shown::Ended(error.to_string())),
        }
        self.change(|work| {
            work.doing = match &ended {
                Ok(_) => Doing::Replied,
                Err(_) if self.stop.is_set() => Doing::Stopped,
                Err(error) => Doing::Failed { why: error.to_string() },
            }
        });
        ended
    }

    /// The engine tells what it does as it goes: that is all `Work` is made from.
    fn watched(&self, mut engine: ReactEngine) -> ReactEngine {
        engine.stop = self.stop.clone();
        let plan: Option<Arc<dyn Live>> = engine.planner.as_ref().and_then(|planner| planner.artifact().context);
        let (spec, format, talk) = (engine.response.spec.clone(), engine.response.format.name().to_string(), self.clone());
        engine.watching(move |what, text| match what {
            "prompt" => talk.change(|work| {
                work.steps += 1;
                work.doing = Doing::Thinking;
                work.plan = plan.as_ref().map(|plan| plan.context()).unwrap_or_default();
            }),
            "the model's words" => {
                let format: &dyn engine::Format = if format == "json" { &engine::Json } else { &engine::Toon };
                // An answer that cannot be read is sent back by the engine: nothing to tell of it.
                let think = spec.parse(format, text).map(|answer| answer.get("think").join(" ")).unwrap_or_default();
                let intention = work::before_the_keys(text).unwrap_or(think);
                talk.add(Shown::Means(intention.clone()));
                talk.change(|work| work.intention = intention);
            }
            "tool" => {
                talk.change(|work| work.did(text));
                talk.add(Shown::Did(inbox::short(text, 120)));
            }
            _ => {}
        })
    }

    /// Words for the worker, with no speaker between: acknowledged at once, read before its next
    /// action. False when the work is over.
    pub fn tell(&self, words: &str) -> bool {
        let is_left = self.inbox.put(words);
        self.add(if is_left { Shown::Acknowledged } else { Shown::TooLate(words.to_string()) });
        is_left
    }

    /// One thing the person says while the worker works. It is in the inbox at once, whatever the
    /// speaker does; the speaker can only save the worker the step of answering. So a slow
    /// speaker, or one that fails, never keeps words from the worker. An answer the person speaks
    /// over counts as given.
    pub async fn heard(&self, speaker: &dyn Speaks, words: &str) -> Result<Heard, Error> {
        let prompt = speaker::prompt(&self.facts(), &self.said(), words);
        self.add(Shown::Person(words.to_string()));
        self.tell(words);
        let mut so_far = String::new();
        let mut cut = CutOff { talk: self, words: String::new(), is_whole: false };
        let answer = speaker
            .speak(&prompt, &mut |more| {
                so_far.push_str(more);
                let Some(heard) = speaker::read(&so_far).filter(|heard| !heard.words.is_empty()) else { return };
                if cut.words.is_empty() {
                    self.settle(heard.act, words);
                    self.add(Shown::FirstWord(heard.words.clone()));
                }
                cut.words = heard.words;
            })
            .await;
        cut.is_whole = true;
        let answer = answer.inspect_err(|_| self.give_back(&so_far, words))?;
        let heard = speaker::read_whole(&answer);
        self.add(Shown::Spoken(heard.clone()));
        Ok(heard)
    }

    /// Done at the answer's first word: nobody waits for the rest of a sentence.
    fn settle(&self, act: Act, words: &str) {
        match act {
            Act::Pass => {}
            Act::Answer => self.inbox.answered(words),
            Act::Stop => {
                self.inbox.answered(words);
                self.stop.now();
            }
        }
    }

    /// The server failed in the middle of an answer: the words are the worker's again.
    fn give_back(&self, so_far: &str, words: &str) {
        let was_answering = speaker::read(so_far).is_some_and(|heard| heard.act == Act::Answer && !heard.words.is_empty());
        if was_answering && !self.inbox.unanswered(words) {
            self.add(Shown::TooLate(words.to_string()));
        }
    }

    /// The talk so far as the speaker reads it.
    fn said(&self) -> Vec<String> {
        let words = |line: &Line| match &line.shown {
            Shown::Person(words) => Some(format!("person: {words}")),
            Shown::Spoken(heard) => Some(format!("you: {}", heard.words)),
            Shown::CutOff(words) => Some(format!("you, interrupted: {words}")),
            Shown::Told(words) => Some(format!("worker: {words}")),
            _ => None,
        };
        let said: Vec<String> = self.lines().iter().filter_map(words).collect();
        said[said.len().saturating_sub(8)..].to_vec()
    }
}

/// Notes what was said when an answer is let go of in the middle (Drop: Java's finally).
struct CutOff<'a> {
    talk: &'a Talk,
    words: String,
    is_whole: bool,
}

impl Drop for CutOff<'_> {
    fn drop(&mut self) {
        if !self.is_whole {
            self.talk.add(Shown::CutOff(std::mem::take(&mut self.words)));
        }
    }
}
