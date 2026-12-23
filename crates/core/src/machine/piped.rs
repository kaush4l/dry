//! Programs that stay, with plain pipes: a program a machine starts and
//! keeps by a name, whose input is written a line at a time and whose
//! output is read a line at a time. No terminal is between them, so every
//! byte arrives as it was written: what a protocol of JSON lines needs. An
//! MCP server is run this way (`mcp/through.rs`).
//!
//! ```text
//!   Ask::Start { program: "mcp-calc", command: "python3 calc.py", passes: ["CALC_KEY"] }  ──►  Started { process: 4711 }
//!   Ask::Tell { program: "mcp-calc", line: "{...}" }                                       ──►  Told
//!   Ask::Listen { program: "mcp-calc" }                                                    ──►  Line { line: "{...}" }
//!                                                                    once it has ended:    ──►  Over { ended, errors }
//!   Ask::Kill { program: "mcp-calc" }                                                      ──►  Killed
//!   Ask::Piped                                                                             ──►  Piped { programs }
//! ```
//!
//! How it differs from what a machine already did:
//!
//! | ask     | the program            | its input and output |
//! |---------|------------------------|----------------------|
//! | `Run`   | one command, waited for until it ends | no input; all its output, at the end |
//! | `Open`  | stays, in a terminal   | a terminal's: what is typed is echoed, and line ends are changed |
//! | `Start` | stays, by a name       | plain pipes: a line in, a line out, nothing added or changed |
//!
//! `command` is one shell command, started in the work folder as `Run`'s
//! is. `passes` are the *names* of environment variables the program is
//! given beside the few plain ones every command gets; a value is never
//! part of an ask, so none is ever written into a run or sent to another
//! machine.
//!
//! `Listen` waits: it answers when the program has written a whole line,
//! or has ended. A machine never speaks first, so a line is asked for.
//! After the last line of a program that ended comes `Over`, which says
//! how it ended and the last of what it wrote to its errors.
//!
//! This file holds what every machine shares about them: one line of a
//! list (`PipedProgram`), the sentences a refusal says, and the tests'
//! programs (`Scripted`), which start nothing: a test gives a function
//! that says what the program writes back for each line it is told.

use super::{Answer, Ask, Ended};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// One kept program, as a list of them shows it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PipedProgram {
    /// The name it is kept by: what `Tell`, `Listen` and `Kill` name.
    pub program: String,
    /// The command it was started with.
    pub command: String,
    /// Its process id on its machine.
    pub process: u32,
    /// How it ended, once it has. One that ended stays in the list until
    /// it is killed or started again, so its last lines can still be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<Ended>,
}

/// The answer of a machine that keeps no such programs, to any ask about one.
pub fn none_here() -> Answer {
    Answer::Refused { why: "This machine keeps no programs running.".to_string() }
}

/// The answer to an ask that names a program which is not kept.
pub fn no_such(program: &str) -> Answer {
    Answer::Refused { why: format!("{program}: no program is kept by that name.") }
}

/// The answer to a line told to a program that has ended.
pub fn has_ended(program: &str) -> Answer {
    Answer::Refused { why: format!("{program}: its program has ended, so nothing reads what it is told.") }
}

/// The answer to starting a program under a name one still runs by.
pub fn already_runs(program: &str) -> Answer {
    Answer::Refused { why: format!("{program}: a program runs by that name already. Kill it first.") }
}

/// Why a start cannot be done as asked, if it cannot: no command, or a
/// "name" of a variable that is no name. A value written where a name
/// belongs (`KEY=secret`) is refused here, by every machine, so it is
/// never passed on by mistake.
pub fn start_refused(program: &str, command: &str, passes: &[String]) -> Option<Answer> {
    if command.trim().is_empty() {
        return Some(Answer::Refused { why: format!("{program}: give the command that starts it.") });
    }
    let wrong = passes.iter().find(|name| !is_a_variable_name(name))?;
    // The variable is not said back: what was written may be a key.
    let shown: String = wrong.chars().take_while(|letter| *letter != '=').collect();
    Some(Answer::Refused { why: format!("{program}: `{shown}` is not the name of an environment variable. Give names only (letters, digits and _), never a value.") })
}

/// Whether a text can name an environment variable: letters, digits and
/// `_`, not starting with a digit.
pub fn is_a_variable_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with(|first: char| first.is_ascii_digit()) && name.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '_')
}

/// What a test's program does with one line it is told: the lines it
/// writes back, and how it ends, if that line ends it.
pub type Reaction = (Vec<String>, Option<Ended>);

/// How a test's programs behave: given the command a program was started
/// with and a line it is told, what it does.
// (`Box<dyn FnMut ..>`: a function of any kind, kept on the heap.)
pub type Behaviour = Box<dyn FnMut(&str, &str) -> Reaction + Send>;

/// One program of a test: nothing runs.
#[derive(Clone, Debug, PartialEq)]
pub struct ScriptedProgram {
    pub program: String,
    pub command: String,
    /// The names of the variables it was to be given.
    pub passes: Vec<String>,
    pub process: u32,
    /// Every line it was told, in order.
    pub told: Vec<String>,
    /// What it "wrote" and nobody listened to yet.
    wrote: VecDeque<String>,
    pub ended: Option<Ended>,
}

/// The kept programs of a `MemoryMachine`: each ask is answered as a real
/// machine answers it, with no program behind it.
pub struct Scripted {
    /// How many were started so far: a process id is never given twice.
    started: u32,
    programs: Vec<ScriptedProgram>,
    behaviour: Behaviour,
}

impl Scripted {
    /// Programs that behave as this function says.
    pub fn behaving(behaviour: impl FnMut(&str, &str) -> Reaction + Send + 'static) -> Scripted {
        Scripted { started: 0, programs: Vec::new(), behaviour: Box::new(behaviour) }
    }

    /// Answer one ask about a kept program. An ask about anything else is
    /// answered as a machine with none answers it.
    pub fn answer(&mut self, ask: Ask) -> Answer {
        match ask {
            Ask::Start { program, command, passes } => {
                if let Some(refused) = start_refused(&program, &command, &passes) {
                    return refused;
                }
                if self.find(&program).is_some_and(|kept| kept.ended.is_none()) {
                    return already_runs(&program);
                }
                // One that ended gives its name to the new one.
                self.programs.retain(|kept| kept.program != program);
                self.started += 1;
                let process = 1000 + self.started;
                self.programs.push(ScriptedProgram { program, command, passes, process, told: Vec::new(), wrote: VecDeque::new(), ended: None });
                Answer::Started { process }
            }
            Ask::Tell { program, line } => {
                let Some(at) = self.programs.iter().position(|kept| kept.program == program) else { return no_such(&program) };
                if self.programs[at].ended.is_some() {
                    return has_ended(&program);
                }
                let (lines, ended) = (self.behaviour)(&self.programs[at].command, &line);
                let kept = &mut self.programs[at];
                kept.told.push(line);
                kept.wrote.extend(lines);
                kept.ended = ended;
                Answer::Told
            }
            Ask::Listen { program } => match self.find(&program) {
                None => no_such(&program),
                Some(kept) => match (kept.wrote.pop_front(), kept.ended) {
                    (Some(line), _) => Answer::Line { line },
                    (None, Some(ended)) => Answer::Over { ended, errors: String::new() },
                    // A real program would be waited for. A test's writes
                    // only when told, so this wait would never end.
                    (None, None) => Answer::Refused { why: format!("{program}: it wrote no more lines, and a test's program writes only when it is told something.") },
                },
            },
            Ask::Kill { program } => {
                let before = self.programs.len();
                self.programs.retain(|kept| kept.program != program);
                if self.programs.len() < before { Answer::Killed } else { no_such(&program) }
            }
            Ask::Piped => {
                let programs = self.programs.iter().map(|kept| PipedProgram { program: kept.program.clone(), command: kept.command.clone(), process: kept.process, ended: kept.ended });
                Answer::Piped { programs: programs.collect() }
            }
            _ => none_here(),
        }
    }

    /// A kept program, to see how it was started and what it was told.
    pub fn program(&self, program: &str) -> Option<&ScriptedProgram> {
        self.programs.iter().find(|kept| kept.program == program)
    }

    /// The test says a program ended by itself, and how.
    /// Panics on a program that is not kept, since only a test calls this.
    pub fn ends(&mut self, program: &str, ended: Ended) {
        self.find(program).expect("a kept program").ended = Some(ended);
    }

    fn find(&mut self, program: &str) -> Option<&mut ScriptedProgram> {
        self.programs.iter_mut().find(|kept| kept.program == program)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::{Machine, MemoryMachine};
    use serde_json::json;

    /// A machine whose programs say each line back in capitals, and end
    /// (exit code 3) when told `die`.
    fn machine() -> MemoryMachine {
        MemoryMachine::default().with_programs(|_, line| match line {
            "die" => (Vec::new(), Some(Ended::Code(3))),
            line => (vec![line.to_uppercase()], None),
        })
    }

    fn start(program: &str) -> Ask {
        Ask::Start { program: program.into(), command: "shout".into(), passes: vec![] }
    }

    fn refused(answer: Answer) -> String {
        match answer {
            Answer::Refused { why } => why,
            other => panic!("not refused: {other:?}"),
        }
    }

    #[test]
    fn every_ask_and_answer_about_a_kept_program_travels_as_json_and_reads_back_the_same() {
        let asks = [
            Ask::Start { program: "mcp-calc".into(), command: "python3 calc.py".into(), passes: vec!["CALC_KEY".into()] },
            start("mcp-calc"),
            Ask::Tell { program: "mcp-calc".into(), line: "{\"id\":1}".into() },
            Ask::Listen { program: "mcp-calc".into() },
            Ask::Kill { program: "mcp-calc".into() },
            Ask::Piped,
        ];
        for ask in asks {
            let sent = serde_json::to_string(&ask).unwrap();
            assert_eq!(serde_json::from_str::<Ask>(&sent).unwrap(), ask, "{sent}");
            assert!(ask.is_about_a_piped_program() && !ask.is_about_a_terminal());
        }
        let listed = PipedProgram { program: "mcp-calc".into(), command: "python3 calc.py".into(), process: 4711, ended: Some(Ended::Code(3)) };
        let answers = [
            Answer::Started { process: 4711 },
            Answer::Told,
            Answer::Line { line: "{\"id\":1,\"result\":{}}".into() },
            Answer::Over { ended: Ended::Code(3), errors: "Traceback\n".into() },
            Answer::Over { ended: Ended::Signal, errors: String::new() },
            Answer::Killed,
            Answer::Piped { programs: vec![listed] },
        ];
        for answer in answers {
            let sent = serde_json::to_string(&answer).unwrap();
            assert_eq!(serde_json::from_str::<Answer>(&sent).unwrap(), answer, "{sent}");
        }
        // The shape another machine will read. Only names of variables are in it.
        let start = Ask::Start { program: "mcp-calc".into(), command: "python3 calc.py".into(), passes: vec!["CALC_KEY".into()] };
        assert_eq!(serde_json::to_value(start).unwrap(), json!({ "ask": "start", "program": "mcp-calc", "command": "python3 calc.py", "passes": ["CALC_KEY"] }));
        assert_eq!(serde_json::to_value(Ask::Listen { program: "p".into() }).unwrap(), json!({ "ask": "listen", "program": "p" }));
        assert_eq!(serde_json::to_value(Answer::Over { ended: Ended::Code(3), errors: String::new() }).unwrap(), json!({ "answer": "over", "ended": { "code": 3 } }));
        assert!(!Ask::Run { command: "ls".into() }.is_about_a_piped_program());
    }

    #[test]
    fn a_kept_program_is_told_a_line_and_its_lines_are_listened_for() {
        let mut machine = machine();
        assert_eq!(machine.answer(start("echo")), Answer::Started { process: 1001 });
        assert_eq!(machine.answer(Ask::Tell { program: "echo".into(), line: "one".into() }), Answer::Told);
        assert_eq!(machine.answer(Ask::Tell { program: "echo".into(), line: "two".into() }), Answer::Told);
        assert_eq!(machine.answer(Ask::Listen { program: "echo".into() }), Answer::Line { line: "ONE".into() });
        assert_eq!(machine.answer(Ask::Listen { program: "echo".into() }), Answer::Line { line: "TWO".into() });
        assert!(refused(machine.answer(Ask::Listen { program: "echo".into() })).starts_with("echo: it wrote no more lines"));
        let programs = machine.programs.as_ref().unwrap();
        assert_eq!(programs.program("echo").unwrap().told, ["one", "two"]);
        let Answer::Piped { programs } = machine.answer(Ask::Piped) else { panic!() };
        assert_eq!(programs, [PipedProgram { program: "echo".into(), command: "shout".into(), process: 1001, ended: None }]);
    }

    #[test]
    fn a_program_that_ended_says_so_once_its_lines_are_read_and_its_name_can_be_started_again() {
        let mut machine = machine();
        machine.answer(start("echo"));
        // A name one runs by is not given to a second.
        assert_eq!(refused(machine.answer(start("echo"))), "echo: a program runs by that name already. Kill it first.");
        machine.answer(Ask::Tell { program: "echo".into(), line: "last".into() });
        machine.answer(Ask::Tell { program: "echo".into(), line: "die".into() });
        assert_eq!(refused(machine.answer(Ask::Tell { program: "echo".into(), line: "more".into() })), "echo: its program has ended, so nothing reads what it is told.");
        // What it wrote before it ended is still read, then the end.
        assert_eq!(machine.answer(Ask::Listen { program: "echo".into() }), Answer::Line { line: "LAST".into() });
        assert_eq!(machine.answer(Ask::Listen { program: "echo".into() }), Answer::Over { ended: Ended::Code(3), errors: String::new() });
        assert_eq!(machine.answer(start("echo")), Answer::Started { process: 1002 });
        assert_eq!(machine.answer(Ask::Kill { program: "echo".into() }), Answer::Killed);
        assert_eq!(refused(machine.answer(Ask::Kill { program: "echo".into() })), "echo: no program is kept by that name.");
        assert_eq!(refused(machine.answer(Ask::Listen { program: "echo".into() })), "echo: no program is kept by that name.");
    }

    #[test]
    fn a_start_with_no_command_or_with_a_value_where_a_name_belongs_is_refused() {
        let mut machine = machine();
        let start = |command: &str, passes: &[&str]| Ask::Start { program: "p".into(), command: command.into(), passes: passes.iter().map(|name| name.to_string()).collect() };
        assert_eq!(refused(machine.answer(start("  ", &[]))), "p: give the command that starts it.");
        let said = refused(machine.answer(start("run", &["GOOD_1", "KEY=sk-secret"])));
        assert_eq!(said, "p: `KEY` is not the name of an environment variable. Give names only (letters, digits and _), never a value.");
        assert!(!said.contains("secret"), "a value written by mistake is not said back");
        for wrong in ["", "1ST", "A B", "A-B", "$HOME"] {
            assert!(matches!(machine.answer(start("run", &[wrong])), Answer::Refused { .. }), "{wrong}");
        }
        assert!(matches!(machine.answer(start("run", &["PATH", "_x", "Key2"])), Answer::Started { .. }));
        assert_eq!(machine.programs.as_ref().unwrap().program("p").unwrap().passes, ["PATH", "_x", "Key2"]);
    }

    #[test]
    fn a_machine_that_keeps_no_programs_refuses_every_ask_about_one() {
        let mut files_only = MemoryMachine::default();
        for ask in [start("p"), Ask::Tell { program: "p".into(), line: "x".into() }, Ask::Listen { program: "p".into() }, Ask::Kill { program: "p".into() }, Ask::Piped] {
            assert_eq!(refused(files_only.answer(ask)), "This machine keeps no programs running.");
        }
    }
}
