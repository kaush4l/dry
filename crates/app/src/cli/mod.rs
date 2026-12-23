//! The command line: what `dry` does when it is given a command instead of
//! opening a window. No window is made and no toolkit is started: these
//! run in a terminal, on a server, or from a script, and everything the
//! window does to what a host runs can be done with them.
//!
//! ```text
//!   words after `dry` ──► parse.rs ──► a Command ──┬─ help ──► help.rs: printed
//!        (no host asked)   └─► Wrong: its sentence ├─ serve, quit ──► serve.rs, quit.rs: the host itself
//!                                                  ├─ mcp ──► mcp.rs: an MCP server on stdin and stdout; each of its tools is a command below
//!                                                  └─ every other ──► reach.rs: the host of ./state
//!                                                         │              └─ none runs: start one, or refuse (the one rule)
//!                                                         ▼
//!                             new.rs  ls.rs  send.rs  read.rs  wait.rs  stop.rs  streams.rs  pair.rs  call.rs
//!                                  each asks the host over TLS on 127.0.0.1 (`dry_client::LocalHost`)
//!                                  and says what it answered: words, or with --json its own JSON
//! ```
//!
//! | file         | commands                         | asks the host |
//! |--------------|----------------------------------|---------------|
//! | `serve.rs`   | `serve`, `serve --detached`      | is one: a host with no window |
//! | `quit.rs`    | `quit`                           | `POST /v1/quit` |
//! | `new.rs`     | `new`                            | the tools `start_session`, `start_instance`, `say_to_instance` |
//! | `ls.rs`      | `ls`                             | `GET /v1/sessions`, `GET /v1/instances` |
//! | `send.rs`    | `send`, `key`                    | `POST /v1/sessions/{id}/keys`; `say_to_instance` |
//! | `read.rs`    | `read`                           | `GET /v1/sessions/{id}/screen`; `GET /v1/instances/{id}` |
//! | `wait.rs`    | `wait`                           | `POST /v1/wait`, 30 seconds at a time |
//! | `stop.rs`    | `stop`, `rm`                     | `POST /v1/sessions/{id}/stop`, `/remove`; `stop_instance` |
//! | `streams.rs` | `follow`, `events`               | the streams `GET /v1/sessions/{id}/output`, `GET /v1/events` |
//! | `pair.rs`    | `pair`, `devices`, `devices rm`  | the tool `pair_device`, then `GET /v1/pairing`; `GET /v1/devices`; the tool `forget_device` |
//! | `qr.rs`      | (`pair --qr`)                    | nobody: the QR picture of a link, as lines of half blocks |
//! | `web.rs`     | `web status`, `web fetch`        | nobody, for the fetch itself: this program fetches the page for phones into `state/web/`; then the tool `web_client`, when a host runs |
//! | `call.rs`    | `call`                           | `POST /v1/call`: any tool |
//! | `mcp.rs`     | `mcp`                            | what `new`, `ls`, `send`, `key`, `read`, `wait` and `stop` ask, one for each tool an agent calls |
//!
//! | exit code | means |
//! |-----------|-------|
//! | 0         | done |
//! | 1         | refused or failed, or called wrong: why is said |
//! | 2         | timed out |
//! | 3         | no host runs the state here |
//!
//! The one rule for a folder no host runs (`reach.rs`): a command that
//! makes or drives something (`new`, `send`, `key`, `wait`, `call`) starts
//! a host in the background, as `dry serve --detached` does, and says so in
//! one line on stderr; every other command refuses with code 3. No command
//! reads or writes the state's documents itself: a host would not notice
//! what was written behind its back, and only a host has a screen to read.
//! (`web` needs no host: the page it fetches is no document, a folder of
//! files in `state/web/` that a host looks for at every look.)
//!
//! What a command prints on stdout is its result and nothing else: plain
//! words, or with `--json` one JSON object (a line each for the two that
//! follow a stream), in the shape the host's server writes it. Everything
//! said about how it went is on stderr. The host's token is in neither:
//! nothing here prints it, and no sentence is made from it.
//!
//! A command finds the host through the file the host writes in the state
//! folder (`hosting/local.rs`): the port, the pin of its key, a token.
//!
//! The window's own flags (`--call`, `--tools`, `--check`, `--page`) are
//! not commands: they are read in `main.rs`, as they were.

mod call;
mod help;
#[cfg(test)]
mod hosted;
mod ls;
mod mcp;
mod new;
mod pair;
mod parse;
mod qr;
mod quit;
mod reach;
mod read;
mod send;
mod serve;
mod stop;
mod streams;
mod wait;
mod web;
mod words;

use std::io::Write;
use std::path::Path;

use parse::Command;
use serde::Serialize;

use crate::state;

/// The exit codes: the whole table.
pub const DONE: i32 = 0;
pub const REFUSED: i32 = 1;
pub const TIMED_OUT: i32 = 2;
pub const NO_HOST: i32 = 3;

/// A command that did not do what was asked: its exit code, and the
/// sentence for stderr.
#[derive(Clone, Debug, PartialEq)]
pub struct Failed {
    pub code: i32,
    pub sentence: String,
}

impl Failed {
    /// The host refused, something failed, or the command was called wrong.
    // (`impl Into<String>`: any text, a `&str` or a `String`, is taken.)
    pub fn refused(sentence: impl Into<String>) -> Failed {
        Failed { code: REFUSED, sentence: sentence.into() }
    }

    pub fn timed_out(sentence: impl Into<String>) -> Failed {
        Failed { code: TIMED_OUT, sentence: sentence.into() }
    }

    pub fn no_host(sentence: impl Into<String>) -> Failed {
        Failed { code: NO_HOST, sentence: sentence.into() }
    }

    /// Whoever read this program's output went away (`dry events | head`):
    /// there is nobody to tell, and nothing went wrong.
    fn nobody_reads() -> Failed {
        Failed { code: DONE, sentence: String::new() }
    }
}

/// Where a command says things: its result, and notes about how it went.
/// (The program's stdout and stderr; a test gives two lists of bytes.)
pub struct Says<'a> {
    pub result: &'a mut dyn Write,
    pub notes: &'a mut dyn Write,
}

impl Says<'_> {
    /// One line of the result.
    pub fn line(&mut self, text: &str) -> Result<(), Failed> {
        self.bytes(format!("{text}\n").as_bytes())
    }

    /// The result as one JSON object on a line.
    pub fn json<T: Serialize>(&mut self, value: &T) -> Result<(), Failed> {
        let written = serde_json::to_string(value).map_err(|problem| Failed::refused(format!("The answer could not be written as JSON: {problem}")))?;
        self.line(&written)
    }

    /// Bytes of the result, as they are, written at once (not kept until
    /// a line ends: what is followed is shown as it comes).
    pub fn bytes(&mut self, bytes: &[u8]) -> Result<(), Failed> {
        let written = self.result.write_all(bytes).and_then(|()| self.result.flush());
        written.map_err(|problem| match problem.kind() {
            std::io::ErrorKind::BrokenPipe => Failed::nobody_reads(),
            _ => Failed::refused(format!("The output could not be written: {problem}")),
        })
    }

    /// A line about how it went, beside the result. (Not being able to
    /// say it is no reason to fail.)
    pub fn note(&mut self, text: &str) {
        let _ = writeln!(self.notes, "{text}");
    }
}

/// Run `arguments` as a command, and give its exit code; `None` when they
/// are not a command, and the window's own flags are read instead: no
/// word at all, or a first word that is a flag (`--check`), but for the
/// one that asks for help.
pub fn run(arguments: &[String]) -> Option<i32> {
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let first = words.first()?;
    if first.starts_with('-') && !matches!(*first, "--help" | "-h") {
        return None;
    }
    let command = match parse::parse(&words) {
        Ok(command) => command,
        Err(wrong) => {
            eprintln!("{}", wrong.said());
            return Some(REFUSED);
        }
    };
    Some(carry_out(&command))
}

/// Do one command, in the state folder here, saying things to the terminal.
fn carry_out(command: &Command) -> i32 {
    let folder = Path::new(state::FOLDER);
    match command {
        Command::Help(None) => print!("{}", help::all()),
        Command::Help(Some(topic)) => print!("{}", help::of(topic)),
        Command::Serve(how) => return serve::serve(*how),
        Command::Quit => return quit::quit(),
        Command::Mcp { from, config: true } => print!("{}", mcp::config(from.as_deref())),
        Command::Mcp { from, config: false } => return mcp::run(from.as_deref(), folder),
        asks_the_host => {
            // (`lock`: this program's stdout and stderr, held for the whole
            // command, so each write goes straight out.)
            let (mut result, mut notes) = (std::io::stdout().lock(), std::io::stderr().lock());
            let mut says = Says { result: &mut result, notes: &mut notes };
            if let Err(failed) = ask_the_host(asks_the_host, folder, &mut says) {
                if !failed.sentence.is_empty() {
                    says.note(&failed.sentence);
                }
                return failed.code;
            }
        }
    }
    DONE
}

/// Do a command that asks the host of `folder`: find it by the one rule,
/// then hand over to the command's own file.
pub fn ask_the_host(command: &Command, folder: &Path, says: &mut Says) -> Result<(), Failed> {
    // The one command that works with a host or without one.
    if let Command::Web { asked, json } = command {
        return web::web(folder, *asked, *json, says);
    }
    let host = reach::host(folder, reach::with_none(command), says)?;
    match command {
        Command::New { what, json } => new::new(&host, folder, what, *json, says),
        Command::Ls { json } => ls::ls(&host, *json, says),
        Command::Send { id, text, no_return, json } => send::send(&host, folder, id, text, *no_return, *json, says),
        Command::Key { id, bytes, json } => send::key(&host, id, bytes, *json, says),
        Command::Read { id, lines, json } => read::read(&host, id, *lines, *json, says),
        Command::Wait { id, until, seconds, json } => wait::wait(&host, id, until, *seconds, *json, says),
        Command::Stop { id, json } => stop::stop(&host, folder, id, *json, says),
        Command::Rm { id, json } => stop::remove(&host, id, *json, says),
        Command::Events => streams::events(&host, folder, says),
        Command::Follow { id, json } => streams::follow(&host, folder, id, *json, says),
        Command::Pair { close, json } => pair::pair(&host, folder, *close, *json, says),
        Command::PairAs { qr, grant, by_address, json } => pair::pair_as(&host, folder, pair::Asked { qr: *qr, grant: *grant, by_address: *by_address, waits: pair::WAITS }, *json, says),
        Command::Devices { json } => pair::devices(&host, *json, says),
        Command::ForgetDevice { id, json } => pair::forget(&host, folder, id, *json, says),
        Command::Call { tool, arguments, json } => call::call(&host, folder, tool, arguments, *json, says),
        // Done before any host is asked (`carry_out`, and above).
        Command::Help(_) | Command::Serve(_) | Command::Quit | Command::Mcp { .. } | Command::Web { .. } => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(given: &[&str]) -> Vec<String> {
        given.iter().map(|word| word.to_string()).collect()
    }

    #[test]
    fn only_a_command_is_run_here_and_one_called_wrong_says_how_it_is_called() {
        // The window's own flags, and no words at all, are not commands.
        assert_eq!(run(&words(&[])), None);
        assert_eq!(run(&words(&["--check"])), None);
        assert_eq!(run(&words(&["--call", "serve"])), None);
        assert_eq!(run(&words(&["--page", "help"])), None);
        assert_eq!(run(&words(&["--tools"])), None);
        // Called wrong: nothing is started, and the code says so.
        assert_eq!(run(&words(&["serve", "--window"])), Some(REFUSED));
        assert_eq!(run(&words(&["serve", "--detached", "more"])), Some(REFUSED));
        assert_eq!(run(&words(&["quit", "now"])), Some(REFUSED));
        assert_eq!(run(&words(&["frobnicate"])), Some(REFUSED));
        assert_eq!(run(&words(&["wait", "shell-1", "--ended", "--reply"])), Some(REFUSED));
        // Help is a command, by its word and by its flag.
        assert_eq!(run(&words(&["help"])), Some(DONE));
        assert_eq!(run(&words(&["--help"])), Some(DONE));
        assert_eq!(run(&words(&["wait", "--help"])), Some(DONE));
    }

    #[test]
    fn the_result_is_written_as_it_comes_and_a_reader_that_went_away_is_no_failure() {
        let (mut result, mut notes) = (Vec::new(), Vec::new());
        let mut says = Says { result: &mut result, notes: &mut notes };
        says.line("shell-1").unwrap();
        says.json(&serde_json::json!({ "done": "Typed." })).unwrap();
        says.bytes(b"\x1b[1mraw\x1b[0m").unwrap();
        says.note("a note");
        assert_eq!(result, b"shell-1\n{\"done\":\"Typed.\"}\n\x1b[1mraw\x1b[0m");
        assert_eq!(notes, b"a note\n");

        /// Something to write to whose reader is gone.
        struct Closed;
        impl Write for Closed {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let mut says = Says { result: &mut Closed, notes: &mut notes };
        assert_eq!(says.line("more"), Err(Failed { code: DONE, sentence: String::new() }));
    }
}
