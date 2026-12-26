//! shelf.rs: all that a model has open, its skills and its files, and what of it was used when. Where a call
//! has something to open and there is no room, what was used longest ago is closed for it: skills first, then
//! files. Nothing that stood open is closed in the answer that uses it, and nothing is closed where all of it
//! would still not be enough.
//!
//! ```text
//! files.open(b.rs) ─► no room (room.rs) ─► Shelf::clear ─► a.rs closed ─► there is room: b.rs opens
//!                                                               └─► skills.close(a.rs) → closed a.rs, to make room
//! ```

use std::sync::{Arc, Mutex};

use crate::element::skills::{Change, Skills, change};
use crate::format::block;
use crate::message::Message;
use crate::tool::{Called, Live};

pub struct Shelf {
    skills: Skills,
    lives: Vec<Arc<dyn Live>>,
    /// Every name that was used, the last one last.
    used: Mutex<Vec<String>>,
    /// What may be closed during this answer: it stood open when that began, and was not used in it.
    idle: Mutex<Vec<String>>,
    /// What was closed for the call that is made now.
    closed: Mutex<Vec<String>>,
}

impl Shelf {
    pub fn new(skills: Skills, lives: Vec<Arc<dyn Live>>) -> Self {
        Shelf { skills, lives, used: Mutex::default(), idle: Mutex::default(), closed: Mutex::default() }
    }

    /// Every open thing with its characters: the skills, then the rest.
    fn open(&self) -> Vec<(String, usize)> {
        let skills = self.skills.all_open().into_iter().map(|skill| skill.name.clone()).map(|name| { let size = self.skills.size(&name); (name, size) });
        skills.chain(self.lives.iter().flat_map(|live| live.held())).collect()
    }

    /// An answer's calls are about to be made.
    pub fn begins(&self) {
        let used = self.used.lock().unwrap();
        let last_use = |name: &String| used.iter().rposition(|one| one == name);
        let mut idle: Vec<String> = self.open().into_iter().map(|(name, _)| name).collect();
        // A stable sort: of those never used, the first opened stays first. Skills stay before files.
        idle.sort_by_key(|name| (!self.skills.has(name), last_use(name)));
        *self.idle.lock().unwrap() = idle;
    }

    /// This call is about to be made: what it needs stays open.
    pub fn uses(&self, call: &str, input: &str) {
        let input = block::unwrapped(input);
        let given: Vec<&str> = input.split([',', '\n']).map(|name| name.trim_matches([' ', '"', '\'', '`'])).collect();
        let named = self.open().into_iter().map(|(name, _)| name).filter(|name| given.contains(&name.as_str()));
        let names: Vec<String> = self.skills.that_bring(call).into_iter().chain(named).collect();
        self.idle.lock().unwrap().retain(|name| !names.contains(name));
        self.remember(names);
    }

    fn remember(&self, names: Vec<String>) {
        let mut used = self.used.lock().unwrap();
        used.retain(|name| !names.contains(name));
        used.extend(names);
    }

    /// What was used in the requests before this one.
    pub fn replay(&self, messages: &[Message]) {
        for message in messages {
            match change(message) {
                Some(Change::Opened(names)) => self.remember(names),
                Some(_) => {}
                None => if let Some(called) = Called::read(&message.words) { self.uses(&called.name, &called.input) },
            }
        }
    }

    /// Makes room for so many characters more, if that can be done. What is open then.
    pub fn clear(&self, lacks: usize) -> Vec<(String, usize)> {
        let open = self.open();
        let size = |name: &str| open.iter().find(|(one, _)| one == name).map_or(0, |(_, size)| *size);
        let idle = self.idle.lock().unwrap().clone();
        let mut frees = 0;
        let enough = idle.iter().position(|name| {
            frees += size(name);
            frees >= lacks
        });
        for name in enough.map_or(&[][..], |last| &idle[..=last]) {
            if self.skills.close(name) || self.lives.iter().any(|live| live.closes(name)) {
                self.closed.lock().unwrap().push(name.clone());
            }
        }
        self.idle.lock().unwrap().retain(|name| !self.closed.lock().unwrap().contains(name));
        self.open()
    }

    /// What was closed since this was last asked.
    pub fn take_closed(&self) -> Vec<String> {
        std::mem::take(&mut *self.closed.lock().unwrap())
    }
}
