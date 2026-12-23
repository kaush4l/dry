//! A session kind: a program that is a session of its own, in a terminal.
//! One Markdown file in `sessions/` says what to run:
//!
//! ```markdown
//! Claude Code, in a terminal of its own.
//!
//! ## start
//! - command: claude
//!
//! ## resume
//! - command: claude --continue
//! ```
//!
//! | section | its one line | means |
//! |---|---|---|
//! | `## start` (required) | `- command: claude --model opus` | this program, then its arguments |
//! | | `- login-shell` | no program is named: the machine's own login shell |
//! | `## resume` (optional) | either of the two | what to run instead, when a session that ran before is opened again |
//!
//! The login shell has a line of its own, `- login-shell`, and is never a
//! command: `- command: shell` would read as a program named `shell`.
//!
//! A command is split into words at its spaces, and that is all. It is
//! handed to the machine as it is, not to a shell, so nothing in it is
//! expanded: no `$HOME`, no `~`, no `*`. A quote or a backslash is refused,
//! so nobody writes one expecting a shell's rules; a program that needs
//! them is started from a script.
//!
//! ```text
//!   sessions/claude.md ──► SessionKind::read ──► SessionKind ──► .open(again, columns, lines)
//!                           (every mistake,                          │
//!                            with its line)                          ▼
//!                                                     Ask::Open { command: ["claude", "--continue"], .. }
//! ```
//!
//! This only reads and checks: nothing is started here. A machine starts
//! the program when it is given the `Ask::Open` (`machine.rs`).
//!
//! (Java: `SessionKind::read` is a static factory that returns either the
//! object or the list of everything wrong, as `Engine::read` does.)

use crate::machine::Ask;
use crate::ui::outline::{self, Section};
use serde::{Deserialize, Serialize};

/// The session kinds the app ships: each file's name without `.md`, and
/// its text. Compiled in, so they are there on every target.
pub const SHIPPED: [(&str, &str); 3] = [
    ("shell", include_str!("../../../sessions/shell.md")),
    ("claude", include_str!("../../../sessions/claude.md")),
    ("codex", include_str!("../../../sessions/codex.md")),
];

/// The line that names the machine's login shell.
const LOGIN_SHELL: &str = "login-shell";

/// One session kind, read from its file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionKind {
    /// The file's name, without `.md`.
    pub name: String,
    /// What it is: the file's first words.
    pub about: String,
    /// What a new session runs.
    pub start: Program,
    /// What a session that ran before runs when it is opened again.
    /// `None`: the same as `start`.
    pub resume: Option<Program>,
}

/// What runs in the terminal.
// (In JSON: `"login_shell"`, or `{"command":["claude","--continue"]}`.)
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Program {
    /// The machine's own login shell, whichever that is.
    LoginShell,
    /// A program, then its arguments. Never empty.
    Command(Vec<String>),
}

impl Program {
    /// The program as `Ask::Open` takes it: its words, or none at all for
    /// the login shell.
    pub fn command(&self) -> Vec<String> {
        match self {
            Program::LoginShell => Vec::new(),
            Program::Command(words) => words.clone(),
        }
    }
}

impl SessionKind {
    /// A session kind from its file's text, or every mistake in it, each
    /// naming its line.
    pub fn read(name: &str, text: &str) -> Result<SessionKind, Vec<String>> {
        let outline = outline::read(text);
        let mut problems: Vec<String> = outline.problems.iter().map(|(line, problem)| format!("{name}, line {line}: {problem}")).collect();
        let (mut start, mut resume) = (None, None);
        for section in &outline.sections {
            let program = match section.name.as_str() {
                "start" => &mut start,
                "resume" => &mut resume,
                other => {
                    problems.push(format!("{name}, line {}: `## {other}` is not a section a session kind has (start, resume)", section.number));
                    continue;
                }
            };
            match program_of(section) {
                Ok(found) => *program = Some(found),
                Err(mistakes) => problems.extend(mistakes.into_iter().map(|(line, problem)| format!("{name}, line {line}: {problem}"))),
            }
        }
        if outline.about.is_empty() {
            problems.push(format!("{name}, line 1: say what the session kind is, in the file's first words"));
        }
        if !outline.sections.iter().any(|section| section.name == "start") {
            // The line after the file's last: where the section would be added.
            let after = text.lines().count() + 1;
            problems.push(format!("{name}, line {after}: no `## start` section; under it goes what a new session runs: `- command: claude`, or `- {LOGIN_SHELL}`"));
        }
        // (`(Some(start), true)`: only when there is a start and no problem at all.)
        match (start, problems.is_empty()) {
            (Some(start), true) => Ok(SessionKind { name: name.to_string(), about: outline.about, start, resume }),
            _ => Err(problems),
        }
    }

    /// What a session of this kind runs: `again` for one that ran before
    /// and is opened again, which runs `resume` when the file has one.
    pub fn program(&self, again: bool) -> &Program {
        match &self.resume {
            Some(resume) if again => resume,
            _ => &self.start,
        }
    }

    /// The ask that opens a session of this kind on a machine, in its work
    /// folder, in a terminal of this size.
    pub fn open(&self, again: bool, columns: u16, lines: u16) -> Ask {
        Ask::Open { command: self.program(again).command(), columns, lines, folder: None }
    }
}

/// The one program a section names, or every mistake in the section: each
/// with its line's number.
fn program_of(section: &Section) -> Result<Program, Vec<(usize, String)>> {
    let heading = &section.name;
    let mut problems = Vec::new();
    let mut program = None;
    if section.lines.is_empty() {
        problems.push((section.number, format!("`## {heading}` is empty; under it goes `- command: claude`, or `- {LOGIN_SHELL}`")));
    }
    for line in &section.lines {
        if let Some(first) = section.lines.first().filter(|first| first.number != line.number) {
            problems.push((line.number, format!("`## {heading}` names one program (it is already on line {})", first.number)));
            continue;
        }
        if let Some(deeper) = line.inside.first() {
            problems.push((deeper.number, format!("nothing sits inside `{}`", line.key)));
        }
        // (`as_deref`: an `Option<String>` seen as an `Option<&str>`, to match on.)
        match (line.key.as_str(), line.value.as_deref()) {
            ("command", None) => problems.push((line.number, format!("`command` is empty: give the program to run, or write `- {LOGIN_SHELL}` for the machine's login shell"))),
            ("command", Some(command)) if command.contains(['"', '\'', '\\']) => problems.push((
                line.number,
                "`command` is split at its spaces and nothing else: a quote or a backslash is not read. Put such a command in a script, and name the script".to_string(),
            )),
            ("command", Some(command)) => program = Some(Program::Command(command.split_whitespace().map(str::to_string).collect())),
            (LOGIN_SHELL, None) => program = Some(Program::LoginShell),
            (LOGIN_SHELL, Some(_)) => problems.push((line.number, format!("`{LOGIN_SHELL}` takes no value: the machine chooses its shell"))),
            (other, _) => problems.push((line.number, format!("`{other}` is not something `## {heading}` has (command, {LOGIN_SHELL})"))),
        }
    }
    match (program, problems.is_empty()) {
        (Some(program), true) => Ok(program),
        _ => Err(problems),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(words: &[&str]) -> Program {
        Program::Command(words.iter().map(|word| word.to_string()).collect())
    }

    fn shipped(name: &str) -> SessionKind {
        let (_, text) = SHIPPED.iter().find(|(known, _)| *known == name).unwrap();
        SessionKind::read(name, text).unwrap()
    }

    #[test]
    fn the_three_shipped_session_kinds_read() {
        let names: Vec<&str> = SHIPPED.iter().map(|(name, _)| *name).collect();
        assert_eq!(names, ["shell", "claude", "codex"]);
        for (name, text) in SHIPPED {
            let kind = SessionKind::read(name, text).unwrap_or_else(|problems| panic!("{problems:?}"));
            assert!(!kind.about.is_empty(), "{name}");
        }
        assert_eq!((shipped("shell").start, shipped("shell").resume), (Program::LoginShell, None));
        assert_eq!((shipped("claude").start, shipped("claude").resume), (command(&["claude"]), Some(command(&["claude", "--continue"]))));
        assert_eq!((shipped("codex").start, shipped("codex").resume), (command(&["codex"]), Some(command(&["codex", "resume", "--last"]))));
    }

    #[test]
    fn a_session_opened_again_runs_its_resume_when_it_has_one() {
        let claude = shipped("claude");
        assert_eq!(claude.open(false, 80, 24), Ask::Open { command: vec!["claude".into()], columns: 80, lines: 24, folder: None });
        assert_eq!(claude.open(true, 132, 41), Ask::Open { command: vec!["claude".into(), "--continue".into()], columns: 132, lines: 41, folder: None });
        // The login shell is no command at all, new or opened again.
        let shell = shipped("shell");
        assert_eq!(shell.open(false, 80, 24), Ask::Open { command: vec![], columns: 80, lines: 24, folder: None });
        assert_eq!(shell.open(true, 80, 24), shell.open(false, 80, 24));
    }

    #[test]
    fn a_command_is_split_at_its_spaces_however_many() {
        let kind = SessionKind::read("tool", "A tool.\n\n## start\n- command:   tool   --model  small:fast\n").unwrap();
        assert_eq!(kind.start, command(&["tool", "--model", "small:fast"]));
    }

    #[test]
    fn a_file_with_no_start_is_refused_with_a_line() {
        let problems = SessionKind::read("claude", "Claude Code.\n\n## resume\n- command: claude --continue\n").unwrap_err();
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].starts_with("claude, line 5: no `## start` section"), "{problems:?}");
    }

    #[test]
    fn an_unknown_key_is_refused_with_its_line() {
        let problems = SessionKind::read("claude", "Claude Code.\n\n## start\n- program: claude\n").unwrap_err();
        assert_eq!(problems, ["claude, line 4: `program` is not something `## start` has (command, login-shell)"]);
        let section = SessionKind::read("claude", "Claude Code.\n\n## start\n- command: claude\n\n## stop\n- command: exit\n").unwrap_err();
        assert_eq!(section, ["claude, line 6: `## stop` is not a section a session kind has (start, resume)"]);
    }

    #[test]
    fn an_empty_command_is_refused_with_its_line() {
        let problems = SessionKind::read("claude", "Claude Code.\n\n## start\n- command:\n").unwrap_err();
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].starts_with("claude, line 4: `command` is empty"), "{problems:?}");
        let nothing = SessionKind::read("claude", "Claude Code.\n\n## start\n").unwrap_err();
        assert!(nothing[0].starts_with("claude, line 3: `## start` is empty"), "{nothing:?}");
    }

    #[test]
    fn a_command_written_for_a_shell_is_refused() {
        for written in ["claude -p \"hello there\"", "sh -c 'ls'", "a\\ b"] {
            let problems = SessionKind::read("odd", &format!("Odd.\n\n## start\n- command: {written}\n")).unwrap_err();
            assert!(problems[0].starts_with("odd, line 4: `command` is split at its spaces"), "{problems:?}");
        }
        let valued = SessionKind::read("shell", "A shell.\n\n## start\n- login-shell: zsh\n").unwrap_err();
        assert_eq!(valued, ["shell, line 4: `login-shell` takes no value: the machine chooses its shell"]);
    }

    #[test]
    fn every_mistake_is_said_at_once_each_with_its_line() {
        let text = "## start\n- command: claude\n- login-shell\n  - deep: x\n\n## resume\n- command:\n\n## resume\n";
        let problems = SessionKind::read("bad", text).unwrap_err();
        let lines: Vec<&str> = problems.iter().map(|problem| problem.split(':').next().unwrap()).collect();
        // Line 9: the outline's own (a section twice). Line 3: a second program.
        // Line 7: the empty command. Line 1: nothing says what it is.
        assert_eq!(lines, ["bad, line 9", "bad, line 3", "bad, line 7", "bad, line 1"], "{problems:?}");
    }
}
