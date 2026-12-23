//! Terminals that stay open, as a machine keeps them: a program (a login
//! shell, or an agent's own terminal program such as `claude`) runs in a
//! real terminal, and a person types into it for as long as they like.
//!
//! ```text
//!   Ask::Open { command, columns, lines, folder }  ──►  Opened { terminal: 1 }
//!   Ask::Type { terminal: 1, bytes }               ──►  Typed       what the person typed
//!   Ask::Take { terminal: 1 }                      ──►  Took { bytes, dropped, ended }
//!   Ask::Resize { terminal: 1, columns, lines }    ──►  Resized
//!   Ask::Close { terminal: 1 }                     ──►  Closed      its program is killed
//!   Ask::Terminals                                 ──►  Terminals { terminals }
//! ```
//!
//! A machine never speaks first: it only answers. So what a terminal's
//! program wrote is *taken*, not sent. A host asks `Take` again and again
//! (a few times a second while the terminal is shown), and each answer
//! holds the bytes written since the answer before. A host that cannot be
//! pushed to (a page, a client of another dry) gets output the same way as
//! one that could.
//!
//! This file holds what every machine shares about terminals: the one line
//! of a list (`OpenTerminal`), the sentences a refusal says (so every
//! machine says the same words), and the tests' terminals (`Scripted`), which
//! start no program: a test says what the program "wrote", and reads what
//! was typed. The bytes are not read here. What they draw is the screen's
//! business, not the machine's.

use super::{Answer, Ask, Ended};
use serde::{Deserialize, Serialize};

/// One open terminal, as a list of them shows it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OpenTerminal {
    /// Its number on its machine: what `Type`, `Take`, `Resize` and `Close` name.
    pub terminal: u32,
    /// The program that was started in it, then its arguments. For a login
    /// shell this is the shell the machine chose.
    pub command: Vec<String>,
    /// How its program ended, once it has. A terminal whose program ended
    /// stays in the list until it is closed, so what it wrote last can
    /// still be taken.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<Ended>,
}

/// The answer of a machine that keeps no terminals, to any ask about one.
pub fn none_here() -> Answer {
    Answer::Refused { why: "This machine has no terminals.".to_string() }
}

/// The answer to an ask that names a terminal which is not open.
pub fn no_such(terminal: u32) -> Answer {
    Answer::Refused { why: format!("terminal {terminal}: no such terminal is open.") }
}

/// The answer to typing into a terminal whose program has ended.
pub fn has_ended(terminal: u32) -> Answer {
    Answer::Refused { why: format!("terminal {terminal}: its program has ended, so nothing reads what is typed.") }
}

/// Why a size is not one a terminal can have, if it is not: a terminal is
/// at least one column wide and one line high.
pub fn size_refused(columns: u16, lines: u16) -> Option<Answer> {
    if columns > 0 && lines > 0 {
        return None;
    }
    Some(Answer::Refused { why: format!("a terminal is at least 1 column wide and 1 line high, not {columns} by {lines}.") })
}

/// One terminal of a test: no program runs in it.
#[derive(Clone, Debug, PartialEq)]
pub struct ScriptedTerminal {
    pub terminal: u32,
    /// What it was opened with: empty for the login shell.
    pub command: Vec<String>,
    /// The folder it was opened in, as asked; `None`: the work folder.
    pub folder: Option<String>,
    pub columns: u16,
    pub lines: u16,
    /// Every byte typed into it, in order.
    pub typed: Vec<u8>,
    /// What its program "wrote" and nobody took yet.
    wrote: Vec<u8>,
    pub ended: Option<Ended>,
}

/// The terminals of a `MemoryMachine`: each ask is answered as a real
/// machine answers it, with no program behind it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scripted {
    /// How many were opened so far: a number is never given twice.
    opened: u32,
    terminals: Vec<ScriptedTerminal>,
}

impl Scripted {
    /// Answer one ask about a terminal. An ask about anything else is
    /// answered as a machine with no terminals answers it.
    pub fn answer(&mut self, ask: Ask) -> Answer {
        match ask {
            Ask::Open { command, columns, lines, folder } => {
                if let Some(refused) = size_refused(columns, lines) {
                    return refused;
                }
                self.opened += 1;
                let terminal = self.opened;
                self.terminals.push(ScriptedTerminal { terminal, command, folder, columns, lines, typed: Vec::new(), wrote: Vec::new(), ended: None });
                Answer::Opened { terminal }
            }
            Ask::Type { terminal, bytes } => match self.find(terminal) {
                Some(found) if found.ended.is_some() => has_ended(terminal),
                Some(found) => {
                    found.typed.extend(bytes);
                    Answer::Typed
                }
                None => no_such(terminal),
            },
            Ask::Take { terminal } => match self.find(terminal) {
                // (`mem::take`: hand over the bytes and leave an empty list behind.)
                Some(found) => Answer::Took { bytes: std::mem::take(&mut found.wrote), dropped: 0, ended: found.ended },
                None => no_such(terminal),
            },
            Ask::Resize { terminal, columns, lines } => match (size_refused(columns, lines), self.find(terminal)) {
                (Some(refused), _) => refused,
                (None, Some(found)) => {
                    (found.columns, found.lines) = (columns, lines);
                    Answer::Resized
                }
                (None, None) => no_such(terminal),
            },
            Ask::Close { terminal } => {
                let before = self.terminals.len();
                self.terminals.retain(|open| open.terminal != terminal);
                if self.terminals.len() < before { Answer::Closed } else { no_such(terminal) }
            }
            Ask::Terminals => {
                let terminals = self.terminals.iter().map(|open| OpenTerminal { terminal: open.terminal, command: open.command.clone(), ended: open.ended });
                Answer::Terminals { terminals: terminals.collect() }
            }
            _ => none_here(),
        }
    }

    /// The test says what a terminal's program wrote: the next take gives it.
    /// Panics on a terminal that is not open, since only a test calls this.
    pub fn writes(&mut self, terminal: u32, bytes: &[u8]) {
        self.find(terminal).expect("an open terminal").wrote.extend_from_slice(bytes);
    }

    /// The test says a terminal's program ended, and how.
    pub fn ends(&mut self, terminal: u32, ended: Ended) {
        self.find(terminal).expect("an open terminal").ended = Some(ended);
    }

    /// An open terminal, to see what was typed into it and how it was opened.
    pub fn terminal(&self, terminal: u32) -> Option<&ScriptedTerminal> {
        self.terminals.iter().find(|open| open.terminal == terminal)
    }

    fn find(&mut self, terminal: u32) -> Option<&mut ScriptedTerminal> {
        self.terminals.iter_mut().find(|open| open.terminal == terminal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Folder, MemoryFolder};
    use crate::machine::{Machine, MemoryMachine};
    use serde_json::json;

    /// Bytes no text holds: an escape code, then 0xff and a lone 0x80.
    const NOT_TEXT: [u8; 5] = [0x1b, b'[', b'H', 0xff, 0x80];

    fn machine() -> MemoryMachine {
        let mut folder = MemoryFolder::default();
        folder.write("src/main.rs", "fn main() {}\n").unwrap();
        MemoryMachine::holding(folder).with_terminals()
    }

    fn opened(machine: &mut MemoryMachine, command: &[&str]) -> u32 {
        let command = command.iter().map(|word| word.to_string()).collect();
        match machine.answer(Ask::Open { command, columns: 80, lines: 24, folder: None }) {
            Answer::Opened { terminal } => terminal,
            other => panic!("not opened: {other:?}"),
        }
    }

    fn refused(answer: Answer) -> String {
        match answer {
            Answer::Refused { why } => why,
            other => panic!("not refused: {other:?}"),
        }
    }

    #[test]
    fn every_terminal_ask_and_answer_travels_as_json_and_reads_back_the_same() {
        let asks = [
            Ask::Open { command: vec![], columns: 80, lines: 24, folder: None },
            Ask::Open { command: vec!["claude".into(), "--continue".into()], columns: 132, lines: 41, folder: Some("src".into()) },
            Ask::Type { terminal: 1, bytes: NOT_TEXT.to_vec() },
            Ask::Type { terminal: 1, bytes: vec![] },
            Ask::Take { terminal: 1 },
            Ask::Resize { terminal: 1, columns: 100, lines: 30 },
            Ask::Close { terminal: 1 },
            Ask::Terminals,
        ];
        for ask in asks {
            let sent = serde_json::to_string(&ask).unwrap();
            assert_eq!(serde_json::from_str::<Ask>(&sent).unwrap(), ask, "{sent}");
        }
        let answers = [
            Answer::Opened { terminal: 1 },
            Answer::Typed,
            Answer::Took { bytes: NOT_TEXT.to_vec(), dropped: 0, ended: None },
            Answer::Took { bytes: vec![], dropped: 4096, ended: Some(Ended::Code(7)) },
            Answer::Took { bytes: b"bye\r\n".to_vec(), dropped: 0, ended: Some(Ended::Signal) },
            Answer::Resized,
            Answer::Closed,
            Answer::Terminals { terminals: vec![] },
            Answer::Terminals {
                terminals: vec![
                    OpenTerminal { terminal: 1, command: vec!["/bin/zsh".into(), "-l".into()], ended: None },
                    OpenTerminal { terminal: 2, command: vec!["codex".into()], ended: Some(Ended::Code(0)) },
                ],
            },
        ];
        for answer in answers {
            let sent = serde_json::to_string(&answer).unwrap();
            assert_eq!(serde_json::from_str::<Answer>(&sent).unwrap(), answer, "{sent}");
        }
    }

    #[test]
    fn a_terminal_ask_is_written_as_another_dry_will_read_it() {
        let open = Ask::Open { command: vec!["claude".into()], columns: 80, lines: 24, folder: None };
        assert_eq!(serde_json::to_value(open).unwrap(), json!({ "ask": "open", "command": ["claude"], "columns": 80, "lines": 24 }));
        // No command at all is the login shell, and may be left out when written by hand.
        let shell: Ask = serde_json::from_value(json!({ "ask": "open", "columns": 80, "lines": 24 })).unwrap();
        assert_eq!(shell, Ask::Open { command: vec![], columns: 80, lines: 24, folder: None });
        let typed = Ask::Type { terminal: 1, bytes: b"ls\n".to_vec() };
        assert_eq!(serde_json::to_value(typed).unwrap(), json!({ "ask": "type", "terminal": 1, "bytes": "bHMK" }));
        assert_eq!(serde_json::to_value(Ask::Take { terminal: 1 }).unwrap(), json!({ "ask": "take", "terminal": 1 }));
        assert_eq!(serde_json::to_value(Ask::Terminals).unwrap(), json!({ "ask": "terminals" }));
        // A take with nothing lost and a program still running says only its bytes.
        let took = Answer::Took { bytes: b"notes.txt\r\n".to_vec(), dropped: 0, ended: None };
        assert_eq!(serde_json::to_value(took).unwrap(), json!({ "answer": "took", "bytes": "bm90ZXMudHh0DQo=" }));
        let last = Answer::Took { bytes: NOT_TEXT.to_vec(), dropped: 12, ended: Some(Ended::Code(0)) };
        assert_eq!(serde_json::to_value(last).unwrap(), json!({ "answer": "took", "bytes": "G1tI/4A=", "dropped": 12, "ended": { "code": 0 } }));
        assert_eq!(serde_json::to_value(Answer::Opened { terminal: 3 }).unwrap(), json!({ "answer": "opened", "terminal": 3 }));
        assert_eq!(serde_json::to_value(Answer::Typed).unwrap(), json!({ "answer": "typed" }));
    }

    #[test]
    fn a_scripted_terminal_records_what_is_typed_and_gives_what_the_test_queued() {
        let mut machine = machine();
        let terminal = opened(&mut machine, &["claude"]);
        assert_eq!(machine.answer(Ask::Type { terminal, bytes: b"hel".to_vec() }), Answer::Typed);
        assert_eq!(machine.answer(Ask::Type { terminal, bytes: vec![b'l', b'o', 0xff] }), Answer::Typed);
        let scripted = machine.terminals.as_mut().unwrap();
        assert_eq!(scripted.terminal(terminal).unwrap().typed, [b'h', b'e', b'l', b'l', b'o', 0xff]);

        // What the program "wrote" is given once, by the next take.
        scripted.writes(terminal, &NOT_TEXT);
        scripted.writes(terminal, b"more");
        let mut all = NOT_TEXT.to_vec();
        all.extend_from_slice(b"more");
        assert_eq!(machine.answer(Ask::Take { terminal }), Answer::Took { bytes: all, dropped: 0, ended: None });
        assert_eq!(machine.answer(Ask::Take { terminal }), Answer::Took { bytes: vec![], dropped: 0, ended: None });
    }

    #[test]
    fn a_scripted_terminal_that_ended_says_so_and_takes_no_more_typing() {
        let mut machine = machine();
        let terminal = opened(&mut machine, &["codex"]);
        let scripted = machine.terminals.as_mut().unwrap();
        scripted.writes(terminal, b"bye\r\n");
        scripted.ends(terminal, Ended::Code(7));
        assert_eq!(machine.answer(Ask::Take { terminal }), Answer::Took { bytes: b"bye\r\n".to_vec(), dropped: 0, ended: Some(Ended::Code(7)) });
        let listed = Answer::Terminals { terminals: vec![OpenTerminal { terminal, command: vec!["codex".into()], ended: Some(Ended::Code(7)) }] };
        assert_eq!(machine.answer(Ask::Terminals), listed);
        let why = refused(machine.answer(Ask::Type { terminal, bytes: b"x".to_vec() }));
        assert_eq!(why, format!("terminal {terminal}: its program has ended, so nothing reads what is typed."));
    }

    #[test]
    fn terminals_are_opened_listed_resized_and_closed_each_by_its_own_number() {
        let mut machine = machine();
        let shell = opened(&mut machine, &[]);
        let claude = opened(&mut machine, &["claude", "--continue"]);
        assert_ne!(shell, claude);
        assert_eq!(machine.answer(Ask::Resize { terminal: claude, columns: 132, lines: 41 }), Answer::Resized);
        let scripted = machine.terminals.as_ref().unwrap();
        let sizes = |terminal: u32| scripted.terminal(terminal).map(|open| (open.columns, open.lines));
        assert_eq!((sizes(shell), sizes(claude)), (Some((80, 24)), Some((132, 41))));

        assert_eq!(machine.answer(Ask::Close { terminal: shell }), Answer::Closed);
        let listed = Answer::Terminals { terminals: vec![OpenTerminal { terminal: claude, command: vec!["claude".into(), "--continue".into()], ended: None }] };
        assert_eq!(machine.answer(Ask::Terminals), listed);
        // A closed terminal's number is not given to the next one opened.
        assert!(opened(&mut machine, &[]) > claude);
        for ask in [Ask::Take { terminal: shell }, Ask::Type { terminal: shell, bytes: vec![] }, Ask::Close { terminal: shell }, Ask::Resize { terminal: shell, columns: 80, lines: 24 }] {
            assert_eq!(refused(machine.answer(ask)), format!("terminal {shell}: no such terminal is open."));
        }
    }

    #[test]
    fn a_size_of_nothing_and_a_folder_outside_are_refused() {
        let mut machine = machine();
        let none = refused(machine.answer(Ask::Open { command: vec![], columns: 0, lines: 24, folder: None }));
        assert_eq!(none, "a terminal is at least 1 column wide and 1 line high, not 0 by 24.");
        let terminal = opened(&mut machine, &[]);
        assert!(refused(machine.answer(Ask::Resize { terminal, columns: 80, lines: 0 })).ends_with("not 80 by 0."));

        let open_in = |folder: &str| Ask::Open { command: vec![], columns: 80, lines: 24, folder: Some(folder.into()) };
        assert_eq!(refused(machine.answer(open_in("../elsewhere"))), "../elsewhere: `..` leads out of the folder.");
        assert_eq!(refused(machine.answer(open_in("/etc"))), "/etc: give a path inside the folder, such as notes.txt, not one from the top of the disk.");
        assert_eq!(refused(machine.answer(open_in("nope"))), "nope: no such folder.");
        assert_eq!(refused(machine.answer(open_in("src/main.rs"))), "src/main.rs is not a folder.");
        let inside = match machine.answer(open_in("src")) {
            Answer::Opened { terminal } => terminal,
            other => panic!("{other:?}"),
        };
        assert_eq!(machine.terminals.as_ref().unwrap().terminal(inside).unwrap().folder.as_deref(), Some("src"));
    }

    #[test]
    fn a_machine_with_no_terminals_refuses_every_ask_about_one() {
        let mut files_only = MemoryMachine::holding(MemoryFolder::default());
        let asks = [
            Ask::Open { command: vec![], columns: 80, lines: 24, folder: None },
            Ask::Type { terminal: 1, bytes: b"x".to_vec() },
            Ask::Take { terminal: 1 },
            Ask::Resize { terminal: 1, columns: 80, lines: 24 },
            Ask::Close { terminal: 1 },
            Ask::Terminals,
        ];
        for ask in asks {
            assert!(ask.is_about_a_terminal(), "{ask:?}");
            assert_eq!(refused(files_only.answer(ask)), "This machine has no terminals.");
        }
        assert!(!Ask::Run { command: "ls".into() }.is_about_a_terminal());
    }
}
