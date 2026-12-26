//! shell.rs: a command as the person's own terminal would run it, and the end of one with all that it
//! started.
//!
//! ```text
//! once   ─► the login shell, asked for its PATH ─► where the person's programs are
//! each   ─► that shell -l -c 'that PATH again; command' ─► a process group of its own ─► killed whole at its end
//! ```
//!
//! A command gets the variables a program needs to run (`HANDED_ON`) and no other of this app's: a
//! model's key may be among those. What the person's own shell files set, a command has as in any
//! terminal of theirs.

use std::io::Read;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::hold::{self, Held as To};
use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid};

/// The variables a command has from this app, beside PATH.
const HANDED_ON: [&str; 13] = ["HOME", "USER", "LOGNAME", "LANG", "LC_ALL", "LC_CTYPE", "TZ", "TMPDIR", "TERM_PROGRAM", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_RUNTIME_DIR"];
/// Git takes no folder for a repository only because of the files in it (`files.rs` says what for).
const NO_HIDDEN_REPOSITORY: [(&str, &str); 3] = [("GIT_CONFIG_COUNT", "1"), ("GIT_CONFIG_KEY_0", "safe.bareRepository"), ("GIT_CONFIG_VALUE_0", "explicit")];
/// Where a held command keeps what is temporary, in the last folder it may write in.
pub(super) const TEMPORARY: &str = ".tmp";
/// How long the shell may take to say where the person's programs are.
const MOST_TO_ASK: Duration = Duration::from_secs(5);
/// What the shell writes when it has read the person's own files and the command is next: a file of
/// theirs may write too, or fail, and that is no part of what the command wrote.
const BEGINS: &str = "dry: the command begins";
/// How often a command is looked at while it runs.
pub(super) const LOOK: Duration = Duration::from_millis(10);

/// The person's shell, and where it finds programs.
#[derive(Debug, Clone, PartialEq)]
pub struct Shell {
    pub program: PathBuf,
    pub path: String,
    /// What its commands are held to; none: they can do whatever the person can.
    pub held: Option<To>,
}

impl Shell {
    /// Asks the login shell. It is asked as an open terminal is, for many keep their PATH in the file
    /// that only those read; else as a command is run. One that answers neither leaves the PATH of this app.
    pub fn found() -> Shell {
        let named = std::env::var_os("SHELL").map(PathBuf::from).filter(|shell| shell.is_absolute() && shell.is_file());
        let shell = Shell { program: named.unwrap_or_else(|| "/bin/sh".into()), path: std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin:/usr/sbin:/sbin".into()), held: None };
        let path = shell.asked_for_its_path(&["-l", "-i", "-c"]).or_else(|| shell.asked_for_its_path(&["-l", "-c"]));
        Shell { path: path.unwrap_or(shell.path), ..shell }
    }

    fn asked_for_its_path(&self, how: &[&str]) -> Option<String> {
        const MARK: &str = "dry-path:";
        let mut command = self.command(&format!("printf '\\n{MARK}%s\\n' \"$PATH\""), Path::new("/"), how);
        let (mut child, tail) = started(&mut command).ok()?;
        let began = Instant::now();
        while !has_ended(&child) && began.elapsed() < MOST_TO_ASK {
            std::thread::sleep(LOOK);
        }
        ended(&mut child);
        let said = tail.closed();
        said.lines().rev().find_map(|line| line.strip_prefix(MARK)).filter(|path| path.contains('/')).map(str::to_string)
    }

    /// The names among these that the person's shell would find.
    pub fn has<'a>(&self, names: &[&'a str]) -> Vec<&'a str> {
        names.iter().copied().filter(|name| self.path.split(':').any(|folder| Path::new(folder).join(name).is_file())).collect()
    }

    /// The command `command` in `folder`, not started yet. The shell's files may put other folders first
    /// than an open terminal does (a Mac's own does), so its PATH is set once more after them.
    pub(super) fn in_folder(&self, command: &str, folder: &Path) -> Result<Command, String> {
        let path = self.path.replace('\'', r"'\''");
        let whole = format!("export PATH='{path}'\nprintf '{BEGINS}\\n'\n{command}");
        let Some(held) = &self.held else { return Ok(self.command(&whole, folder, &["-l", "-c"])) };
        let home = std::env::var_os("HOME").map(PathBuf::from).ok_or("this computer names no home folder")?;
        // (Its temporary files are where it may write, so that nothing of it is left elsewhere. Made first: a rule is of what is there.)
        held.writes.iter().try_for_each(|path| hold::is_no_link(path))?;
        let temporary = held.writes.last().map_or_else(|| folder.to_path_buf(), PathBuf::clone).join(TEMPORARY);
        std::fs::create_dir_all(&temporary).map_err(|problem| format!("{}: {problem}", temporary.display()))?;
        let mut started = hold::held(held, folder, &home)?;
        started.args(["/bin/sh", "-c", &whole]);
        self.around(&mut started, folder);
        // Settings of the person's that are there and may not be read would end git at once: it looks for none of them.
        started.env("GIT_CONFIG_GLOBAL", "/dev/null").env("XDG_CONFIG_HOME", temporary.join("config")).env("TMPDIR", temporary);
        Ok(started)
    }

    /// The same shell, with its commands held.
    pub(super) fn held(&self, held: Option<&To>) -> Shell {
        Shell { held: held.cloned(), ..self.clone() }
    }

    fn command(&self, command: &str, folder: &Path, how: &[&str]) -> Command {
        let mut started = Command::new(&self.program);
        started.args(how).arg(command);
        self.around(&mut started, folder);
        started
    }

    /// Where it runs, and what it has from this app.
    fn around(&self, started: &mut Command, folder: &Path) {
        started.current_dir(folder).env_clear();
        started.envs(HANDED_ON.iter().filter_map(|name| Some((name, std::env::var_os(name)?))));
        // A program that asks what terminal it is in writes no colours into what a model reads.
        started.env("PATH", &self.path).env("SHELL", &self.program).env("TERM", "dumb").env("PYTHONUNBUFFERED", "1");
        started.envs(NO_HIDDEN_REPOSITORY);
        started.envs(crate::shell::in_place_of_the_persons().into_iter().flatten());
        started.stdin(Stdio::null()).process_group(0);
    }
}

/// Starts it, with all it writes held in one `Tail`, in the order it was written.
pub(super) fn started(command: &mut Command) -> Result<(Child, Tail), String> {
    let why = |problem: std::io::Error| format!("the command could not be started: {problem}");
    let (mut reads, writes) = std::io::pipe().map_err(why)?;
    command.stdout(writes.try_clone().map_err(why)?).stderr(writes);
    let child = command.spawn().map_err(why)?;
    // What this side holds of the pipe is let go of: it ends when the command's side does.
    command.stdout(Stdio::null()).stderr(Stdio::null());
    let tail = Tail::default();
    let held = tail.clone();
    std::thread::spawn(move || {
        let mut bytes = [0; 8192];
        while let Ok(read) = reads.read(&mut bytes)
            && read > 0
        {
            held.add(&bytes[..read]);
        }
        held.0.lock().unwrap().is_closed = true;
    });
    Ok((child, tail))
}

/// The number of a command's process group: the shell's own.
pub(super) fn group(child: &Child) -> Pid {
    Pid::from_child(child)
}

/// To a command and all it started. One that has ended hears nothing, which is fine.
pub(super) fn signal(group: Pid, signal: Signal) {
    let _ = kill_process_group(group, signal);
}

/// Whether the shell has ended. It is still known to the system then, so its number is nobody else's.
pub(super) fn has_ended(child: &Child) -> bool {
    let how = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
    !matches!(waitid(WaitId::Pid(group(child)), how), Ok(None))
}

/// Ends what is left of a command, and forgets it: its exit code, or none when a signal ended it.
pub(super) fn ended(child: &mut Child) -> Option<i32> {
    signal(group(child), Signal::KILL);
    child.wait().ok().and_then(|status| status.code())
}

/// The end of what a command writes. It may write for minutes: no more of it is held than this.
#[derive(Debug, Clone, Default)]
pub(super) struct Tail(Arc<Mutex<Held>>);

#[derive(Debug, Default)]
struct Held {
    bytes: Vec<u8>,
    left_out: usize,
    has_begun: bool,
    is_closed: bool,
}

const MOST_HELD: usize = 64 * 1024;
/// A program that made itself a group of its own may hold the pipe for ever.
const MOST_TO_CLOSE: Duration = Duration::from_secs(1);

impl Tail {
    fn add(&self, bytes: &[u8]) {
        let mut held = self.0.lock().unwrap();
        held.bytes.extend_from_slice(bytes);
        let mark = format!("{BEGINS}\n");
        let begins = if held.has_begun { None } else { held.bytes.windows(mark.len()).position(|window| window == mark.as_bytes()) };
        if let Some(at) = begins {
            held.bytes.drain(..at + mark.len());
            (held.has_begun, held.left_out) = (true, 0);
        }
        if held.bytes.len() > 2 * MOST_HELD {
            let over = held.bytes.len() - MOST_HELD;
            held.bytes.drain(..over);
            held.left_out += over;
        }
    }

    /// All that is held, once nobody writes to it any more.
    pub fn closed(&self) -> String {
        let began = Instant::now();
        while !self.0.lock().unwrap().is_closed && began.elapsed() < MOST_TO_CLOSE {
            std::thread::sleep(LOOK);
        }
        self.text()
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap().bytes).into_owned()
    }

    /// The last `most` letters, and how many before them are left out.
    pub fn last(&self, most: usize) -> (String, usize) {
        let text = self.closed();
        let (letters, left_out) = (text.chars().count(), self.0.lock().unwrap().left_out);
        let over = letters.saturating_sub(most);
        (text.chars().skip(over).collect(), left_out + over)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_has_the_persons_path_and_none_of_the_apps_other_variables() {
        // (Every variable of this test program that is not on the list stands for a key. The last two are
        // a test's own shell folder: `crate::shell::of_a_test`.)
        let shell = Shell { program: "/bin/sh".into(), path: "/usr/bin:/bin".into(), held: None };
        let command = shell.in_folder("env", Path::new("/")).unwrap();
        let given: Vec<String> = command.get_envs().filter_map(|(name, value)| value.map(|_| name.to_string_lossy().into_owned())).collect();
        assert!(given.iter().all(|name| HANDED_ON.contains(&name.as_str()) || ["PATH", "SHELL", "TERM", "PYTHONUNBUFFERED", "GIT_CONFIG_COUNT", "GIT_CONFIG_KEY_0", "GIT_CONFIG_VALUE_0", "ZDOTDIR", "HISTFILE"].contains(&name.as_str())), "{given:?}");
        assert!(std::env::var("CARGO_MANIFEST_DIR").is_ok(), "this test has one that is not handed on");
        let (mut child, tail) = started(&mut shell.in_folder("env", Path::new("/")).unwrap()).unwrap();
        while !has_ended(&child) {
            std::thread::sleep(LOOK);
        }
        assert_eq!(ended(&mut child), Some(0));
        let said = tail.closed();
        assert!(said.contains("PATH=") && !said.contains("CARGO"), "{said}");
    }

    /// What `command` writes, run with a home folder whose shell file says `profile`.
    fn said(shell: &Shell, command: &str, profile: &str, home: &Path) -> String {
        std::fs::write(home.join(".profile"), profile).unwrap();
        let (mut child, tail) = started(shell.in_folder(command, home).unwrap().env("HOME", home)).unwrap();
        while !has_ended(&child) {
            std::thread::sleep(LOOK);
        }
        ended(&mut child);
        tail.closed()
    }

    /// On a Mac the system's own shell file puts its folders first each time a login shell begins.
    #[test]
    fn a_command_finds_programs_in_the_order_the_persons_terminal_does_whatever_the_shells_files_do_to_it() {
        let scratch = crate::scratch::Scratch::new("shell-order");
        let path = "/it's mine/shims:/usr/bin:/bin";
        let shell = Shell { program: "/bin/sh".into(), path: path.into(), held: None };
        assert_eq!(said(&shell, "echo \"$PATH\"", "PATH=/usr/bin:/bin:$PATH\nexport PATH\n", &scratch.path), format!("{path}\n"));
    }

    #[test]
    fn git_is_told_to_take_no_folder_for_a_repository_by_what_is_in_it() {
        let scratch = crate::scratch::Scratch::new("shell-git");
        let shell = Shell { program: "/bin/sh".into(), path: "/usr/bin:/bin".into(), held: None };
        let came = said(&shell, "git init -q --bare store && cd store && git log", "", &scratch.path);
        assert!(came.contains("safe.bareRepository"), "{came}");
    }

    #[test]
    fn the_shell_says_where_the_persons_programs_are() {
        let shell = Shell::found();
        assert!(shell.path.contains("/bin"), "{shell:?}");
        assert_eq!(shell.has(&["sh", "no-such-program"]), ["sh"]);
    }

    #[test]
    fn what_the_persons_own_files_write_is_not_told_as_the_commands_and_a_command_that_never_began_is_told_whole() {
        let tail = Tail::default();
        tail.add(format!("profile: line 9: no such file\n{}", &BEGINS[..7]).as_bytes());
        tail.add(format!("{}\none\n", &BEGINS[7..]).as_bytes());
        assert_eq!(tail.text(), "one\n");
        let tail = Tail::default();
        tail.add(b"sh: syntax error\n");
        assert_eq!(tail.text(), "sh: syntax error\n");
    }

    #[test]
    fn only_the_end_of_a_long_output_is_held_and_what_is_left_out_is_counted() {
        let tail = Tail::default();
        (0..40).for_each(|_| tail.add(&[b'x'; 8192]));
        tail.add("é".as_bytes());
        tail.0.lock().unwrap().is_closed = true;
        let (last, left_out) = tail.last(10);
        assert_eq!((last.as_str(), left_out), ("xxxxxxxxxé", 40 * 8192 - 9));
    }
}
