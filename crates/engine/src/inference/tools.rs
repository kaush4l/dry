//! tools.rs: whether a model is given its tools as tools, with its calls read as data, or is told of them in the
//! prompt and writes its calls there. The one place where that is decided, for every server.
//!
//! ```text
//!   words (nobody chose, or the person did) ──► in the prompt's words
//!   tools (the person's word) ──► heard from its server: it called the one tool of a small question ──► as tools
//!                          │                             it called none, or it refused ──────────────► in words
//!                          └── not asked yet ──► asked now, once (`Local::learns_tools`), and kept
//! ```
//!
//! Words are what nobody has to choose since they did better: the same three tasks took a fifth of the
//! tokens (`docs/context.md` has the runs). A kind of server where that is otherwise is to be named in `go_as_tools`.
//!
//! What was heard is kept here by the server's address and the model's name, for as long as the program runs;
//! the app writes it into the model's file, so that it is known at the next start.

use std::collections::BTreeMap;
use std::sync::Mutex;

/// How a person has it for a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Calls {
    /// In the prompt's words.
    #[default]
    Words,
    /// As its server's own tools, where that takes them.
    Tools,
}

impl Calls {
    pub const ALL: [Calls; 2] = [Calls::Words, Calls::Tools];

    /// Its name in the settings.
    pub fn name(self) -> &'static str {
        match self {
            Calls::Words => "words",
            Calls::Tools => "tools",
        }
    }

    pub fn named(name: &str) -> Option<Calls> {
        Calls::ALL.into_iter().find(|calls| calls.name() == name)
    }

    /// Whether they go as tools; none where the server is still to be asked.
    pub fn go_as_tools(self, heard: Option<bool>) -> Option<bool> {
        match self {
            Calls::Words => Some(false),
            Calls::Tools => heard,
        }
    }
}

type Heard = BTreeMap<(String, String), bool>;
static HEARD: Mutex<Heard> = Mutex::new(Heard::new());

/// The server showed whether `model` takes tools there.
pub fn hear(base: &str, model: &str, takes: bool) {
    HEARD.lock().unwrap().insert((base.to_string(), model.to_string()), takes);
}

/// What was heard no longer holds: its server is asked anew.
pub fn forget(base: &str, model: &str) {
    HEARD.lock().unwrap().remove(&(base.to_string(), model.to_string()));
}

pub fn heard(base: &str, model: &str) -> Option<bool> {
    HEARD.lock().unwrap().get(&(base.to_string(), model.to_string())).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_go_only_where_the_person_wants_them_and_the_server_takes_them() {
        for heard in [None, Some(true), Some(false)] {
            assert_eq!(Calls::default().go_as_tools(heard), Some(false));
            assert_eq!(Calls::Tools.go_as_tools(heard), heard);
        }
    }
}
