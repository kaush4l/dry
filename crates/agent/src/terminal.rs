//! The terminal tool: runs one shell command in the instance's folder.
//!
//! ```text
//!   { "command": "wc -l notes.txt" }
//!        │  the person is asked first (the card is `asking`)
//!        ▼
//!   sh -c "wc -l notes.txt"     working folder: the instance's folder
//!        │                      environment: only the variables in PASSED_ON
//!        │  output and errors, together, in the order they came;
//!        │  only the last part is kept, so a long output cannot fill memory
//!        ▼
//!   "       3 notes.txt\n[exit 0]"     exit 0: Ok, anything else: Err
//! ```
//!
//! It lives here, not in the core, because it needs the machine itself: a
//! browser page has no shell. The command reaches the disk directly, not
//! through the `Folder`, which is why the person is asked.
//!
//! The runner itself is `run_in`, and it has two callers: this tool, and
//! the native machine (`machine.rs`), which answers the core's `run-command`
//! tool with it. So both run a command the same way: the same environment,
//! the same stop, the same cut of a long output. Everything below is true
//! of both.
//!
//! What it does NOT confine. The folder is only where the command starts.
//! A command runs as the person, with all of the person's rights: it can
//! read and change any file the person can (`cd ..`, `~/.ssh`), use the
//! network, start programs that keep running after it ends, change shell
//! startup files, crontab or login items, and use the terminal itself
//! (`sudo` within a few minutes of the person's own use runs without a
//! password). A yes to a command is also a yes to every file the engine
//! wrote before it without asking: `sh build.sh` or `cargo test` runs
//! whatever `write` put there. The person reading the command is the only
//! guard; `--yes` removes it.
//!
//! The environment. A command is started with only the few plain variables
//! in `PASSED_ON`, so a command that lists its environment (`env`) does
//! not see the model's key or any other secret of this program. That is
//! all it does. It does not hide the key from a command that looks for it:
//! running as the person, a command can read this program's own
//! environment (`ps -wwE -p $PPID` on a Mac), and any file the key is kept
//! in. The real protection is the person reading each command before it runs.
//!
//! Stopping: there is no time limit. The `Stop` flag ends the command (the
//! app's stop button): the shell is paused, every program it started
//! directly is killed (the parts of a pipeline, the one running now, one
//! it put in the background), then the shell itself. A program started one
//! level further down (by a script the command ran) is not reached. In the
//! terminal program Ctrl-C ends the command and dry-agent together, since
//! both get the signal. The run was saved when the person allowed the
//! call, so when it is opened again that call is closed as "may have run",
//! and is not run a second time.

use crate::shell::shell;
use crate::stop::Stop;
use dry_core::engine::{Card, Folder, MOST_BACK, Takes, Tool};
use dry_core::machine::Ended;
use serde_json::Value;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// How much of the output is kept: a little under the most a tool gives
/// back, so the exit line and the notes about the cut always fit.
const MOST_KEPT: usize = MOST_BACK - 400;

/// The only environment variables a command is started with. The model's
/// key is not among them, so it is not handed to the command; a command
/// that looks for it can still find it (see the top of this file).
const PASSED_ON: [&str; 6] = ["PATH", "HOME", "USER", "LANG", "TERM", "TMPDIR"];

/// How long the output is still read after the shell ended, for a program
/// it left running in the background that still holds the output open.
const AFTER_THE_END: Duration = Duration::from_secs(1);

/// How often the running command is looked at: has it ended, was it stopped.
const LOOK_EVERY: Duration = Duration::from_millis(20);

/// Runs shell commands in one folder.
pub struct Terminal {
    folder: PathBuf,
    stop: Stop,
}

/// What was read of the output: the last bytes only, and how many in all.
#[derive(Debug, Default)]
struct Kept {
    last: Vec<u8>,
    total: usize,
}

impl Terminal {
    /// A terminal whose commands run in this folder, and end when `stop` is set.
    pub fn new(folder: &Path, stop: Stop) -> Terminal {
        Terminal { folder: folder.to_path_buf(), stop }
    }
}

impl Tool for Terminal {
    fn name(&self) -> &'static str {
        "terminal"
    }

    fn card(&self) -> Card {
        Card::of_text(
            self.name(),
            "Runs one shell command in the folder and gives back its output and errors, then its exit code. The person is asked first. A long output keeps its end, where errors are.",
            &[Takes { name: "command", about: "The command, as typed in a terminal: wc -l notes.txt", required: true }],
        )
        .asking()
    }

    /// Run the command. The `Folder` is not used: the command reaches the
    /// disk itself (see the top of this file).
    fn run(&self, with: &Value, _folder: &mut dyn Folder) -> Result<String, String> {
        let command = with["command"].as_str().unwrap_or_default();
        if command.trim().is_empty() {
            return Err("terminal: give the command to run.".to_string());
        }
        let (output, ended) = run_in(&self.folder, command, &self.stop).map_err(|why| format!("terminal: {why}"))?;
        let shown = format!("{output}{}", ended.line());
        if ended.worked() { Ok(shown) } else { Err(shown) }
    }
}

/// Run one shell command in a folder and wait for it, or for the stop flag:
/// its output and errors as one text (ending in a line break, only its last
/// part kept), and how it ended. `Err` when it could not be run at all.
pub fn run_in(folder: &Path, command: &str, stop: &Stop) -> Result<(String, Ended), String> {
    let mut shell = shell(command)?;
    pass_on_only_the_plain_variables(&mut shell);
    waited_for(shell, folder, false, stop)
}

/// The same for a command of the person's own that is given values: each is a variable of it, so none of them is ever
/// read as a part of the command. `passes`: the names of more of this program's variables that it gets. It has a group
/// of its own, so that a stop ends whatever it began, however deep.
pub fn run_with(folder: &Path, command: &str, given: &[(String, String)], passes: &[String], stop: &Stop) -> Result<(String, Ended), String> {
    let mut shell = shell(command)?;
    pass_on_only_the_plain_variables(&mut shell);
    shell.envs(passes.iter().filter_map(|name| Some((name, std::env::var_os(name)?))));
    shell.envs(given.iter().map(|(name, value)| (name, value)));
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut shell, 0);
    waited_for(shell, folder, cfg!(unix), stop)
}

/// Starts the shell in the folder and waits for it. `leads`: it has a process group of its own.
fn waited_for(mut shell: Command, folder: &Path, leads: bool, stop: &Stop) -> Result<(String, Ended), String> {
    // One pipe for both output and errors, so they read in the order the
    // command wrote them, as in a terminal.
    let (reading, writing) = std::io::pipe().map_err(|problem| format!("no pipe for the output: {problem}."))?;
    let for_errors = writing.try_clone().map_err(|problem| format!("no pipe for the errors: {problem}."))?;
    shell.current_dir(folder).stdin(Stdio::null()).stdout(writing).stderr(for_errors);
    let child = shell.spawn().map_err(|problem| format!("the shell did not start: {problem}."))?;
    // The `Command` still holds the pipe's writing ends; until it is gone,
    // reading would wait forever for an end that never comes.
    drop(shell);

    // The output is read on a second thread, so the wait below can end
    // even when a background program keeps the pipe open.
    let kept = Arc::new(Mutex::new(Kept::default()));
    let reader = start_reading(reading, Arc::clone(&kept));
    let mut running = Running { child, leads };
    let ended = running.wait_or_stop(stop)?;
    let still_running = !wait_a_little_for(&reader);

    let mut output = output_text(&kept);
    if still_running {
        output.push_str("[a program the command started is still running; what it writes later is not shown]\n");
    }
    Ok((output, ended))
}

/// Give the command only the variables in `PASSED_ON`, as this program has them.
pub(crate) fn pass_on_only_the_plain_variables(shell: &mut Command) {
    shell.env_clear();
    for name in PASSED_ON {
        if let Some(value) = std::env::var_os(name) {
            shell.env(name, value);
        }
    }
}

/// A running command. When it is dropped before it ended (the run was
/// abandoned, or a problem returned early), the command is killed.
// (Java: like a resource in try-with-resources; `Drop` below is its `close()`.)
struct Running {
    child: Child,
    /// It has a process group of its own, with all it started.
    leads: bool,
}

impl Running {
    /// Wait until the command ends, or until the stop flag is set, which kills it.
    fn wait_or_stop(&mut self, stop: &Stop) -> Result<Ended, String> {
        loop {
            if stop.stopped() {
                self.kill();
                return Ok(Ended::Stopped);
            }
            match self.child.try_wait() {
                Ok(Some(status)) => return Ok(ended_by(status)),
                Ok(None) => std::thread::sleep(LOOK_EVERY),
                Err(problem) => return Err(format!("the command could not be waited for: {problem}.")),
            }
        }
    }

    /// Kill the command, and every program the shell started directly, and
    /// wait for the shell to be gone. Killing the shell alone would leave
    /// the other parts of a pipeline (`sleep 30 | cat`) running.
    ///
    /// The cost: a program the person meant to leave running (`server &`)
    /// is a program the shell started too, so a stop ends it as well.
    /// Without a stop, nothing is killed.
    ///
    /// Why not a process group of its own, which would reach every level:
    /// Ctrl-C reaches only the terminal's own group, so a command in another
    /// group would keep running after Ctrl-C ended dry-agent.
    ///
    /// The steps use the system's `kill` and `pkill` commands, since this
    /// program has no other way to signal a process. Each answer is let go:
    /// a program that already ended cannot be killed, and that is no problem.
    fn kill(&mut self) {
        let shell = self.child.id().to_string();
        if self.leads {
            let _ = Command::new("kill").args(["-KILL", "--", &format!("-{shell}")]).stderr(Stdio::null()).status();
        }
        // Paused first, so the shell cannot start the next program of its
        // list while its children are being ended.
        let _ = Command::new("kill").args(["-STOP", &shell]).status();
        // (`pkill -P`: signal every process whose parent is the shell.)
        let _ = Command::new("pkill").args(["-KILL", "-P", &shell]).status();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // (`Ok(None)`: the command has not ended yet.)
        if let Ok(None) = self.child.try_wait() {
            self.kill();
        }
    }
}

/// How an exit status ended the command.
fn ended_by(status: ExitStatus) -> Ended {
    match status.code() {
        Some(code) => Ended::Code(code),
        None => Ended::Signal,
    }
}

/// Start a thread that reads the output into `kept` until the pipe ends.
// (`move ||`: the thread takes `reading` and `kept` with it, as its own.)
fn start_reading(mut reading: impl Read + Send + 'static, kept: Arc<Mutex<Kept>>) -> JoinHandle<()> {
    std::thread::spawn(move || keep_reading(&mut reading, &kept))
}

/// Read until the pipe ends, keeping only the last `MOST_KEPT` bytes.
fn keep_reading(reading: &mut impl Read, kept: &Mutex<Kept>) {
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        // A pipe that cannot be read any more is the end of the output.
        let size = match reading.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(size) => size,
        };
        // (`lock`: wait until no other thread holds `kept`, then hold it. It
        // fails only when a thread holding it crashed; then reading stops.)
        let Ok(mut kept) = kept.lock() else {
            return;
        };
        kept.total += size;
        kept.last.extend_from_slice(&chunk[..size]);
        if kept.last.len() > MOST_KEPT {
            let extra = kept.last.len() - MOST_KEPT;
            kept.last.drain(..extra);
        }
    }
}

/// Wait up to `AFTER_THE_END` for the reading thread to reach the end of
/// the output. True when it did.
fn wait_a_little_for(reader: &JoinHandle<()>) -> bool {
    let deadline = Instant::now() + AFTER_THE_END;
    while !reader.is_finished() && Instant::now() < deadline {
        std::thread::sleep(LOOK_EVERY);
    }
    reader.is_finished()
}

/// The output read so far, as text, ending in a line break, with a note in
/// front when its start was cut.
fn output_text(kept: &Mutex<Kept>) -> String {
    let Ok(kept) = kept.lock() else {
        return "[the output was lost]\n".to_string();
    };
    // Bytes that are not text (a binary file printed) show as `�`.
    let mut output = String::from_utf8_lossy(&kept.last).to_string();
    if !output.is_empty() && !output.ends_with('\n') {
        output.push('\n');
    }
    if kept.total > kept.last.len() {
        output = format!("[cut here: {} bytes in all, the last {} shown]\n{output}", kept.total, kept.last.len());
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;
    use dry_core::engine::MemoryFolder;
    use serde_json::json;

    fn run(folder: &Path, command: &str) -> Result<String, String> {
        Terminal::new(folder, Stop::new()).run(&json!({ "command": command }), &mut MemoryFolder::default())
    }

    #[test]
    fn a_command_gives_its_output_and_exit_code() {
        let scratch = Scratch::new("terminal-echo");
        assert_eq!(run(&scratch.path, "echo hi").unwrap(), "hi\n[exit 0]");
        assert_eq!(run(&scratch.path, "true").unwrap(), "[exit 0]");
    }

    #[test]
    fn a_command_runs_in_the_folder() {
        let scratch = Scratch::new("terminal-folder");
        std::fs::write(scratch.path.join("notes.txt"), "one\ntwo\n").unwrap();
        assert_eq!(run(&scratch.path, "wc -l < notes.txt | tr -d ' '").unwrap(), "2\n[exit 0]");
    }

    #[test]
    fn output_and_errors_come_together_in_order() {
        let scratch = Scratch::new("terminal-order");
        assert_eq!(run(&scratch.path, "echo one; echo two >&2; echo three").unwrap(), "one\ntwo\nthree\n[exit 0]");
    }

    #[test]
    fn a_command_that_fails_is_an_err_with_its_output() {
        let scratch = Scratch::new("terminal-fails");
        assert_eq!(run(&scratch.path, "echo broken >&2; exit 3").unwrap_err(), "broken\n[exit 3]");
    }

    #[test]
    fn a_long_output_keeps_its_end() {
        let scratch = Scratch::new("terminal-long");
        let shown = run(&scratch.path, "seq 1 100000").unwrap();
        assert!(shown.starts_with("[cut here: "), "{}", &shown[..80]);
        assert!(shown.ends_with("99999\n100000\n[exit 0]"));
        assert!(shown.len() <= MOST_BACK);
    }

    #[test]
    fn endless_output_keeps_only_its_end() {
        let scratch = Scratch::new("terminal-endless");
        // 100 MB of output: only the last part is ever held.
        let shown = run(&scratch.path, "head -c 100000000 /dev/zero | tr '\\0' 'a'").unwrap();
        assert!(shown.starts_with("[cut here: 100000000 bytes in all"), "{}", &shown[..80]);
        assert!(shown.len() <= MOST_BACK);
    }

    #[test]
    fn an_empty_command_is_refused() {
        let scratch = Scratch::new("terminal-empty");
        assert_eq!(run(&scratch.path, " ").unwrap_err(), "terminal: give the command to run.");
    }

    #[test]
    fn the_card_asks_the_person_first() {
        let card = Terminal::new(Path::new("."), Stop::new()).card();
        assert_eq!((card.name.as_str(), card.asks), ("terminal", true));
        assert_eq!(card.takes["required"], json!(["command"]));
    }

    #[test]
    fn the_models_key_is_not_in_the_commands_environment() {
        let scratch = Scratch::new("terminal-environment");
        // PATH is set wherever the tests run and is passed on; CARGO is set
        // by `cargo test` and is not, so it stands in for a key.
        assert!(std::env::var("CARGO").is_ok());
        assert_eq!(run(&scratch.path, "echo \"[$CARGO]\"").unwrap(), "[]\n[exit 0]");
        assert!(run(&scratch.path, "echo $PATH").unwrap().len() > "[exit 0]".len() + 1);
    }

    #[test]
    fn a_background_program_does_not_hold_the_answer() {
        let scratch = Scratch::new("terminal-background");
        let started = Instant::now();
        let shown = run(&scratch.path, "sleep 30 & echo started").unwrap();
        assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
        assert!(shown.starts_with("started\n[a program the command started is still running"), "{shown}");
    }

    #[test]
    fn a_stopped_command_comes_back_stopped() {
        let scratch = Scratch::new("terminal-stopped");
        let stop = Stop::new();
        let button = stop.clone();
        let pressing = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            button.stop();
        });
        let started = Instant::now();
        let shown = Terminal::new(&scratch.path, stop).run(&json!({ "command": "echo begun; sleep 30" }), &mut MemoryFolder::default());
        pressing.join().unwrap();
        assert!(started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
        let shown = shown.unwrap_err();
        assert!(shown.starts_with("begun\n") && shown.ends_with("[stopped by the person]"), "{shown}");
    }

    #[test]
    fn a_stopped_pipeline_leaves_no_program_behind() {
        let scratch = Scratch::new("terminal-stopped-pipeline");
        let marker = scratch.path.join("sleeper.pid");
        let stop = Stop::new();
        let button = stop.clone();
        // The stop is pressed once the sleeper has written its process id.
        let waiting_for = marker.clone();
        let pressing = std::thread::spawn(move || {
            while !waiting_for.exists() {
                std::thread::sleep(LOOK_EVERY);
            }
            button.stop();
        });
        // (`exec`: the inner shell becomes `sleep`, keeping its process id.)
        let command = "sh -c 'echo $$ > sleeper.pid; exec sleep 30' | cat";
        let shown = Terminal::new(&scratch.path, stop).run(&json!({ "command": command }), &mut MemoryFolder::default());
        pressing.join().unwrap();
        assert!(shown.unwrap_err().ends_with("[stopped by the person]"));

        let sleeper = std::fs::read_to_string(&marker).unwrap().trim().to_string();
        // (`kill -0`: only asks whether the process is there.) Gone within a
        // moment: a killed process may take a little while to be cleared away.
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut there = true;
        while there && Instant::now() < deadline {
            there = Command::new("kill").args(["-0", &sleeper]).stderr(Stdio::null()).status().unwrap().success();
            std::thread::sleep(LOOK_EVERY);
        }
        assert!(!there, "sleep {sleeper} is still running");
    }

    #[test]
    fn a_command_stopped_by_a_signal_says_so() {
        let scratch = Scratch::new("terminal-signal");
        assert_eq!(run(&scratch.path, "kill -9 $$").unwrap_err(), "[stopped by a signal]");
    }

    #[test]
    fn output_that_is_not_text_is_shown_with_replacement_characters() {
        let scratch = Scratch::new("terminal-not-text");
        assert_eq!(run(&scratch.path, "printf '\\377ok'").unwrap(), "\u{fffd}ok\n[exit 0]");
    }
}
