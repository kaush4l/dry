//! inbox.rs: what the person said while a request runs. It is one of the app's parts, as a tool is:
//! an agent has it when its file says `tools: …, talk`. The engine needs no change, because it already
//!
//! - awaits every part's `refresh` before it writes a prompt: there the new words are taken in;
//! - writes what a part says of itself into # Context: there the model reads them;
//! - lets the app have a `reply` of its own: it is refused while something is unread.
//!
//! ```text
//!  put ─► unread ─► read (in every prompt until the request ends)
//!            │ └─ answered by the speaker: nothing waits for it, but it is still read, so a
//!            │    correction the speaker took for a question is not lost
//!            ├─ a tool is about to run: it is not run, the model reads first
//!            └─ a reply is about to end the request: it is held, the model reads first
//!  closed by the reply ─► put gives the words back: they begin a new request
//! ```

use std::sync::{Arc, Mutex};

use engine::inference::Asked;
use engine::tool::at_once;
use engine::{Artifact, Live, Message, Part, Role, Store, Tool};

use crate::talk::{Shown, Talk};
use crate::work::Doing;

/// What a tool, or a reply, gives back while something the person said is unread.
pub const UNREAD: &str = "not done: the person has just said something. Read it under talk in # Context, then decide what to do next";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Letters {
    pub unread: Vec<String>,
    /// The speaker answered these before the worker read them. They hold nothing up.
    pub answered: Vec<String>,
    pub read: Vec<String>,
    /// The request was answered: nobody reads any more.
    pub is_closed: bool,
}

/// One request's. Cloned, it is the same one (Arc: Java's plain object reference).
#[derive(Clone, Default)]
pub struct Inbox(Arc<Mutex<Letters>>);

impl Inbox {
    /// Leaves words for the worker. False when the request is over: they begin a new one.
    pub fn put(&self, words: &str) -> bool {
        let mut letters = self.0.lock().unwrap();
        if letters.is_closed {
            return false;
        }
        letters.unread.push(words.to_string());
        true
    }

    /// The speaker answers these words: no action and no reply waits for them any more. Nothing
    /// changes when the worker has read them already.
    pub fn answered(&self, words: &str) {
        let letters = &mut *self.0.lock().unwrap();
        move_last(words, &mut letters.unread, &mut letters.answered);
    }

    /// The answer broke off: they wait for the worker again. False when the request is over.
    pub fn unanswered(&self, words: &str) -> bool {
        let letters = &mut *self.0.lock().unwrap();
        move_last(words, &mut letters.answered, &mut letters.unread);
        !letters.is_closed
    }

    /// What is new, now read.
    pub fn take(&self) -> Vec<String> {
        let mut letters = self.0.lock().unwrap();
        let (answered, unread) = (std::mem::take(&mut letters.answered), std::mem::take(&mut letters.unread));
        letters.read.extend(answered.iter().map(|words| format!("{words} (answered for you: say nothing to it, but do it if it asks for a change)")));
        letters.read.extend(unread.iter().cloned());
        [answered, unread].concat()
    }

    pub fn has_unread(&self) -> bool {
        !self.0.lock().unwrap().unread.is_empty()
    }

    /// Ends it, unless something is unread. One lock for the look and the end, so no word falls
    /// between them.
    pub fn close(&self) -> bool {
        let mut letters = self.0.lock().unwrap();
        letters.is_closed = letters.unread.is_empty();
        letters.is_closed
    }

    /// Ends it whatever is unread, as when the work failed or was stopped: gives those words back, so
    /// that they can begin a new request.
    pub fn end(&self) -> Vec<String> {
        let mut letters = self.0.lock().unwrap();
        letters.is_closed = true;
        std::mem::take(&mut letters.unread)
    }

    pub fn letters(&self) -> Letters {
        self.0.lock().unwrap().clone()
    }
}

fn move_last(words: &str, from: &mut Vec<String>, to: &mut Vec<String>) {
    if let Some(at) = from.iter().rposition(|one| one == words) {
        to.push(from.remove(at));
    }
}

/// What # Context says of the talk, and where new words are taken in.
struct Reads {
    talk: Talk,
    store: Arc<dyn Store>,
    agent: String,
}

impl Live for Reads {
    fn context(&self) -> String {
        let read = self.talk.inbox.letters().read;
        if read.is_empty() {
            return String::new();
        }
        let lines: Vec<String> = read.iter().map(|words| format!("- {words}")).collect();
        format!("The person said this after you began, the newest last. It counts as much as # Quest, and the newest wins where they differ:\n{}", lines.join("\n"))
    }

    fn refresh(&self) -> Asked<'static, Result<(), String>> {
        let new = self.talk.inbox.take();
        let messages: Vec<Message> = new.iter().map(|words| Message::now(Role::Person, words)).collect();
        // Kept at once, so the next request has it in its history; this one has it in # Context.
        let kept = if messages.is_empty() { Ok(()) } else { self.store.append(&self.agent, &messages).map_err(|error| error.to_string()) };
        for words in new {
            self.talk.add(Shown::Taken(words));
        }
        Box::pin(async move { kept })
    }
}

/// The part named `talk`: the words read so far, and `talk.say`, which shows words and goes on.
pub fn part(talk: &Talk, store: Arc<dyn Store>, agent: &str) -> Part {
    let shows = talk.clone();
    let say = Tool {
        name: "say".into(),
        description: "Shows the person these words at once; the work goes on. For a question they asked while you work.".into(),
        args: vec!["words".into()],
        call: at_once(move |words| {
            shows.add(Shown::Told(words.to_string()));
            Ok("shown".into())
        }),
    };
    let reads = Reads { talk: talk.clone(), store, agent: agent.to_string() };
    Artifact { name: "talk".into(), description: "The person can speak to you while you work.".into(), parts: vec![say.into()], context: Some(Arc::new(reads)) }.into()
}

/// The reply that waits until everything is read.
pub fn reply(talk: &Talk) -> Part {
    let talk = talk.clone();
    let call = at_once(move |words| if talk.inbox.close() { Ok(words.to_string()) } else { Err(UNREAD.into()) });
    Tool { name: "reply".into(), description: "Answers the person with these words. Ends the task.".into(), args: vec!["words".into()], call }.into()
}

/// The same part, each of its tools run only when nothing is unread, and noted in how the work stands.
pub fn heeding(part: Part, talk: &Talk) -> Part {
    match part {
        Part::Tool(tool) => heeding_tool(tool, talk).into(),
        Part::Artifact(artifact) => {
            let parts = artifact.parts.into_iter().map(|inner| heeding(inner, talk)).collect();
            Artifact { parts, ..artifact }.into()
        }
    }
}

fn heeding_tool(tool: Tool, talk: &Talk) -> Tool {
    let (talk, name, call) = (talk.clone(), tool.name.clone(), tool.call.clone());
    let heeds = move |input: &str| -> Asked<'static, Result<engine::Said, String>> {
        // The engine looks for a stop between answers, not between the calls of one.
        if talk.stop.is_set() {
            return Box::pin(async { Err("not done: the person stopped the work".to_string()) });
        }
        if talk.inbox.has_unread() {
            return Box::pin(async { Err(UNREAD.to_string()) });
        }
        talk.change(|work| work.doing = Doing::Working { tool: format!("{name}({})", short(input, 60)) });
        call(input)
    };
    Tool { call: Arc::new(heeds), ..tool }
}

/// The first line's first characters.
pub fn short(text: &str, most: usize) -> String {
    let line = text.lines().next().unwrap_or_default();
    let is_whole = line.chars().count() <= most && line.len() == text.len();
    if is_whole { line.to_string() } else { format!("{}…", line.chars().take(most).collect::<String>()) }
}
