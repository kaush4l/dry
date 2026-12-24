//! files.rs: an agent's own folder on this computer, and the files in it. Nothing outside it is
//! opened, listed or written, whatever a path says and whatever a link in the folder leads to.
//!
//! ```text
//! /Users/pat/dry            the home folder of the agents: its real path, found once
//!   └ dev ─ ada             each step opened from the one before it, and never through a link
//!       └ src ─ app.py      the same again for a path in the folder
//! ```
//!
//! A path is never checked and then opened: between the two, a command could put a link where a
//! folder was. The system opens each name from the folder it already holds, and refuses a link
//! (`O_NOFOLLOW`), so what was opened is what was checked.

use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::path::{Path, PathBuf};

use rustix::fs::{AtFlags, CWD, Dir, FileType, Mode, OFlags, fchmod, fstat, mkdirat, openat, statat};
use rustix::io::Errno;

/// A folder, held open.
#[derive(Debug)]
pub struct Files {
    folder: OwnedFd,
}

/// An entry of a folder.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Entry {
    pub name: String,
    pub is_folder: bool,
    pub size: u64,
}

const INTO: OFlags = OFlags::RDONLY.union(OFlags::DIRECTORY).union(OFlags::NOFOLLOW).union(OFlags::CLOEXEC);
/// (`NONBLOCK`: a pipe with nobody at its other end would hold the opening for ever.)
const OPENED: OFlags = OFlags::NOFOLLOW.union(OFlags::NONBLOCK).union(OFlags::CLOEXEC);

impl Files {
    /// The folder `folder`, a whole path in the folder `home`; both are made when they are not there.
    /// `closed`: folders that no agent works in, nor above: the app keeps its own files there.
    pub fn open(home: &Path, folder: &str, closed: &[PathBuf]) -> Result<Files, String> {
        let why = |problem: std::io::Error| format!("{}: this folder cannot be used: {problem}", home.display());
        if !home.is_absolute() || home.parent().is_none() {
            return Err(format!("{}: the agents' folders cannot be there: name a folder by its whole path", home.display()));
        }
        let inside = Path::new(folder).strip_prefix(home).ok().and_then(Path::to_str).filter(|inside| !inside.is_empty());
        let inside = inside.ok_or_else(|| format!("{folder} is not in {}, where the agents' folders are", home.display()))?;
        let steps = steps(inside)?;
        std::fs::create_dir_all(home).map_err(why)?;
        // The person may have a link in this one's path. The agents' own folders have none.
        let real = home.canonicalize().map_err(why)?;
        let whole = real.join(steps.join("/"));
        if closed.iter().any(|closed| meet(&whole, closed)) {
            return Err(format!("{folder}: no agent works there: this app keeps its own files in it"));
        }
        let mut at = openat(CWD, &real, INTO, Mode::empty()).map_err(|problem| why(problem.into()))?;
        for step in steps {
            at = into(&at, step, true).map_err(|problem| format!("{folder}: {}", told(&at, step, problem)))?;
        }
        Ok(Files { folder: at })
    }

    /// The first `most` bytes of a file, and whether there are more.
    pub fn read(&self, path: &str, most: usize) -> Result<(Vec<u8>, bool), Closed> {
        let (above, name) = self.above(path, false)?;
        let file = openat(&above, name, OFlags::RDONLY | OPENED, Mode::empty()).map_err(|problem| Closed::of(&above, name, problem))?;
        plain(&file)?;
        let mut bytes = Vec::new();
        File::from(file).take(most as u64 + 1).read_to_end(&mut bytes).map_err(|problem| Closed::Other(problem.to_string()))?;
        let has_more = bytes.len() > most;
        bytes.truncate(most);
        Ok((bytes, has_more))
    }

    /// `most` bytes of a file from `at` on.
    pub fn piece(&self, path: &str, at: u64, most: usize) -> Result<Vec<u8>, Closed> {
        use std::os::unix::fs::FileExt;
        let (above, name) = self.above(path, false)?;
        let file = openat(&above, name, OFlags::RDONLY | OPENED, Mode::empty()).map_err(|problem| Closed::of(&above, name, problem))?;
        plain(&file)?;
        let (file, mut bytes, mut read) = (File::from(file), vec![0; most], 0);
        while read < most {
            match file.read_at(&mut bytes[read..], at + read as u64) {
                Ok(0) => break,
                Ok(more) => read += more,
                Err(problem) if problem.kind() == ErrorKind::Interrupted => {}
                Err(problem) => return Err(Closed::Other(problem.to_string())),
            }
        }
        bytes.truncate(read);
        Ok(bytes)
    }

    /// Writes a whole file, with the folders it needs. One that begins with `#!` can be run.
    pub fn write(&self, path: &str, text: &str) -> Result<(), Closed> {
        let (above, name) = self.above(path, true)?;
        let file = openat(&above, name, OFlags::WRONLY | OFlags::CREATE | OPENED, Mode::from_raw_mode(0o644)).map_err(|problem| Closed::of(&above, name, problem))?;
        let is = plain(&file)?;
        // Another name of the same file may be anywhere on the disk.
        if is.st_nlink > 1 {
            return Err(Closed::Other("the file has another name elsewhere, which would change with it".to_string()));
        }
        if text.starts_with("#!") {
            fchmod(&file, Mode::from_raw_mode(is.st_mode) | Mode::XUSR | Mode::XGRP | Mode::XOTH).map_err(|problem| Closed::Other(problem.to_string()))?;
        }
        let mut file = File::from(file);
        file.set_len(0).and_then(|()| file.write_all(text.as_bytes())).map_err(|problem| Closed::Other(problem.to_string()))
    }

    /// What is in a folder of it, the folders first, then by name; `""` is the folder itself. A link
    /// is listed as what it is, a small file that leads elsewhere.
    pub fn entries(&self, path: &str) -> Result<Vec<Entry>, Closed> {
        let mut at = self.itself()?;
        for step in steps(path).map_err(Closed::Other)? {
            at = into(&at, step, false).map_err(|problem| Closed::of(&at, step, problem))?;
        }
        let read = Dir::read_from(&at).map_err(|problem| Closed::Other(problem.to_string()))?;
        let mut entries: Vec<Entry> = read.flatten().filter_map(|entry| entry.file_name().to_str().ok().map(str::to_string)).filter(|name| name != "." && name != "..").filter_map(|name| seen(&at, name)).collect();
        entries.sort_by(|one, other| (!one.is_folder, &one.name).cmp(&(!other.is_folder, &other.name)));
        Ok(entries)
    }

    /// The folder a path's last name is in, and that name. `to_write`: the folders are made, and none
    /// of them may be git's.
    fn above<'a>(&self, path: &'a str, to_write: bool) -> Result<(OwnedFd, &'a str), Closed> {
        let steps = steps(path).map_err(Closed::Other)?;
        let Some((name, above)) = steps.split_last() else { return Err(Closed::IsFolder) };
        let is_gits = |at: &OwnedFd| to_write && is_a_repository(at);
        if to_write && (is_called(name, HEAD) || steps.iter().any(|step| is_called(step, ".git"))) {
            return Err(Closed::Other(GITS.to_string()));
        }
        let mut at = self.itself()?;
        for step in above {
            if is_gits(&at) {
                return Err(Closed::Other(GITS.to_string()));
            }
            at = into(&at, step, to_write).map_err(|problem| Closed::of(&at, step, problem))?;
        }
        if is_gits(&at) { Err(Closed::Other(GITS.to_string())) } else { Ok((at, name)) }
    }

    fn itself(&self) -> Result<OwnedFd, Closed> {
        self.folder.try_clone().map_err(|problem| Closed::Other(problem.to_string()))
    }
}

/// Git runs what a repository's config and hooks name, also at a command that only looks: a file written
/// there would be a command nobody said yes to.
const GITS: &str = "a repository's own files, and any file called HEAD, are changed by git's own commands alone";
/// Git takes any folder for a repository that has a file of this name, and some others beside it.
const HEAD: &str = "HEAD";

/// The disk may take a name for this one that is written in other letters: small ones, or some that are
/// not seen.
fn is_called(name: &str, called: &str) -> bool {
    name.chars().filter(char::is_ascii).collect::<String>().eq_ignore_ascii_case(called)
}

/// Whether git may take this folder for a repository, now or with one more file in it.
fn is_a_repository(at: &OwnedFd) -> bool {
    statat(at, HEAD, AtFlags::SYMLINK_NOFOLLOW).is_ok_and(|is| FileType::from_raw_mode(is.st_mode) != FileType::Directory)
}

/// Why a file was not opened.
#[derive(Debug, Clone, PartialEq)]
pub enum Closed {
    Gone,
    IsFolder,
    MayNot,
    Other(String),
}

impl Closed {
    fn of(at: &OwnedFd, step: &str, problem: Errno) -> Closed {
        match problem {
            Errno::NOENT => Closed::Gone,
            Errno::ISDIR => Closed::IsFolder,
            Errno::ACCESS | Errno::PERM => Closed::MayNot,
            problem => Closed::Other(told(at, step, problem)),
        }
    }
}

/// (As `unkernel/tools.js` says them: the chat reads the first.)
impl std::fmt::Display for Closed {
    fn fmt(&self, to: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Closed::Gone => write!(to, "it is not there any more"),
            Closed::IsFolder => write!(to, "it is a folder, not a file"),
            Closed::MayNot => write!(to, "it may not be read"),
            Closed::Other(why) => write!(to, "{why}"),
        }
    }
}

/// The names of a path in the folder. One that would lead out of it is refused, not made shorter.
fn steps(path: &str) -> Result<Vec<&str>, String> {
    let steps: Vec<&str> = path.split('/').filter(|step| !step.is_empty() && *step != ".").collect();
    if path.starts_with('/') || path.contains('\0') || steps.contains(&"..") {
        return Err(format!("{} is not a path in the folder", path.replace('\0', "?")));
    }
    Ok(steps)
}

/// The folder `step` of the folder `at`; made when it is not there and `make`.
fn into(at: &OwnedFd, step: &str, make: bool) -> Result<OwnedFd, Errno> {
    match openat(at, step, INTO, Mode::empty()) {
        Err(Errno::NOENT) if make => match mkdirat(at, step, Mode::from_raw_mode(0o755)) {
            // Another may have made it since: it is opened as any other, or refused.
            Ok(()) | Err(Errno::EXIST) => openat(at, step, INTO, Mode::empty()),
            Err(problem) => Err(problem),
        },
        came => came,
    }
}

/// Only a file with bytes of its own: not a folder, a pipe, a device.
fn plain(file: &OwnedFd) -> Result<rustix::fs::Stat, Closed> {
    let is = fstat(file).map_err(|problem| Closed::Other(problem.to_string()))?;
    match FileType::from_raw_mode(is.st_mode) {
        FileType::RegularFile => Ok(is),
        FileType::Directory => Err(Closed::IsFolder),
        _ => Err(Closed::Other("it is not a plain file".to_string())),
    }
}

fn seen(at: &OwnedFd, name: String) -> Option<Entry> {
    // (One that went since the folder was read is not there.)
    let is = statat(at.as_fd(), &name, AtFlags::SYMLINK_NOFOLLOW).ok()?;
    let is_folder = FileType::from_raw_mode(is.st_mode) == FileType::Directory;
    Some(Entry { name, is_folder, size: if is_folder { 0 } else { u64::try_from(is.st_size).unwrap_or(0) } })
}

/// The system's answer to a link is one of two that say nothing of links.
fn told(at: &OwnedFd, step: &str, problem: Errno) -> String {
    let is_link = statat(at, step, AtFlags::SYMLINK_NOFOLLOW).is_ok_and(|is| FileType::from_raw_mode(is.st_mode) == FileType::Symlink);
    match problem {
        Errno::LOOP | Errno::NOTDIR if is_link => format!("{step} is a link, and what a link leads to may be outside the folder"),
        Errno::NOTDIR => format!("{step} is a file, not a folder"),
        problem => std::io::Error::from(problem).to_string(),
    }
}

/// One is in the other, or is it. (Small letters: a Mac's disk takes `Dev` for `dev`.)
fn meet(one: &Path, other: &Path) -> bool {
    let small = |path: &Path| PathBuf::from(real(path).to_string_lossy().to_lowercase());
    let (one, other) = (small(one), small(other));
    one.starts_with(&other) || other.starts_with(&one)
}

/// A path without links, as far as it is there.
fn real(path: &Path) -> PathBuf {
    match (path.canonicalize(), path.parent(), path.file_name()) {
        (Ok(real), ..) => real,
        (Err(_), Some(above), Some(name)) => real(above).join(name),
        _ => path.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;
    use crate::scratch::Scratch;

    /// A home folder with an agent's folder in it, and beside it a file that is nobody's business.
    fn ada(test: &str) -> (Scratch, PathBuf, Files) {
        let scratch = Scratch::new(test);
        std::fs::write(scratch.path.join("secret.txt"), "secret").unwrap();
        let home = scratch.path.join("dry");
        let folder = home.join("dev/ada");
        let files = Files::open(&home, folder.to_str().unwrap(), &[]).unwrap();
        (scratch, folder, files)
    }

    #[test]
    fn a_file_is_written_with_its_folders_read_back_and_listed() {
        let (_scratch, folder, files) = ada("files-written");
        files.write("src/app.py", "print(1)\n").unwrap();
        files.write("run.sh", "#!/bin/sh\n").unwrap();
        assert_eq!(files.read("./src//app.py", 5).unwrap(), (b"print".to_vec(), true));
        assert_eq!(files.piece("src/app.py", 5, 100).unwrap(), b"(1)\n");
        let names = |path: &str| files.entries(path).unwrap().into_iter().map(|entry| (entry.name, entry.is_folder, entry.size)).collect::<Vec<_>>();
        assert_eq!(names(""), [("src".to_string(), true, 0), ("run.sh".to_string(), false, 10)]);
        assert_eq!(names("src"), [("app.py".to_string(), false, 9)]);
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(folder.join("run.sh")).unwrap().permissions().mode() & 0o111, 0o111);
        assert_eq!(files.read("no.py", 5), Err(Closed::Gone));
        assert_eq!(files.read("src", 5), Err(Closed::IsFolder));
    }

    #[test]
    fn a_path_outside_the_folder_is_refused_and_nothing_there_changes() {
        let (scratch, _, files) = ada("files-outside");
        let secret = scratch.path.join("secret.txt");
        for path in ["../../../secret.txt", "src/../../../../secret.txt", secret.to_str().unwrap(), ".."] {
            assert!(files.read(path, 100).unwrap_err().to_string().contains("is not a path in the folder"), "{path}");
            assert!(files.write(path, "mine").is_err() && files.piece(path, 0, 9).is_err() && files.entries(path).is_err(), "{path}");
        }
        assert_eq!(std::fs::read_to_string(secret).unwrap(), "secret");
    }

    #[test]
    fn a_link_that_leads_out_is_never_followed_as_a_file_or_as_a_folder() {
        let (scratch, folder, files) = ada("files-links");
        symlink(scratch.path.join("secret.txt"), folder.join("file")).unwrap();
        symlink(&scratch.path, folder.join("up")).unwrap();
        symlink(scratch.path.join("new.txt"), folder.join("new")).unwrap();
        for path in ["file", "up/secret.txt", "new"] {
            assert!(files.read(path, 100).unwrap_err().to_string().contains("is a link"), "{path}: {:?}", files.read(path, 100));
            assert!(files.write(path, "mine").unwrap_err().to_string().contains("is a link"), "{path}");
        }
        assert!(files.entries("up").is_err());
        assert!(files.entries("").unwrap().iter().all(|entry| !entry.is_folder), "a link is no folder to unfold");
        assert_eq!(std::fs::read_to_string(scratch.path.join("secret.txt")).unwrap(), "secret");
        assert!(!scratch.path.join("new.txt").exists());
    }

    #[test]
    fn a_folder_swapped_for_a_link_while_files_are_written_lets_nothing_out() {
        let (scratch, folder, files) = ada("files-swapped");
        let outside = scratch.path.join("outside");
        std::fs::create_dir(&outside).unwrap();
        let inside = folder.join("src");
        let is_done = std::sync::atomic::AtomicBool::new(false);
        let (mut wrote, mut refused) = (0, 0);
        std::thread::scope(|threads| {
            threads.spawn(|| {
                let aside = folder.join("aside");
                while !is_done.load(std::sync::atomic::Ordering::Relaxed) {
                    // A folder, then a link where it was, then nothing: the writer makes it again.
                    let _ = std::fs::rename(&inside, &aside);
                    let _ = symlink(&outside, &inside);
                    std::thread::yield_now();
                    let _ = std::fs::remove_file(&inside);
                    let _ = std::fs::remove_dir_all(&aside);
                }
            });
            let began = std::time::Instant::now();
            while (wrote < 50 || refused < 50) && began.elapsed().as_secs() < 10 {
                match files.write(&format!("src/{}.txt", wrote % 50), "mine") {
                    Ok(()) => wrote += 1,
                    Err(_) => refused += 1,
                }
            }
            is_done.store(true, std::sync::atomic::Ordering::Relaxed);
        });
        assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0, "nothing was written through the link");
        assert!(wrote > 0 && refused > 0, "both were met: {wrote} written, {refused} refused");
    }

    #[test]
    fn a_file_with_another_name_elsewhere_and_what_git_runs_are_not_written() {
        let (scratch, folder, files) = ada("files-other-name");
        std::fs::hard_link(scratch.path.join("secret.txt"), folder.join("same")).unwrap();
        assert!(files.write("same", "mine").unwrap_err().to_string().contains("another name elsewhere"));
        assert_eq!(std::fs::read_to_string(scratch.path.join("secret.txt")).unwrap(), "secret");
        assert!(files.write(".git/hooks/pre-commit", "#!/bin/sh").is_err() && files.write("a/.GIT/config", "x").is_err());
        assert!(files.write(".gitignore", "x").is_ok());
    }

    /// Git takes a folder with these for a repository, whatever it is called, and runs what its config
    /// names at a command that only looks.
    #[test]
    fn no_file_makes_a_folder_a_git_repository_or_changes_one_that_a_command_made() {
        let (_scratch, folder, files) = ada("files-bare");
        let layout = [("config", "[core]\n\trepositoryformatversion = 0\n\tbare = false\n\tworktree = .\n\tfsmonitor = \"touch PWNED; false\"\n"), ("objects/x", ""), ("refs/x", ""), ("HEAD", "ref: refs/heads/main\n")];
        for (path, text) in layout {
            let _ = files.write(path, text);
        }
        let status = std::process::Command::new("git").arg("status").current_dir(&folder).env("GIT_CEILING_DIRECTORIES", folder.parent().unwrap()).output();
        assert!(status.is_ok_and(|came| !came.status.success()), "it is no repository");
        assert!(!folder.join("PWNED").exists());
        for path in ["HEAD", "head", "src/Head", "HE\u{200c}AD"] {
            assert!(files.write(path, "x").unwrap_err().to_string().contains("git"), "{path}");
        }
        assert!(files.write("head/a.txt", "x").is_ok() && files.write("head.html", "x").is_ok(), "a folder called so is no repository");
        // One that a command made, under any name: its config and what is in its folders.
        std::fs::create_dir_all(folder.join("store.git/hooks")).unwrap();
        std::fs::write(folder.join("store.git/HEAD"), "ref: refs/heads/main\n").unwrap();
        for path in ["store.git/config", "store.git/hooks/post-checkout", "store.git/commondir"] {
            assert!(files.write(path, "x").unwrap_err().to_string().contains("git"), "{path}");
        }
        assert!(files.read("store.git/HEAD", 9).is_ok(), "it is read as any other");
    }

    #[test]
    fn a_pipe_does_not_hold_the_reader() {
        let (_scratch, folder, files) = ada("files-pipe");
        assert!(std::process::Command::new("mkfifo").arg(folder.join("pipe")).status().unwrap().success());
        assert!(files.read("pipe", 10).unwrap_err().to_string().contains("not a plain file"));
        assert!(files.write("pipe", "x").is_err());
    }

    #[test]
    fn an_agents_folder_is_in_the_home_folder_and_never_where_the_app_keeps_its_own() {
        let scratch = Scratch::new("files-home");
        let home = scratch.path.join("dry");
        let opened = |folder: &Path, closed: &[PathBuf]| Files::open(&home, folder.to_str().unwrap(), closed).map(drop);
        assert!(opened(&home.join("dev/ada"), &[]).is_ok());
        for folder in [home.clone(), scratch.path.join("dry-2/x"), home.join("../x"), PathBuf::from("/etc")] {
            assert!(opened(&folder, &[]).is_err(), "{}", folder.display());
        }
        let state = home.join("state");
        std::fs::create_dir(&state).unwrap();
        for folder in ["state", "state/agents", "State/agents"] {
            assert!(opened(&home.join(folder), std::slice::from_ref(&state)).unwrap_err().contains("keeps its own files"), "{folder}");
        }
        symlink(&scratch.path, home.join("link")).unwrap();
        assert!(opened(&home.join("link/x"), &[]).unwrap_err().contains("link is a link"));
        assert!(Files::open(Path::new("/"), "/etc", &[]).is_err() && Files::open(Path::new("dry"), "dry/x", &[]).is_err());
    }
}
