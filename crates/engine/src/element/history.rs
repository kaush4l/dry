//! element/history.rs: what this engine said and did, as the prompt has it. Read from the store when the
//! engine is made, written to it as each message comes. The file keeps every word; in the prompt the history
//! is only calls, and what a call gave is an open thing of its own:
//!
//! ```text
//! # Said before      person: …  you: …          what was said until now, as far as there is room
//! # Open             ## result 12: …            what the last calls gave, where it is more than a line
//! # Done so far      12 terminal.run(python3 brew.py Sencha) → [exit 0], 12 lines: result 12
//! # Now              what the engine has to say of the last answer, for this one prompt
//! ```
//!
//! How many calls: the last ones, as `actions` has it for the model's window, and all that the model has not
//! read yet. Which results: those not read yet, in any case; that of the last command while it failed; then
//! those of the calls that stand, the newest first, in the share that `history` gives them. A call that was
//! made once more shows only what it gave last. What needs the model's own prompt alone (its goal, its skills)
//! is seen there, and has no line.
//!
//! What will be needed of all that leaves is in the goal (`element/goal.rs`); where none is written, a summary
//! stands for it (`compact.rs`). Anything can be read again with `history.read(number)`.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard};

use crate::Error;
use crate::compact;
use crate::cycle::Request;
use crate::element::goal;
use crate::element::skills::{Change, change, closed_for_room};
use crate::format::block;
use crate::message::{Message, Role};
use crate::command::RUN;
use crate::react::{BY_ITSELF, TOLD_SAME, untold};
use crate::room::{Free, USUAL};
use crate::store::Store;
use crate::tool::{Called, Does, Part, Tool, at_once};

/// The words of the reply in an answer that has one.
pub type Replied = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

pub struct History {
    pub store: Arc<dyn Store>,
    pub engine: String,
    pub messages: Vec<Message>,
    /// Its numbers.
    pub cycle: Request,
    pub replied: Replied,
    /// Which message is this request's quest.
    pub quest_at: Option<usize>,
    /// The most characters any result has in the prompt; none while the window is not known.
    pub each: Option<usize>,
    /// The most that all results have which were read already.
    pub read: Option<usize>,
    /// The characters there are for all of it in this prompt; none while the window is not known.
    pub room: Option<usize>,
    /// The same, once it was seen that there is less.
    pub most: Option<usize>,
    /// The most calls that this model is known to follow.
    pub actions: usize,
    /// Characters to a token in this prompt.
    pub per_token: f32,
    /// What the messages say to this, as far as they were read: a prompt is written several times.
    read_back: Mutex<ReadBack>,
}

#[derive(Default)]
struct ReadBack {
    /// Each message as the call it is, where that has a line of its own.
    calls: Vec<Option<Arc<Done>>>,
    /// The results that the model closed.
    closed: BTreeSet<usize>,
    /// After which message the last goal was over.
    cleared: Option<usize>,
}

/// A call that has a line of its own: read once, since a result may be long, and is looked at often.
struct Done {
    at: usize,
    called: Called,
    /// What it gave, without what the model was told of it: how much of the result that is, and its characters.
    came: usize,
    size: usize,
    is_long: bool,
    /// Whether what it did is still to be mended.
    is_wrong: bool,
    /// Its line while what it gave stands under # Open, and while it does not.
    lines: [String; 2],
}

impl Done {
    fn of(at: usize, called: Called) -> Self {
        let came = untold(&called.result);
        let size = came.chars().count();
        let is_long = size > IN_LINE && one_line(came).chars().count() > IN_LINE;
        let lines = [true, false].map(|is_open| line(at, &called, came.len(), is_long, is_open));
        Done { at, came: came.len(), size, is_long, is_wrong: went_wrong(&called, came), lines, called }
    }

    fn line(&self, is_open: bool, most: usize) -> String {
        shortened(&self.lines[usize::from(!is_open)], most.max(LEAST))
    }
}

/// What stands in the prompt of all that was said and done.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Shown {
    pub said: Vec<String>,
    /// Each with the place of its message.
    pub calls: Vec<(usize, String)>,
    /// What they gave, the oldest first: which call it was, its title and its text.
    pub results: Vec<(usize, String)>,
    /// How many calls have left.
    pub left: usize,
    /// How many leave with the next one, that came after the goal was last written.
    pub leaving: usize,
}

impl Shown {
    pub fn size(&self) -> usize {
        let calls = self.calls.iter().map(|(_, line)| line);
        let results = self.results.iter().map(|(_, text)| text);
        self.said.iter().chain(calls).chain(results).map(|text| text.chars().count() + 2).sum()
    }
}

/// The most characters of a result that stands in its call's line, and of what is told there of a longer one.
const IN_LINE: usize = 160;
/// Nothing that was said is worth less room than this.
const SHORTEST: usize = 80;
/// What a title and the marks round a result take.
const TITLE: usize = 120;

impl History {
    pub fn load(store: Arc<dyn Store>, engine: &str, cycle: &Request, replied: Replied) -> Result<Self, Error> {
        let messages = store.messages(engine)?;
        Ok(History { store, engine: engine.to_string(), messages, cycle: cycle.clone(), replied, quest_at: None, each: None, read: None, room: None, most: None, actions: cycle.actions.at(None), per_token: USUAL, read_back: Mutex::default() })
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
        *self.read_back.lock().unwrap() = ReadBack::default();
        Ok(others)
    }

    /// What the person said since the request began, that the goal was not looked at for yet.
    pub fn directions(&self) -> Vec<usize> {
        let Some(quest) = self.quest_at else { return Vec::new() };
        let from = goal::looked_at(&self.messages).map_or(quest, |at| at.max(quest)) + 1;
        (from..self.messages.len()).filter(|at| self.messages[*at].role == Role::Person).collect()
    }

    /// An answer that ended its request: nothing came after it that it still had to read.
    fn is_reply(&self, at: usize) -> bool {
        let next = self.messages[at + 1..].iter().find(|message| message.role != Role::Tool);
        self.messages[at].role == Role::Model && self.messages[at].words.contains("reply(") && next.is_none_or(|next| matches!(next.role, Role::Ended | Role::Session | Role::Person))
    }

    /// What the person said and what was replied to them.
    fn is_said(&self, at: usize) -> bool {
        self.messages[at].role == Role::Person || self.is_reply(at)
    }

    /// From which message on they may stand in the prompt at all: what a summary stands for does not.
    fn since(&self) -> usize {
        compact::last(&self.messages).map_or(0, |(_, covered)| covered)
    }

    /// From which message on what was done may stand there: what was done for a goal that is reached is over.
    fn done_since(&self) -> usize {
        self.read_back().cleared.map_or(0, |at| at + 1).max(self.since())
    }

    /// Every message read, those that came since it was last asked too.
    fn read_back(&self) -> MutexGuard<'_, ReadBack> {
        let mut read = self.read_back.lock().unwrap();
        for at in read.calls.len()..self.messages.len() {
            let message = &self.messages[at];
            match change(message) {
                Some(Change::Closed(names)) => read.closed.extend(names.iter().filter_map(|name| result_of(name))),
                Some(Change::ClosedAll) => read.cleared = Some(at),
                _ => {}
            }
            let called = (message.role == Role::Tool).then(|| Called::read(&message.words)).flatten();
            // What only sees to the prompt is seen there; of these a line tells what went wrong.
            let is_seen = |called: &Called| ["goal.", "skills.", "files.close"].iter().any(|name| called.name.starts_with(name)) && !called.has_failed();
            read.calls.push(called.filter(|called| !is_seen(called) && called.name != "reply").map(|called| Arc::new(Done::of(at, called))));
        }
        read
    }

    /// Everything after this one the model has not read yet.
    fn answered(&self) -> Option<usize> {
        self.messages.iter().rposition(|message| message.role == Role::Model)
    }

    fn is_unread(&self, at: usize) -> bool {
        self.answered().is_some_and(|answered| at > answered)
    }

    // ── What was said ──────────────────────────────────────────────────

    /// `person: …` or `you: …`; none for the quest, which stands under # Asked.
    fn said(&self, at: usize) -> Option<String> {
        let words = &self.messages[at].words;
        match self.messages[at].role {
            Role::Person if Some(at) != self.quest_at && !self.directions().contains(&at) => Some(format!("person: {words}")),
            Role::Model => Some(format!("you: {}", (self.replied)(words).unwrap_or_else(|| words.clone()))),
            _ => None,
        }
    }

    /// The last of it that stands in so many characters.
    fn talk(&self, room: usize) -> Vec<String> {
        let mut left = room;
        let mut talk = Vec::new();
        let said = (self.since()..self.messages.len()).rev().filter(|at| self.is_said(*at)).filter_map(|at| Some((at, self.said(at)?)));
        for (n, (at, words)) in said.enumerate() {
            let long = words.chars().count();
            if left < SHORTEST.min(long) {
                break;
            }
            let whole = if n < self.cycle.whole { usize::MAX } else { self.cycle.long };
            let words = cut(&words, whole.min(self.each.unwrap_or(usize::MAX)).min(left), Some(at));
            left = left.saturating_sub(words.chars().count() + 1);
            talk.push(words);
        }
        let summary = compact::last(&self.messages).map(|(summary, _)| cut(&summary.words, room.max(SHORTEST), None));
        summary.into_iter().chain(talk.into_iter().rev()).collect()
    }

    // ── What was done ──────────────────────────────────────────────────

    /// The calls of this goal that have a line, the oldest first.
    fn done(&self) -> Vec<Arc<Done>> {
        let since = self.done_since();
        self.read_back().calls[since.min(self.messages.len())..].iter().flatten().cloned().collect()
    }

    /// What stands in the prompt of all of it, in the room there is.
    pub fn shown(&self) -> Shown {
        let room = self.most.unwrap_or(usize::MAX).min(self.room.unwrap_or(usize::MAX));
        let done = self.done();
        let unread = done.iter().filter(|done| self.is_unread(done.at)).count();
        let stands = &done[done.len() - unread.max(self.actions).min(done.len())..];
        let mut left = room;
        let open = self.results(&done, stands, room, &mut left);
        // (Titles and marks were counted with each.)
        let is_open = |at: usize| open.iter().any(|(one, _)| *one == at);
        let each = evenly(&stands.iter().map(|done| done.line(is_open(done.at), self.cycle.short).chars().count() + 1).collect::<Vec<_>>(), room / 3).max(LEAST);
        let calls: Vec<(usize, String)> = stands.iter().map(|done| (done.at, done.line(is_open(done.at), self.cycle.short.min(each)))).collect();
        let written = goal::standing(&self.messages).map_or(0, |(at, _)| at);
        let is_leaving = stands.len() >= self.actions && stands.first().is_some_and(|first| first.at > written && !self.is_unread(first.at));
        Shown { said: self.talk(left), left: done.len() - stands.len(), leaving: usize::from(is_leaving), calls, results: open }
    }

    /// The results that stand open, and what they leave of the room.
    fn results(&self, done: &[Arc<Done>], stands: &[Arc<Done>], room: usize, left: &mut usize) -> Vec<(usize, String)> {
        let lines: usize = stands.iter().map(|done| done.line(false, self.cycle.short).chars().count() + 1).sum();
        *left = room.saturating_sub(lines.min(room / 3));
        let closed = self.read_back().closed.clone();
        let failed = done.iter().rfind(|done| done.called.name == RUN).filter(|done| done.is_wrong);
        let is_last = |one: &Arc<Done>| !done.iter().any(|later| later.at > one.at && (&later.called.name, &later.called.input) == (&one.called.name, &one.called.input));
        let mut open: Vec<&Arc<Done>> = failed.into_iter().filter(|failed| !stands.iter().any(|done| done.at == failed.at)).chain(stands).filter(|done| done.is_long && !closed.contains(&done.at) && is_last(done)).collect();
        open.sort_by_key(|done| (std::cmp::Reverse(self.is_unread(done.at)), failed.is_none_or(|failed| failed.at != done.at), std::cmp::Reverse(done.at)));
        let sizes: Vec<usize> = open.iter().filter(|done| self.is_unread(done.at)).map(|done| self.size(done)).collect();
        // What was said keeps a little for itself, and those not read yet share the rest: the short ones stay whole.
        let share = evenly(&sizes, left.saturating_sub(SHORTEST));
        let mut read = self.read.unwrap_or(usize::MAX).min(*left / 2);
        let mut results = Vec::new();
        for one in open {
            let (is_unread, size) = (self.is_unread(one.at), self.size(one));
            let most = if is_unread { size.min(share) } else { size };
            if !is_unread && most > read.min(*left) {
                continue;
            }
            *left = left.saturating_sub(most);
            read = if is_unread { read } else { read - most };
            results.push((one.at, self.result(one, most.saturating_sub(TITLE))));
        }
        results.sort_by_key(|(at, _)| *at);
        results
    }

    fn size(&self, done: &Done) -> usize {
        done.size.min(self.each.unwrap_or(usize::MAX)) + TITLE
    }

    fn result(&self, done: &Done, most: usize) -> String {
        let text = cut(done.called.result[..done.came].trim_end(), most, Some(done.at));
        // One that has a title in it would read as a part of the prompt.
        let text = if text.lines().any(|line| line.starts_with('#')) { block::write(&text) } else { text };
        format!("## result {}: {}({})\n{}", done.at, done.called.name, shortened(&one_line(&block::brief(&done.called.input)), IN_LINE / 2), text)
    }

    /// What the engine has to say of the last answer: why it could not be read, or was sent back.
    pub fn told(&self) -> Vec<String> {
        let Some(answered) = self.answered() else { return Vec::new() };
        let after = &self.messages[answered + 1..];
        let is_told = |message: &&Message| message.role == Role::Engine || message.role == Role::Tool && (Called::read(&message.words).is_none() || moved_nothing(message));
        let mut told: Vec<String> = after.iter().filter(is_told).map(|message| message.words.clone()).collect();
        // One that was sent back whole stands beside it, as far as it says what was meant.
        if after.first().is_some_and(|message| message.role == Role::Engine) {
            told.push(format!("You wrote: {}", cut(self.messages[answered].words.trim(), self.cycle.short, None)));
        }
        told
    }

    /// The skills that the last answer opened, or a call of its.
    pub fn opened(&self) -> Vec<String> {
        let after = self.answered().map_or(self.messages.len(), |at| at + 1);
        self.messages[after..].iter().filter_map(change).flat_map(|change| if let Change::Opened(names) = change { names } else { Vec::new() }).collect()
    }

    /// What the engine closed for the calls of the last answer.
    pub fn made_room(&self) -> Vec<String> {
        let after = self.answered().map_or(self.messages.len(), |at| at + 1);
        self.messages[after..].iter().flat_map(closed_for_room).collect()
    }

    /// Whether a call of the last answer did something that is to be read.
    pub fn has_done(&self) -> bool {
        self.done().last().is_some_and(|done| self.is_unread(done.at))
    }

    // ── For a summary, where no goal stands for what left ──────────────

    /// The messages from the last summary up to `end` that no goal carries: what was said, and what was
    /// done for a goal that is not over.
    fn carried(&self, end: usize) -> Vec<(usize, String)> {
        let from = self.done_since();
        let words = |at: usize| match self.messages[at].role {
            Role::Tool => Called::read(&self.messages[at].words).filter(|called| !called.name.starts_with(goal::GOAL)).map(|called| called.brief()),
            _ if self.is_said(at) => self.said(at),
            _ => None,
        };
        (self.since()..end).filter(|at| *at >= from || self.is_said(*at)).filter_map(|at| Some((at, cut(&words(at)?, self.cycle.long, Some(at))))).collect()
    }

    /// The lines the next summary is to stand for.
    pub fn older(&self, end: usize) -> Vec<String> {
        self.carried(end).into_iter().map(|(_, line)| line).collect()
    }

    /// Where the last message is that has left, and how many characters all have that stand nowhere in the
    /// prompt: what a summary is for. None when nothing has left.
    pub fn left(&self) -> Option<(usize, usize)> {
        let shown = self.shown();
        let (calls, talk) = (shown.calls.first().map(|(at, _)| *at), shown.said.len());
        // (The summary is one of those.)
        let talk = talk - usize::from(compact::last(&self.messages).is_some());
        let said: Vec<usize> = (self.since()..self.messages.len()).filter(|at| self.is_said(*at) && self.said(*at).is_some()).collect();
        let stands = &said[said.len() - talk.min(said.len())..];
        let mut left = self.carried(self.messages.len());
        left.retain(|(at, _)| if self.is_said(*at) { !stands.contains(at) } else { calls.is_none_or(|first| *at < first) });
        Some((left.last()?.0, left.iter().map(|(_, line)| line.chars().count() + 1).sum()))
    }

    /// Whether the next call takes the place of one that stands there now, or did already.
    pub fn is_full(&self) -> bool {
        self.done().len() >= self.actions
    }

    /// `history.read(number)`: a message whole, in parts that each fit.
    pub fn tool(&self, free: &Free) -> Part {
        let (store, engine, free) = (self.store.clone(), self.engine.clone(), free.clone());
        let call = at_once(move |input| {
            let numbers: Vec<usize> = input.split(',').filter_map(|part| part.trim().parse().ok()).collect();
            let (at, part) = match numbers.as_slice() {
                [at] => (*at, 1),
                [at, part] if *part > 0 => (*at, *part),
                _ => return Err("give its number: history.read(12), or history.read(12, 2) for its second part".to_string()),
            };
            let messages = store.messages(&engine).map_err(|problem| problem.to_string())?;
            let words = &messages.get(at).ok_or_else(|| format!("there is no message {at}: the last is {}", messages.len().saturating_sub(1)))?.words;
            let long = free.each();
            let parts = words.chars().count().div_ceil(long).max(1);
            let read: String = words.chars().skip((part - 1).saturating_mul(long)).take(long).collect();
            match part {
                _ if part > parts => Err(format!("{at} has {parts} parts")),
                _ if parts == 1 => Ok(read),
                _ => Ok(format!("part {part} of {parts}:\n{read}")),
            }
        });
        let description = "what call 12 gave, whole: history.read(12); its second part: history.read(12, 2).";
        Part::Tool(Tool::new("history.read", description, &["number: number", "part?: number"], call).that(Does::Tidies))
    }
}

/// The least a call's line has.
const LEAST: usize = 40;

/// What a call says of itself, and what it gave: `terminal.run(ls) → a.py · b.py · [exit 0]`, or how much that is.
/// `is_open`: all of it stands under # Open.
fn line(at: usize, Called { name, input, result }: &Called, came: usize, is_long: bool, is_open: bool) -> String {
    let (came, told) = result.split_at(came);
    let came = came.trim();
    let gave = if is_long {
        let last = came.lines().last().filter(|line| line.starts_with('[')).unwrap_or(came.lines().next().unwrap_or_default());
        let place = if is_open { format!(": result {at}") } else { ", no longer here".to_string() };
        let lines = came.lines().count();
        let lines = if lines == 1 { String::new() } else { format!(", {lines} lines") };
        format!("{}{lines}{place}", shortened(last, IN_LINE / 2))
    } else {
        one_line(came)
    };
    let told = if told == BY_ITSELF { String::new() } else { one_line(told) };
    let call = shortened(&one_line(&block::brief(input)), IN_LINE);
    format!("{at} {name}({call}) → {gave}{}{told}", if told.is_empty() { "" } else { " " })
}

/// Whether what it did is still to be mended: it could not be done, or a command ended with an error.
fn went_wrong(called: &Called, came: &str) -> bool {
    called.has_failed() || came.trim_end().lines().last().is_some_and(|line| line.starts_with("[exit ") && line != "[exit 0]" || line.starts_with("[stopped"))
}

/// Whether it is a call that has no line, since what it does is seen in the prompt, and did nothing there: a skill
/// opened that is open. Untold, the next prompt is the same as the last, and so is the answer to it.
fn moved_nothing(message: &Message) -> bool {
    let named = |artifact: &str| Called::done_in(message, artifact);
    let is_repeated = |called: Called| called.result.contains(TOLD_SAME);
    named("skills").is_some() && matches!(change(message), Some(Change::Opened(names) | Change::Closed(names)) if names.is_empty()) || named("goal").is_some_and(is_repeated)
}

/// Which call a result is of, by its name as # Open has it: `result 12`.
pub fn result_of(name: &str) -> Option<usize> {
    name.strip_prefix("result")?.trim().parse().ok()
}

/// All its lines on one, with a point between.
fn one_line(text: &str) -> String {
    text.lines().map(str::trim).filter(|line| !line.is_empty()).collect::<Vec<_>>().join(" · ")
}

/// Its first characters.
fn shortened(text: &str, most: usize) -> String {
    if text.chars().count() <= most { text.to_string() } else { text.chars().take(most.saturating_sub(1)).chain(['…']).collect() }
}

/// The most each of these may have so that all together have no more than `most`: the short ones stay whole.
fn evenly(sizes: &[usize], most: usize) -> usize {
    let mut ordered = sizes.to_vec();
    ordered.sort_unstable();
    let mut left = most;
    for (n, size) in ordered.iter().enumerate() {
        let share = left / (ordered.len() - n);
        if *size > share {
            return share;
        }
        left -= size;
    }
    usize::MAX
}

/// Its first and last characters, with what is said between them no more than `most`. `at`: which message
/// it is, for one that can be read on.
pub fn cut(words: &str, most: usize, at: Option<usize>) -> String {
    let length = words.chars().count();
    if length <= most {
        return words.to_string();
    }
    let rest = at.map_or(String::new(), |at| format!("; history.read({at}) has them"));
    let told = |left_out: usize| format!("\n[… {left_out} characters left out here{rest} …]\n");
    let half = most.saturating_sub(told(length).chars().count()) / 2;
    if half < 20 {
        return words.chars().take(most.saturating_sub(1)).chain(['…']).take(most).collect();
    }
    // By where they begin and end: the text may be very long.
    let first = words.char_indices().nth(half).map_or(words, |(at, _)| &words[..at]);
    let last = words.char_indices().nth_back(half - 1).map_or(words, |(at, _)| &words[at..]);
    format!("{first}{}{last}", told(length - half * 2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_short_stays_whole_and_the_long_ones_share_what_is_left() {
        assert_eq!(evenly(&[10, 20, 30], 60), usize::MAX);
        assert_eq!(evenly(&[10, 200, 300], 110), 50);
        assert_eq!(evenly(&[], 0), usize::MAX);
    }

    #[test]
    fn what_is_cut_has_no_more_characters_than_it_may_with_what_is_said_of_that() {
        let words = "word ".repeat(500);
        for most in [0, 1, 30, 90, 200, 2_000] {
            let shown = cut(&words, most, Some(7));
            assert!(shown.chars().count() <= most && (most < 200 || shown.contains("history.read(7) has them")), "{most}: {shown}");
        }
        assert_eq!(cut(&words, 2_500, None), words);
    }
}
