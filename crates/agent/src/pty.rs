//! A pty: the pair of files a system makes one terminal of, and the start of
//! a program in it.
//!
//! ```text
//!   Ours ◄──────── the system ────────► Theirs
//!   read: what the program wrote         its input, its output and its errors
//!   write: what is typed                 its controlling terminal: Ctrl-C and a
//!   resize ─────► SIGWINCH ─────────►    new size reach it, a close hangs it up
//! ```
//!
//! Only the calls to the system are here, through `libc`: what a terminal
//! is to the app is in `ptys.rs`. macOS, Linux and the other Unixes have the
//! same calls. Windows has another kind of terminal, which nobody has
//! written here yet, so there `open` answers with a sentence.
//!
//! What the program gets. A session of its own, with this terminal in
//! control; the signals as a fresh program expects them; and no file of
//! this program but the terminal. The last matters: a file that a library
//! left open to every program (a window's connection, a database) would
//! stay open for as long as the shell does.
//!
//! Between the fork and the program's start the new process has one thread,
//! and any lock another thread held is held in it for ever. So what runs
//! there (`settle`) calls the system only, by functions POSIX allows at
//! that point, and neither allocates nor takes a lock.
//!
//! (Java: there is nothing like it without a library; `ProcessBuilder`
//! starts programs on pipes, and a program can tell.)

use std::fs::File;
use std::io;
use std::path::Path;
use std::process::{Child, Command};

#[cfg(unix)]
pub use unix::{Ours, hang_up, open};

#[cfg(not(unix))]
pub use elsewhere::{Ours, hang_up, open};

#[cfg(unix)]
mod unix {
    use super::*;
    use std::ffi::{CStr, OsStr, c_int};
    use std::mem::MaybeUninit;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::process::CommandExt;
    use std::path::PathBuf;
    use std::ptr;
    use std::time::Duration;

    /// How often a program told to hang up is looked at, and how many times,
    /// before it is killed: a fifth of a second in all.
    const LOOK_AGAIN: Duration = Duration::from_millis(50);
    const LOOKS: usize = 5;

    /// The signals this program may have changed, and a new one should find
    /// as the system sets them. (Rust's own start resets SIGPIPE.)
    const SIGNALS: [c_int; 6] = [libc::SIGCHLD, libc::SIGHUP, libc::SIGINT, libc::SIGQUIT, libc::SIGTERM, libc::SIGALRM];

    /// How many numbers past the highest open file are closed too. A file
    /// opened by another thread after the look gets the lowest free number,
    /// so it takes this many at once to miss one.
    const SPARE: c_int = 256;

    /// Our end of a terminal. Closing it, and every handle on it, hangs up.
    pub struct Ours {
        file: File,
        name: Option<PathBuf>,
    }

    /// The program's end of a terminal, until a program is started on it.
    pub struct Theirs(OwnedFd);

    /// Make a terminal of this size.
    ///
    /// On a Mac two threads must not do this at once (`ptys.rs`, `OPENING`).
    pub fn open(columns: u16, lines: u16) -> io::Result<(Ours, Theirs)> {
        let (mut ours, mut theirs) = (-1, -1);
        let mut size = size(columns, lines);
        // (SAFETY: each pointer is to a value of ours that outlives the
        // call; null for the name and the settings means "the usual".)
        checked(unsafe { libc::openpty(&mut ours, &mut theirs, ptr::null_mut(), ptr::null_mut(), &mut size) })?;
        // (SAFETY: the call succeeded, so both are open files nobody else owns.)
        let (ours, theirs) = unsafe { (OwnedFd::from_raw_fd(ours), OwnedFd::from_raw_fd(theirs)) };
        keep_from_programs(ours.as_raw_fd())?;
        keep_from_programs(theirs.as_raw_fd())?;
        let name = name_of(&theirs);
        Ok((Ours { file: File::from(ours), name }, Theirs(theirs)))
    }

    impl Ours {
        /// One more handle on our end, to read it or write to it from a thread.
        pub fn handle(&self) -> io::Result<File> {
            self.file.try_clone()
        }

        /// The terminal's file, such as `/dev/ttys004`, when the system says.
        pub fn name(&self) -> Option<&Path> {
            self.name.as_deref()
        }

        /// Give the terminal a new size. The system tells its programs.
        pub fn resize(&self, columns: u16, lines: u16) -> io::Result<()> {
            let size = size(columns, lines);
            // (SAFETY: the file is open, and this request reads one `winsize`.)
            checked(unsafe { libc::ioctl(self.file.as_raw_fd(), libc::TIOCSWINSZ as _, &size) })
        }
    }

    impl Theirs {
        /// Start a program with this terminal as its own. Our handles on
        /// the program's end are let go with `self` and `command`: while one
        /// is open, whoever reads our end never sees the end.
        pub fn start(self, mut command: Command) -> io::Result<Child> {
            command.stdin(self.0.try_clone()?).stdout(self.0.try_clone()?).stderr(self.0);
            let end = one_past_the_open_files();
            // (SAFETY: `settle` only calls the system: see the file's header.)
            unsafe { command.pre_exec(move || settle(end)) };
            command.spawn()
        }
    }

    /// Make the new process ready, just before it becomes the program.
    fn settle(end: c_int) -> io::Result<()> {
        // (SAFETY: plain calls with numbers. Every one of them is on POSIX's
        // list of what may be called here, but `ioctl`, which on every
        // system this builds for is a bare system call too.)
        unsafe {
            for signal in SIGNALS {
                libc::signal(signal, libc::SIG_DFL);
            }
            hold_no_signal_back()?;
            checked(libc::setsid())?;
            // Its input is the terminal already; now the terminal is in control.
            checked(libc::ioctl(0, libc::TIOCSCTTY as _, 0))?;
            // Marked to close at the program's start, and not closed at once:
            // one of them is how Rust hears that the program did not start.
            for file in 3..end {
                libc::fcntl(file, libc::F_SETFD, libc::FD_CLOEXEC);
            }
        }
        Ok(())
    }

    /// Let every signal through to the new process. It has the set its thread
    /// here held back, and Rust's own start leaves that as it is: a program
    /// that held back SIGINT or SIGHUP would hear no Ctrl-C and no hang-up.
    fn hold_no_signal_back() -> io::Result<()> {
        let mut none = MaybeUninit::<libc::sigset_t>::uninit();
        // (SAFETY: `sigemptyset` fills the set before it is read. Both calls
        // are on POSIX's list of what may be called between fork and start.)
        checked(unsafe {
            libc::sigemptyset(none.as_mut_ptr());
            libc::sigprocmask(libc::SIG_SETMASK, none.as_ptr(), ptr::null_mut())
        })
    }

    /// A number no open file of this program reaches. `/dev/fd` lists the
    /// open ones; when it cannot be read, the most there may be.
    fn one_past_the_open_files() -> c_int {
        let listed = std::fs::read_dir("/dev/fd").ok().and_then(|files| files.flatten().filter_map(|file| file.file_name().to_str()?.parse().ok()).max());
        // (SAFETY: a call that only gives a number.)
        listed.map_or_else(|| unsafe { libc::getdtablesize() }, |highest: c_int| highest.saturating_add(SPARE))
    }

    /// Tell a program to hang up, as when a terminal window is closed. It
    /// gets a moment to end, and is killed when it has not.
    pub fn hang_up(child: &mut Child) {
        let Ok(process) = libc::pid_t::try_from(child.id()) else { return };
        // (SAFETY: a call with two numbers. The process is our child and was
        // not waited for, so its number is still its own.)
        unsafe { libc::kill(process, libc::SIGHUP) };
        for look in 0..LOOKS {
            if look > 0 {
                std::thread::sleep(LOOK_AGAIN);
            }
            if let Ok(Some(_)) = child.try_wait() {
                return;
            }
        }
        let _ = child.kill();
    }

    /// A size as the system takes it. A terminal of text has none in pixels.
    fn size(columns: u16, lines: u16) -> libc::winsize {
        libc::winsize { ws_row: lines, ws_col: columns, ws_xpixel: 0, ws_ypixel: 0 }
    }

    /// Close this file in every program started from here.
    fn keep_from_programs(file: c_int) -> io::Result<()> {
        // (SAFETY: calls with numbers; a number that is no open file is an error.)
        checked(unsafe { libc::fcntl(file, libc::F_SETFD, libc::FD_CLOEXEC) })
    }

    fn name_of(theirs: &OwnedFd) -> Option<PathBuf> {
        let mut name = [0; 128];
        // (SAFETY: the room given is as long as said.)
        if unsafe { libc::ttyname_r(theirs.as_raw_fd(), name.as_mut_ptr(), name.len()) } != 0 {
            return None;
        }
        // (SAFETY: the call succeeded, so the name ends with a zero inside `name`.)
        let name = unsafe { CStr::from_ptr(name.as_ptr()) };
        Some(PathBuf::from(OsStr::from_bytes(name.to_bytes())))
    }

    /// What a call to the system answered: -1 is a problem, and which one is kept aside.
    fn checked(answer: c_int) -> io::Result<()> {
        if answer == -1 { Err(io::Error::last_os_error()) } else { Ok(()) }
    }
}

#[cfg(not(unix))]
mod elsewhere {
    use super::*;

    // (Types with no value: `open` never gives one, so nothing below can run.)
    pub enum Ours {}
    pub enum Theirs {}

    pub fn open(_columns: u16, _lines: u16) -> io::Result<(Ours, Theirs)> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "this app opens terminals on macOS and Linux only, so far"))
    }

    impl Ours {
        pub fn handle(&self) -> io::Result<File> {
            match *self {}
        }

        pub fn name(&self) -> Option<&Path> {
            match *self {}
        }

        pub fn resize(&self, _columns: u16, _lines: u16) -> io::Result<()> {
            match *self {}
        }
    }

    impl Theirs {
        pub fn start(self, _command: Command) -> io::Result<Child> {
            match self {}
        }
    }

    pub fn hang_up(child: &mut Child) {
        let _ = child.kill();
    }
}
