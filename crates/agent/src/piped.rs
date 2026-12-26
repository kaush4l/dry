//! Programs that stay on this computer with plain pipes: a program is
//! started under a name, told a line at a time, and listened to a line at
//! a time (the core's `machine/piped.rs` says what each ask means). An MCP
//! server is run this way.
//!
//! ```text
//!                         ┌──────────────── one kept program ─────────────────┐
//!   Ask::Tell   ─► a queue ┼─► writing thread ─► its input   ─► the program    │
//!   Ask::Listen ◄─ a queue ┼◄─ reading thread ◄─ its output  ◄─ (python3 ...)  │
//!                  kept    ┼◄─ reading thread ◄─ its errors: the last of them  │
//!                         └───────────────────────────────────────────────────┘
//!   KEPT: every such program of this process, each under (session key, name)
//! ```
//!
//! Why one list for the whole program: as for the terminals (`ptys.rs`). A
//! `NativeMachine` is made for one call and gone after it; the program
//! must outlive the call that started it. A machine finds its own by its
//! session key (the instance's id) and the program's name.
//!
//! The environment is the one a command gets (`terminal.rs`): only the few
//! plain variables in `PASSED_ON`, so the model's key and every other
//! secret of this program are not handed on; plus the variables the start
//! names, which the engine's file lists by name. A name this program has
//! no value for is passed over. This is the opposite of a terminal
//! (`ptys.rs`), which is the person's own shell with all they have.
//!
//! Where it starts: the machine's work folder. That is only where it
//! starts: it runs as the person and can go anywhere they can, which is
//! why a host asks the person before it hands this file a start.
//!
//! Waiting. `Listen` waits for a line with no time limit, as a command is
//! waited for: only the job's stop flag, or the program's end, ends the
//! wait. A line is at most `MOST_LINE` bytes; a longer one is dropped
//! whole and a note is given in its place, so one line cannot fill memory.
//! While nobody listens, at most `MOST_WAITING` lines are kept; the program
//! then waits to write the next, as it would on any full pipe.
//!
//! Ending. The program is started in a process group of its own, so
//! ending it reaches whatever it started, at every level (a shell, a
//! wrapper script, the interpreter under it). Its input is closed first,
//! which a well-made server takes as the end; a moment later the whole
//! group is killed. The same happens when it is dropped from the list
//! without a kill, so taking one out never leaves it running.
//!
//! What remains:
//! - A program that left its group on purpose (a daemon) is not found.
//! - What a program that ended by itself left running is not found either:
//!   once its end was seen here its process id is free for the system to
//!   give to another program, so nothing is signalled by that number.
//! - `KEPT` is never dropped by Rust when this program ends. A host calls
//!   `kill_all` as it quits. If it cannot (a crash), each program's input
//!   closes with this process, and a server that reads its input ends.
//!
//! (Java: `KEPT` is a static synchronized registry of `Program`s, each
//! with its own lock; `Drop` is `close()`.)

use crate::shell::shell;
use crate::stop::Stop;
use crate::terminal::pass_on_only_the_plain_variables;
use dry_core::machine::piped::{already_runs, has_ended, no_such, start_refused};
use dry_core::machine::{Answer, Ask, Ended, PipedProgram};
use std::io::{BufRead, BufReader, Read, Write};
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::path::Path;
#[cfg(unix)]
use std::process::Command;
use std::process::{Child, ChildStdin, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// The most bytes one line of a program's output may be: 16 MB. A tool's
/// result may hold a picture as text, which is some megabytes.
pub const MOST_LINE: usize = 16 * 1024 * 1024;

/// The most lines kept while nobody listens.
pub const MOST_WAITING: usize = 256;

/// How much of what a program wrote to its errors is kept: the last of it.
const MOST_ERRORS: usize = 4 * 1024;

/// How often a wait looks at the stop flag.
const LOOK_EVERY: Duration = Duration::from_millis(20);

/// How long a program whose input was closed gets to end by itself,
/// before it and what it started are killed.
const TO_END_BY_ITSELF: Duration = Duration::from_millis(100);

/// How long a program whose output ended is waited for to end.
const AFTER_THE_END: Duration = Duration::from_secs(1);

/// Every kept program of this process.
static KEPT: Mutex<Vec<Arc<Program>>> = Mutex::new(Vec::new());

/// The list, held until the guard is dropped. Never held while a program
/// is waited for or killed.
// (A lock is "poisoned" when a thread crashed while holding it. The list
// is still whole then, so it is used as it is.)
fn kept() -> MutexGuard<'static, Vec<Arc<Program>>> {
    KEPT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Answer one ask about a kept program, for the session with this key,
/// whose work folder is `folder`. A wait ends when `stop` is set.
pub fn answer(session: &str, folder: &Path, stop: &Stop, ask: Ask) -> Answer {
    match ask {
        Ask::Start { program, command, passes } => start(session, folder, program, command, passes),
        Ask::Tell { program, line } => match find(session, &program) {
            Some(found) => found.tell(line),
            None => no_such(&program),
        },
        Ask::Listen { program } => match find(session, &program) {
            Some(found) => found.listen(stop),
            None => no_such(&program),
        },
        Ask::Kill { program } => {
            // Taken out first, and killed after the list is let go.
            let taken = take_out(|kept| kept.session == session && kept.name == program);
            if taken.is_empty() { no_such(&program) } else { Answer::Killed }
        }
        Ask::Piped => Answer::Piped { programs: running(session) },
        _ => Answer::Refused { why: "Only programs with plain pipes are kept here: this is not an ask about one.".to_string() },
    }
}

/// The kept programs of one session, in the order they were started.
pub fn running(session: &str) -> Vec<PipedProgram> {
    let of_it: Vec<Arc<Program>> = kept().iter().filter(|kept| kept.session == session).cloned().collect();
    of_it.iter().map(|kept| kept.listed()).collect()
}

/// End every kept program of one session: when its instance is stopped.
/// Gives how many there were.
pub fn kill_session(session: &str) -> usize {
    take_out(|kept| kept.session == session).len()
}

/// End one kept program of a session, by its name.
pub fn kill_one(session: &str, program: &str) {
    take_out(|kept| kept.session == session && kept.name == program);
}

/// End every kept program of every session: when this program quits.
/// Gives how many there were.
pub fn kill_all() -> usize {
    take_out(|_| true).len()
}

/// Take the programs a test holds for out of the list. They are ended when
/// what is given back is dropped, after the list is let go.
fn take_out(of: impl Fn(&Program) -> bool) -> Vec<Arc<Program>> {
    let mut list = kept();
    // (`partition`: two lists, those the test holds for and the rest.)
    let (taken, left) = std::mem::take(&mut *list).into_iter().partition(|kept| of(kept));
    *list = left;
    drop(list);
    for program in &taken {
        program.end();
    }
    taken
}

fn find(session: &str, program: &str) -> Option<Arc<Program>> {
    kept().iter().find(|kept| kept.session == session && kept.name == program).cloned()
}

/// Start a program and keep it. One that ended gives its name up; one that
/// still runs keeps it.
fn start(session: &str, folder: &Path, program: String, command: String, passes: Vec<String>) -> Answer {
    if let Some(refused) = start_refused(&program, &command, &passes) {
        return refused;
    }
    if let Some(before) = find(session, &program) {
        if before.ended_now().is_none() {
            return already_runs(&program);
        }
        take_out(|kept| kept.session == session && kept.name == program);
    }
    match Program::start(session, folder, &program, &command, &passes) {
        Ok(started) => {
            let process = started.process;
            kept().push(Arc::new(started));
            Answer::Started { process }
        }
        Err(why) => Answer::Refused { why },
    }
}

/// One kept program: the process, and the threads at its pipes.
struct Program {
    session: String,
    name: String,
    command: String,
    process: u32,
    child: Mutex<Child>,
    /// What it is told goes to the writing thread through this. `None`
    /// once its input was closed.
    told: Mutex<Option<Sender<String>>>,
    /// The lines it wrote, from the reading thread. One listener at a time.
    lines: Mutex<Receiver<String>>,
    /// The last of what it wrote to its errors.
    errors: Arc<Mutex<Vec<u8>>>,
    /// How it ended, once that was seen.
    // (Where both are held, this lock is taken before `child`'s.)
    ended: Mutex<Option<Ended>>,
    /// It was ended from here (`end`), which is done once.
    closed: AtomicBool,
}

impl Program {
    fn start(session: &str, folder: &Path, name: &str, command: &str, passes: &[String]) -> Result<Program, String> {
        let mut shell = shell(command).map_err(|why| format!("{name}: not started: {why}"))?;
        shell.current_dir(folder).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        pass_on_only_the_plain_variables(&mut shell);
        // The variables named for it, as this program has them. No value is
        // ever in the ask: it is read here, and goes nowhere but to the program.
        for variable in passes {
            if let Some(value) = std::env::var_os(variable) {
                shell.env(variable, value);
            }
        }
        // A group of its own, so ending it reaches everything it started.
        // (Windows has no such groups, and no program gets this far there.)
        #[cfg(unix)]
        shell.process_group(0);
        let mut child = shell.spawn().map_err(|problem| format!("{name}: the shell did not start: {problem}."))?;
        let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (Some(input), Some(output), Some(errors_out)) = pipes else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("{name}: its pipes could not be opened."));
        };
        let (told, to_write) = channel();
        std::thread::spawn(move || keep_writing(input, to_write));
        let (wrote, lines) = sync_channel(MOST_WAITING);
        std::thread::spawn(move || keep_reading(output, wrote));
        let errors = Arc::new(Mutex::new(Vec::new()));
        let keeping = Arc::clone(&errors);
        std::thread::spawn(move || keep_the_last_errors(errors_out, &keeping));
        Ok(Program {
            session: session.to_string(),
            name: name.to_string(),
            command: command.to_string(),
            process: child.id(),
            child: Mutex::new(child),
            told: Mutex::new(Some(told)),
            lines: Mutex::new(lines),
            errors,
            ended: Mutex::new(None),
            closed: AtomicBool::new(false),
        })
    }

    /// Hand a line to the writing thread. This never waits for the program
    /// to read it: one that reads nothing would hold the call for ever.
    fn tell(&self, line: String) -> Answer {
        if self.ended_now().is_some() {
            return has_ended(&self.name);
        }
        let told = self.told.lock().unwrap_or_else(PoisonError::into_inner);
        match told.as_ref().map(|told| told.send(line)) {
            Some(Ok(())) => Answer::Told,
            // The writing thread is gone: the program closed its input.
            _ => has_ended(&self.name),
        }
    }

    /// The next line it wrote, waited for until the stop flag is set or
    /// the program's output ends.
    fn listen(&self, stop: &Stop) -> Answer {
        let lines = self.lines.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if stop.stopped() {
                return Answer::Refused { why: format!("{}: the person stopped the wait for its next line.", self.name) };
            }
            match lines.recv_timeout(LOOK_EVERY) {
                Ok(line) => return Answer::Line { line },
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Answer::Over { ended: self.ended_after_its_output(), errors: self.last_errors() },
            }
        }
    }

    /// How the program ended, if it has. Never waits.
    fn ended_now(&self) -> Option<Ended> {
        let mut ended = self.ended.lock().unwrap_or_else(PoisonError::into_inner);
        if ended.is_none()
            && let Ok(Some(status)) = self.child.lock().unwrap_or_else(PoisonError::into_inner).try_wait()
        {
            *ended = Some(ended_by(status));
        }
        *ended
    }

    /// How the program ended, now that its output has: waited for a
    /// moment. One that closed its output and runs on can answer nothing
    /// more, so it is ended here.
    fn ended_after_its_output(&self) -> Ended {
        let until = Instant::now() + AFTER_THE_END;
        loop {
            if let Some(ended) = self.ended_now() {
                return ended;
            }
            if Instant::now() >= until {
                self.end();
                return self.ended_now().unwrap_or(Ended::Signal);
            }
            std::thread::sleep(LOOK_EVERY);
        }
    }

    /// The last of what it wrote to its errors, as text.
    fn last_errors(&self) -> String {
        // The reading thread may be a moment behind the program's end.
        std::thread::sleep(LOOK_EVERY);
        String::from_utf8_lossy(&self.errors.lock().unwrap_or_else(PoisonError::into_inner)).to_string()
    }

    fn listed(&self) -> PipedProgram {
        PipedProgram { program: self.name.clone(), command: self.command.clone(), process: self.process, ended: self.ended_now() }
    }

    /// End the program and whatever it started: its input is closed, it
    /// gets a moment to end by itself, and then its whole group is killed.
    /// Done twice, the second does nothing.
    fn end(&self) {
        // (`swap`: set it, and say what it was before.)
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        // (`take`: the sender is dropped, which ends the writing thread,
        // which closes the program's input.)
        self.told.lock().unwrap_or_else(PoisonError::into_inner).take();
        // One whose end was already seen is signalled no more: the system
        // has let its process id go, and by now that number may be another
        // program's. What it started and left behind is not found then.
        if self.ended.lock().unwrap_or_else(PoisonError::into_inner).is_some() {
            return;
        }
        std::thread::sleep(TO_END_BY_ITSELF);
        // The group is killed whether or not the program itself has ended
        // in that moment: what it started may still run, and until it is
        // waited for below its process id is still its own. The answer is
        // let go: a group with nothing left in it is no problem.
        // (`--`: what follows is no flag; a negative number names a group.)
        #[cfg(unix)]
        let _ = Command::new("kill").args(["-KILL", "--", &format!("-{}", self.process)]).stdout(Stdio::null()).stderr(Stdio::null()).status();
        let mut ended = self.ended.lock().unwrap_or_else(PoisonError::into_inner);
        let mut child = self.child.lock().unwrap_or_else(PoisonError::into_inner);
        #[cfg(not(unix))]
        let _ = child.kill();
        if ended.is_none()
            && let Ok(status) = child.wait()
        {
            *ended = Some(ended_by(status));
        }
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        self.end();
    }
}

/// How an exit status ended the program.
fn ended_by(status: ExitStatus) -> Ended {
    match status.code() {
        Some(code) => Ended::Code(code),
        None => Ended::Signal,
    }
}

/// Write each line told to the program's input, with its line break, until
/// nothing more will be told or the program reads no more.
fn keep_writing(mut input: ChildStdin, told: Receiver<String>) {
    for line in told {
        let written = input.write_all(line.as_bytes()).and_then(|()| input.write_all(b"\n")).and_then(|()| input.flush());
        if written.is_err() {
            return;
        }
    }
    // (`input` is dropped here, which closes the program's input.)
}

/// Read the program's output a line at a time into the queue, until the
/// output ends or nobody will listen any more.
fn keep_reading(output: impl Read, wrote: SyncSender<String>) {
    let mut output = BufReader::new(output);
    loop {
        let line = match read_a_line(&mut output, MOST_LINE) {
            Some(line) => line,
            None => return,
        };
        // (`send` waits while the queue is full; it fails when the
        // program was taken out of the list.)
        if wrote.send(line).is_err() {
            return;
        }
    }
}

/// The next line of an output, without its line break, or `None` at its
/// end. A line longer than `most` bytes is read to its end and dropped,
/// and a note stands in for it.
fn read_a_line(output: &mut impl BufRead, most: usize) -> Option<String> {
    let mut line = Vec::new();
    // (`take`: read at most this many bytes, so a line without end cannot
    // fill memory.)
    let read = output.by_ref().take(most as u64 + 1).read_until(b'\n', &mut line).ok()?;
    if read == 0 {
        return None;
    }
    if line.last() != Some(&b'\n') && line.len() > most {
        // Too long: the rest of the line is read and let go.
        let mut total = line.len();
        loop {
            line.clear();
            let more = output.by_ref().take(64 * 1024).read_until(b'\n', &mut line).ok()?;
            total += more;
            if more == 0 || line.last() == Some(&b'\n') {
                return Some(format!("[a line of {total} bytes was dropped: the most one line may be is {most}]"));
            }
        }
    }
    while matches!(line.last(), Some(b'\n' | b'\r')) {
        line.pop();
    }
    // Bytes that are not text show as `�`; a JSON line is always text.
    Some(String::from_utf8_lossy(&line).to_string())
}

/// Read the program's errors until they end, keeping the last of them.
fn keep_the_last_errors(mut errors: impl Read, kept: &Mutex<Vec<u8>>) {
    let mut chunk = [0u8; 4096];
    loop {
        let size = match errors.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(size) => size,
        };
        let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.extend_from_slice(&chunk[..size]);
        if kept.len() > MOST_ERRORS {
            let extra = kept.len() - MOST_ERRORS;
            kept.drain(..extra);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_read_without_its_line_break_and_one_too_long_is_dropped_whole() {
        let mut output = std::io::Cursor::new(b"one\r\ntwo\n\nlast".to_vec());
        let mut lines = Vec::new();
        while let Some(line) = read_a_line(&mut output, 100) {
            lines.push(line);
        }
        assert_eq!(lines, ["one", "two", "", "last"]);

        // The most a line may be is 10 bytes here: one of exactly 10 is kept.
        let long = format!("0123456789\n{}\nafter\n", "x".repeat(200_000));
        let mut output = std::io::Cursor::new(long.into_bytes());
        assert_eq!(read_a_line(&mut output, 10).unwrap(), "0123456789");
        assert_eq!(read_a_line(&mut output, 10).unwrap(), "[a line of 200001 bytes was dropped: the most one line may be is 10]");
        // What follows the long line is read as it is.
        assert_eq!(read_a_line(&mut output, 10).unwrap(), "after");
        assert_eq!(read_a_line(&mut output, 10), None);
    }
}
