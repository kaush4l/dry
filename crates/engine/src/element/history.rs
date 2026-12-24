//! element/history.rs: # History. This engine's messages, the history of actions. Read from the store
//! when the engine is made, written to it as each comes. The message that is the quest is not
//! written twice.
//!
//! The file keeps every word. The prompt has the last messages whole, and of a long one before them
//! only how it begins and ends, so that a long piece of work stays within what the model can read.
//! What a tool wrote is there as an open file, or can be looked at again. Once even that is too much,
//! a summary stands in the prompt for all but the last few (`compact.rs`); and once that is, the last
//! few are shortened too.

use std::sync::Arc;

use crate::Error;
use crate::compact;
use crate::cycle::Request;
use crate::element::Element;
use crate::message::{Message, Role};
use crate::store::Store;
use crate::tool::Called;

pub struct History {
    pub store: Arc<dyn Store>,
    pub engine: String,
    pub messages: Vec<Message>,
    /// How many of the last messages are written whole, and how many characters an older one may have.
    pub whole: usize,
    pub long: usize,
    /// Which message is this request's quest.
    pub quest_at: Option<usize>,
    /// No older message can be summed up and the prompt is still nearly full: only what came after the
    /// model's last answer is whole. The files that answer wrote are open in # Context.
    pub is_tight: bool,
}

impl History {
    pub fn load(store: Arc<dyn Store>, engine: &str, cycle: &Request) -> Result<Self, Error> {
        let messages = store.messages(engine)?;
        Ok(History { store, engine: engine.to_string(), messages, whole: cycle.whole, long: cycle.long, quest_at: None, is_tight: false })
    }

    pub fn add(&mut self, role: Role, words: impl Into<String>) -> Result<(), Error> {
        let message = Message::now(role, words);
        self.store.append(&self.engine, std::slice::from_ref(&message))?;
        self.messages.push(message);
        Ok(())
    }

    /// Reads the store again and gives the messages somebody else has put there: a person may open a
    /// file for an agent while it works. Every message has the same place here and there, which is
    /// what a summary counts by.
    pub fn catch_up(&mut self) -> Result<Vec<Message>, Error> {
        let kept = self.store.messages(&self.engine)?;
        let mut own = self.messages.iter().peekable();
        let others = kept.iter().filter(|message| own.next_if(|mine| mine == message).is_none()).cloned().collect();
        self.messages = kept;
        self.quest_at = self.quest_at.and(self.messages.iter().rposition(|message| message.role == Role::Person));
        Ok(others)
    }

    /// The messages in the prompt before the one at `end`, a line each, without the ones a summary
    /// stands for. A message `is_whole` by its place.
    fn lines(&self, end: usize, is_whole: impl Fn(usize) -> bool) -> Vec<String> {
        let from = compact::last(&self.messages).map_or(0, |(_, covered)| covered);
        let line = |(n, message): (usize, &Message)| {
            let words = in_prompt(message);
            format!("[{}] {}", message.role.word(), if is_whole(n) { words } else { shortened(&words, self.long) })
        };
        let messages = self.messages.iter().enumerate().take(end).skip(from);
        messages.filter(|(_, message)| !matches!(message.role, Role::Summary | Role::Ended)).filter(|(n, _)| Some(*n) != self.quest_at).map(line).collect()
    }

    /// The lines the next summary is to stand for, each no longer than an older one is in the prompt.
    pub fn older(&self, end: usize) -> Vec<String> {
        self.lines(end, |_| false)
    }

    /// How many characters the same messages take in the prompt as it is, where the last ones are whole.
    pub fn taken(&self, end: usize) -> usize {
        self.lines(end, |n| self.is_whole(n)).iter().map(|line| line.chars().count()).sum()
    }

    fn is_whole(&self, n: usize) -> bool {
        let answered = self.messages.iter().rposition(|message| message.role == Role::Model);
        if self.is_tight { answered.is_none_or(|answered| n > answered) } else { n + self.whole >= self.messages.len() }
    }
}

impl Element for History {
    fn title(&self) -> &'static str {
        "History"
    }
    fn hint(&self) -> &'static str {
        "every message before this one, one a line: [role] words"
    }
    fn write(&self) -> String {
        let summary = compact::last(&self.messages).map(|(summary, _)| format!("[{}] {}", summary.role.word(), summary.words));
        let lines: Vec<String> = summary.into_iter().chain(self.lines(self.messages.len(), |n| self.is_whole(n))).collect();
        if lines.is_empty() { "(nothing yet)".into() } else { lines.join("\n") }
    }
}

/// A tool's message without the long text it was given: the model's own message before it has that.
fn in_prompt(message: &Message) -> String {
    let called = (message.role == Role::Tool).then(|| Called::read(&message.words)).flatten();
    called.map_or_else(|| message.words.clone(), |called| called.brief())
}

/// Its first and last characters, when it has more than `long`.
fn shortened(words: &str, long: usize) -> String {
    let length = words.chars().count();
    if length <= long {
        return words.to_string();
    }
    let first: String = words.chars().take(long / 2).collect();
    let last: String = words.chars().skip(length - long / 2).collect();
    format!("{first}\n[… {} characters left out here …]\n{last}", length - long / 2 * 2)
}
