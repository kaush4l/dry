//! react/talk.rs: how an engine asks a model that keeps what it was told, in a session (`inference/session.rs`).
//! All else is as with any model: the same tools with the same rights, the same history, the same goal. Only what
//! is sent is another: the first time the whole prompt, and then what is new.
//!
//! ```text
//!   a request ─► the whole prompt ─► its calls ─► what each gave ─► its calls ─► … ─► words alone: the reply
//!                                                  + what the person said since
//!                                                  + From dry: a skill that opened, a file that is another now
//!
//!   after `renew-at` answers, or once it is so full: "write your goal, with all you will need"
//!        ─► goal.write ─► the old session ends, and a new one is told the whole prompt: the goal, the last calls
//! ```
//!
//! So the prompt does not grow with the work: what is carried over is the goal, as in every other prompt.
//!
//! The session is ended when the goal is reached, and when the person stops the work. Its name stands in the
//! history (`Role::Session`): where the goal still stands, the next request goes on in it, also after the app or
//! the program was ended in the middle; the history says what it had not read yet.

use std::sync::atomic::{AtomicUsize, Ordering};

use super::{Given, ReactEngine, Section, Step};
use crate::Error;
use crate::cycle::fill;
use crate::element::Element;
use crate::element::goal;
use crate::element::history::cut;
use crate::inference::Gave;
use crate::inference::session::{Back, News};
use crate::message::Role;
use crate::response::Answer;
use crate::room::Sent;
use crate::tool::Called;

/// The most letters of one result that such a program hands to its model: a longer one is lost to it. (63,000 were
/// lost and 40,000 arrived, 2026-12-25.)
pub(super) const MOST_OF_A_RESULT: usize = 38_000;

/// What stands before all that the app says.
const FROM: &str = "From dry: ";

pub(super) struct Talk {
    key: String,
    session: Option<String>,
    /// Who it is and what it may use: said once, and the same ever since.
    instructions: String,
    tools: Vec<crate::inference::Offered>,
    /// The first message of the history that it does not know. None: it has not begun.
    knows: Option<usize>,
    /// What stood under # Open when it was told last.
    open: Vec<(String, String)>,
    /// What its calls gave since, with the line that the history has of each.
    gave: Vec<(Back, String)>,
    answers: usize,
    /// How full it is, in percent.
    full: usize,
    /// How many messages there were when it was told to write down what it needs.
    is_told: Option<usize>,
}

impl ReactEngine {
    /// One answer of it, as a step. One that says nothing at all is asked again, as any other.
    pub(super) async fn ask_in_a_session(&mut self) -> Result<Step, Error> {
        let mut failures = 0;
        loop {
            if let Some(before) = &mut self.before {
                self.stop.or_stopped(before()).await.ok_or(Error::ByPerson)??;
            }
            self.catch_up()?;
            if let Err(problem) = self.stop.or_stopped(Box::pin(self.refresh())).await.ok_or(Error::ByPerson)? {
                (self.watch)("flow", &format!("not looked at: {problem}"));
            }
            if self.is_worn() {
                (self.watch)("flow", "the session has grown long → a new one goes on from the goal");
                self.ends_talk();
                // (No name: the next one is none that was there before.)
                self.history.add(Role::Session, "")?;
            }
            let mut talk = match self.talk.take() {
                Some(talk) => talk,
                None => self.begins_talk(),
            };
            let news = self.news(&mut talk).await;
            // (Kept before it is asked: one that is let go of in the middle is ended by its key.)
            let knew = talk.knows;
            talk.open = self.opened();
            talk.knows = Some(self.history.messages.len());
            self.talk = Some(talk);
            let news = news?;
            self.tells(&news, knew.is_none());
            let inference = self.inference.clone();
            let gave = self.stop.or_stopped(inference.goes_on(&news)).await.ok_or(Error::ByPerson)?;
            let gave = gave.inspect_err(|problem| (self.watch)("no answer", &problem.to_string()))?;
            self.tells_took(&gave);
            self.heard_in_talk(&gave)?;
            let Gave { answered, calls, .. } = gave;
            let words = answered.words.trim().to_string();
            let came = calls.iter().map(|call| format!("{} {}", call.name, call.with));
            (self.watch)("the model's words", &Some(words.clone()).into_iter().filter(|words| !words.is_empty()).chain(came).collect::<Vec<_>>().join("\n"));
            if !words.is_empty() || !calls.is_empty() {
                return Ok(self.step_of(&words, calls));
            }
            (self.watch)("unread", "there is no word and no call in it");
            failures += 1;
            if failures > self.retries {
                return Err(Error::Unread(format!("there was no word and no call in its answer, {failures} times running")));
            }
            self.history.add(Role::Engine, fill(&self.cycle.no_tool, &[]))?;
        }
    }

    /// Words with no call are the reply; beside calls they are what it thinks.
    fn step_of(&self, words: &str, calls: Vec<calls::Call>) -> Step {
        if calls.is_empty() {
            let reply = Given { call: calls::Call::default(), name: "reply".to_string(), input: Ok(words.to_string()), with: String::new() };
            let answer = Answer { values: vec![("act".to_string(), vec![reply.written(self.tools.find("reply").as_ref())])] };
            return Step { answer, given: Some(vec![reply]) };
        }
        self.read_beside(words, calls).expect("an answer with calls is one")
    }

    /// Keeps what a call of its gave, to be handed over with the next one.
    pub(super) fn keeps_result(&mut self, given: &Given) {
        let line = self.history.messages.iter().rfind(|message| message.role == Role::Tool).map(|message| message.words.clone()).unwrap_or_default();
        let picture = self.picture.take_if(|_| self.talk.is_some());
        let Some(talk) = &mut self.talk else { return };
        let at = self.history.messages.len() - 1;
        let called = Called::read(&line);
        let has_failed = called.as_ref().is_some_and(Called::has_failed);
        let words = cut(&called.map_or(line.clone(), |called| called.result), MOST_OF_A_RESULT, Some(at));
        talk.gave.push((Back { call: given.call.clone(), words, has_failed, picture }, line));
    }

    /// How a request leaves its session: where the goal still stands it rests, to go on with what is said next; else
    /// it is ended, with every process it began.
    pub(super) fn leaves_talk(&mut self, came: &Result<String, Error>) {
        if came.is_err() || goal::standing(&self.history.messages).is_none() {
            self.ends_talk();
        } else {
            self.talk = None;
        }
    }

    fn ends_talk(&mut self) {
        if let Some(talk) = self.talk.take() {
            self.inference.ends(&talk.key);
        }
    }

    // ── What it is told ────────────────────────────────────────────────

    /// The one that stands in the history, where its goal still does and nothing took its place; else a new one.
    fn begins_talk(&mut self) -> Talk {
        let messages = &self.history.messages;
        let over = goal::cleared(messages);
        let kept = messages.iter().rposition(|message| message.role == Role::Session).filter(|at| over.is_none_or(|over| over < *at) && goal::standing(messages).is_some());
        let named = kept.and_then(|at| messages[at].words.split_once(' ')).filter(|(_, session)| !session.is_empty());
        // (All up to its last answer it knows. An answer that comes after the last session began is that one's.)
        let knows = named.map(|_| messages.iter().rposition(|message| message.role == Role::Model).map_or(0, |at| at + 1));
        let (key, session) = named.map_or_else(|| (self.new_key(), None), |(key, session)| (key.to_string(), Some(session.to_string())));
        self.response.beside = fill(&self.cycle.talks, &[("{reply}", &self.reply_is())]);
        Talk { key, session, instructions: self.instructions.write(), tools: self.tools.offered_whole(), knows, open: Vec::new(), gave: Vec::new(), answers: 0, full: 0, is_told: None }
    }

    fn new_key(&self) -> String {
        static N: AtomicUsize = AtomicUsize::new(0);
        format!("{}-{}-{}", self.name, chrono::Utc::now().timestamp_millis(), N.fetch_add(1, Ordering::Relaxed))
    }

    /// What this agent's reply has to be, where the app has a say in that.
    fn reply_is(&self) -> String {
        let is_plain = |description: &str| description == crate::tool::reply::tool().description;
        self.tools.find("reply").filter(|reply| !is_plain(&reply.description)).map_or(String::new(), |reply| format!("\nThat answer: {}", reply.description))
    }

    /// The whole prompt but for who it is, which goes apart; and what is new for one that goes on.
    async fn news(&mut self, talk: &mut Talk) -> Result<News, Error> {
        let whole = self.whole().await?;
        let gave = std::mem::take(&mut talk.gave);
        let mut news = News { key: talk.key.clone(), session: talk.session.clone(), instructions: talk.instructions.clone(), tools: talk.tools.clone(), whole, ..News::default() };
        let Some(knows) = talk.knows else { return Ok(news) };
        let mut lines: Vec<&str> = gave.iter().map(|(_, line)| line.as_str()).collect();
        let mut tells: Vec<String> = Vec::new();
        for message in &self.history.messages[knows.min(self.history.messages.len())..] {
            match message.role {
                Role::Person => news.said.push(message.words.clone()),
                Role::Engine => tells.push(message.words.clone()),
                // What its own calls gave goes to each of them.
                Role::Tool => match lines.iter().position(|line| *line == message.words) {
                    Some(at) => drop(lines.remove(at)),
                    None if goal::is_reached(message) => {}
                    None => tells.push(cut(&message.words, MOST_OF_A_RESULT / 4, None)),
                },
                Role::Model | Role::Summary | Role::Ended | Role::Session => {}
            }
        }
        tells.extend(newer(&talk.open, &self.opened()));
        // (What was said stands in lines of the person's own.)
        let is_held_back = self.history.messages.last().is_some_and(|message| message.words.starts_with("reply →")) && !self.history.directions().is_empty();
        if self.goal.text.is_some() && (!news.said.is_empty() || is_held_back) {
            tells.push(fill(&self.cycle.direction, &[("{said}", "")]));
        }
        if talk.is_told.is_none() && self.is_long(talk) && self.goal.text.is_some() {
            talk.is_told = Some(self.history.messages.len());
            tells.push(fill(&self.cycle.renew, &[]));
        }
        news.gave = gave.into_iter().map(|(back, _)| back).collect();
        if tells.is_empty() && news.gave.is_empty() && news.said.is_empty() {
            tells.push(fill(&self.cycle.no_tool, &[]));
        }
        news.tells = if tells.is_empty() { String::new() } else { format!("{FROM}{}", tells.join("\n\n")) };
        Ok(news)
    }

    /// The prompt as any model would get it, without who it is. No summary is asked for: the goal is what is
    /// carried over.
    async fn whole(&mut self) -> Result<String, Error> {
        self.loosen();
        let prompt = self.prompt().await;
        self.squeezed(prompt).await?;
        let sections: Vec<Section> = self.sections().into_iter().filter(|section| section.title != self.instructions.title()).collect();
        Ok(super::written_of(&sections))
    }

    /// What stands under # Open but for results: each thing with its title.
    fn opened(&self) -> Vec<(String, String)> {
        self.open.parts(&self.tools)
    }

    /// For whoever looks: how long it is, and what goes out in this call.
    fn tells(&mut self, news: &News, is_whole: bool) {
        let shown = if is_whole { format!("# {}\n{}\n\n{}", self.instructions.title(), news.instructions, news.whole) } else { news.shown() };
        let long = |text: &str| text.chars().count();
        let sent = match is_whole {
            true => self.sent(),
            false => {
                let parts = vec![("What its calls gave".to_string(), news.gave.iter().map(|back| long(&back.words)).sum()), ("The person".to_string(), news.said.iter().map(|said| long(said)).sum()), ("From dry".to_string(), long(&news.tells))];
                let letters: usize = parts.iter().map(|(_, letters)| letters).sum();
                Sent { tokens: crate::room::tokens(letters, crate::room::USUAL), window: self.inference.window(), is_counted: false, parts: parts.into_iter().filter(|(_, letters)| *letters > 0).collect() }
            }
        };
        (self.watch)("size", &serde_json::to_string(&sent).expect("words and numbers are JSON"));
        (self.watch)("prompt", &shown);
        let holds = self.holds();
        (self.watch)("goal", holds.goal.as_deref().unwrap_or_default());
        (self.watch)("open", &holds.open());
    }

    // ── What it answered ───────────────────────────────────────────────

    /// Keeps the name of its session, where that is another; and how long it has gone on.
    fn heard_in_talk(&mut self, gave: &Gave) -> Result<(), Error> {
        let Some(talk) = &mut self.talk else { return Ok(()) };
        talk.answers += 1;
        talk.full = gave.took.as_ref().and_then(|took| took.full()).unwrap_or(0) as usize;
        if gave.session.is_none() || gave.session == talk.session {
            return Ok(());
        }
        let name = |session: &Option<String>| session.as_deref().and_then(|session| session.split(' ').next()).map(str::to_string);
        if talk.session.is_some() && name(&talk.session) != name(&gave.session) {
            (talk.answers, talk.is_told) = (1, None);
        }
        talk.session = gave.session.clone();
        let words = format!("{} {}", talk.key, talk.session.as_deref().unwrap_or_default());
        self.history.add(Role::Session, words)
    }

    fn is_long(&self, talk: &Talk) -> bool {
        talk.answers >= self.cycle.renew_at || talk.full >= self.cycle.renew_full
    }

    /// It is over: it wrote down what it needs, or went on for as long again without that.
    fn is_worn(&self) -> bool {
        let Some(talk) = self.talk.as_ref().filter(|talk| self.is_long(talk)) else { return false };
        let has_written = talk.is_told.is_some_and(|told| goal::standing(&self.history.messages).is_some_and(|(at, _)| at >= told));
        has_written || talk.answers >= self.cycle.renew_at * 2 || talk.full >= (self.cycle.renew_full + 100) / 2
    }
}

/// An engine that is let go of in the middle leaves nothing running.
impl Drop for ReactEngine {
    fn drop(&mut self) {
        self.ends_talk();
    }
}

/// What a result may have, and so what one part of an old one may that is read again.
pub(super) fn bounds(each: Option<usize>) -> Option<usize> {
    Some(each.unwrap_or(MOST_OF_A_RESULT).min(MOST_OF_A_RESULT))
}

/// What is told of what is open now and was not, or is another: whole, or of a long one the lines that are.
fn newer(before: &[(String, String)], now: &[(String, String)]) -> Vec<String> {
    let was = |title: &str| before.iter().find(|(known, _)| known == title).map(|(_, text)| text.as_str());
    now.iter().filter_map(|(title, text)| match was(title) {
        Some(known) if known == text => None,
        Some(known) => Some(changed(title, known, text)),
        None => Some(text.clone()),
    }).collect()
}

/// The lines between what is the same before them and after them.
fn changed(title: &str, before: &str, now: &str) -> String {
    let (old, new): (Vec<&str>, Vec<&str>) = (before.lines().collect(), now.lines().collect());
    let first = old.iter().zip(&new).take_while(|(old, new)| old == new).count();
    let last = old[first..].iter().rev().zip(new[first..].iter().rev()).take_while(|(old, new)| old == new).count();
    let lines = &new[first..new.len() - last];
    match lines.len() * 2 {
        few if few < new.len() && !lines.is_empty() => format!("{title}: other now, from its line {} on, where {} stood before:\n{}", first + 1, count(old.len() - last - first), lines.join("\n")),
        0 => format!("{title}: {} gone from it, after its line {first}", count(old.len() - last - first)),
        _ => now.to_string(),
    }
}

fn count(lines: usize) -> String {
    if lines == 1 { "1 line".to_string() } else { format!("{lines} lines") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn of_what_is_open_only_what_is_another_is_told_and_of_a_long_text_its_lines() {
        let part = |title: &str, text: &str| (title.to_string(), text.to_string());
        let long: Vec<String> = (1..=20).map(|n| n.to_string()).collect();
        let long = long.join("\n");
        let before = [part("a", "## a\nas it was"), part("b", &long), part("gone", "## gone")];
        assert!(newer(&before, &before).is_empty());
        let now = [part("a", "## a\nother"), part("b", &long.replace("\n10\n11\n", "\nten\n")), part("c", "## c")];
        assert_eq!(newer(&before, &now), ["## a\nother", "b: other now, from its line 10 on, where 2 lines stood before:\nten", "## c"]);
        assert_eq!(changed("b", "1\n2\n3", "1\n3"), "b: 1 line gone from it, after its line 1");
    }
}
