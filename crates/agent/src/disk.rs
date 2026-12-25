//! A folder on disk: the files an engine may touch, and nothing outside.
//!
//! A path is checked before it is used:
//!
//! | check | refuses |
//! |---|---|
//! | `path_parts` (the core's one rule, shared by every folder) | `/etc/passwd`, `C:\x`, `../x` |
//! | the host's own folder | `.dry/run.json`: the run, kept by the host |
//! | the real place on disk, links followed | `link/x`, when `link` points outside |
//! | the places a host closed (`without`) | `state/models/local.md`, when the app's own state is inside the folder |
//! | git's own folder, for a write | `.git/hooks/pre-commit`: git would run it, with no yes asked |
//! | a hard link | `copy.txt`, when it is also a file elsewhere |
//! | what the file is | a named pipe, a device, a file over `MOST_READ` |
//!
//! The link check follows every symbolic link on the way, as far as the
//! path exists, and requires the place it lands on to be inside the folder.
//! A path that does not exist yet (a file about to be written) is checked
//! by its deepest part that does.
//!
//! A closed place is known by what it is on the disk (its device and file
//! number), not by its name, so no other way to write its path reaches it:
//! `STATE` on a disk that does not tell capitals apart, or a link to it.
//!
//! What remains: a gap between the check and the use. A link put in place
//! after the check and before the read or write is followed. Only something
//! that can already make links inside the folder can use that gap: a
//! command the person allowed in the terminal, a program it left running,
//! or another program of the person's. The engine's own file tools cannot
//! make links.
//!
//! And a file of the project that another program runs is an ordinary file
//! here: a `Makefile`, a `build.rs`, or a hook kept among the files, which
//! git runs when the person set `core.hooksPath` to its folder. The engine
//! may write them, as that is its work; what it changed is listed for the
//! person, who looks before running them.

use dry_core::engine::{Folder, path_parts};
use std::fs;
use std::io::ErrorKind;
// (`MetadataExt`: adds `nlink`, the number of names a file has, on a Mac or Linux.)
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// The folder where the host keeps the run. The engine's tools never touch
/// it, so a model cannot rewrite its own history.
pub const HOSTS_OWN: &str = ".dry";

/// The largest file `read` gives back, in bytes. A larger one would be read
/// whole into memory before any of it is shown.
pub const MOST_READ: u64 = 16 * 1024 * 1024;

/// One folder on disk.
#[derive(Clone, Debug, PartialEq)]
pub struct DiskFolder {
    /// The folder's real path, links followed: what every path must stay in.
    top: PathBuf,
    /// The places inside it that are closed to the engine.
    closed: Vec<OnDisk>,
}

/// What a file or folder is on the disk, whatever path leads to it: its
/// device's number and its own there.
#[cfg(unix)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct OnDisk {
    device: u64,
    file: u64,
}

/// The same on Windows, where Rust's library gives no such numbers: the
/// real path, links followed and letters as the disk has them.
#[cfg(not(unix))]
#[derive(Clone, Debug, PartialEq)]
struct OnDisk(PathBuf);

impl OnDisk {
    /// What is at this path, links followed; `None` when nothing is.
    #[cfg(unix)]
    fn at(place: &Path) -> Option<OnDisk> {
        // (`.ok()?`: an `Err` ends the function here, with `None`.)
        let data = fs::metadata(place).ok()?;
        Some(OnDisk { device: data.dev(), file: data.ino() })
    }

    #[cfg(not(unix))]
    fn at(place: &Path) -> Option<OnDisk> {
        fs::canonicalize(place).ok().map(OnDisk)
    }
}

impl DiskFolder {
    /// The folder at this path, which must be a folder that exists.
    pub fn open(folder: &Path) -> Result<DiskFolder, String> {
        let top = fs::canonicalize(folder).map_err(|problem| format!("{}: the folder cannot be opened: {problem}.", folder.display()))?;
        if !top.is_dir() {
            return Err(format!("{}: is not a folder.", folder.display()));
        }
        Ok(DiskFolder { top, closed: Vec::new() })
    }

    /// The same folder with one place in it closed: the file tools can
    /// neither read, list nor change anything there. A place that is not
    /// there has nothing to close; one outside the folder changes nothing.
    pub fn without(mut self, place: &Path) -> DiskFolder {
        self.closed.extend(OnDisk::at(place));
        self
    }

    /// The folder at this path, made first (with the folders on the way)
    /// when it is not there yet.
    pub fn make(folder: &Path) -> Result<DiskFolder, String> {
        fs::create_dir_all(folder).map_err(|problem| format!("{}: the folder cannot be made: {problem}.", folder.display()))?;
        DiskFolder::open(folder)
    }

    /// The folder's real path.
    pub fn top(&self) -> &Path {
        &self.top
    }

    /// The place on disk of a folder inside this one (`""`: this folder
    /// itself), checked as every path is, or why it is refused. For what
    /// starts *in* a folder, a terminal: a file tool never needs the place.
    pub fn folder_at(&self, path: &str) -> Result<PathBuf, String> {
        let place = self.inside(path)?;
        if place.is_dir() {
            return Ok(place);
        }
        // The same words a list of that path says.
        Err(if place.exists() { format!("{path} is not a folder.") } else { format!("{path}: no such folder.") })
    }

    /// Whether a file on disk is inside this folder, links followed. A file
    /// that is not there yet is judged by the deepest folder on its way that
    /// is, so a file about to be made inside counts as inside.
    pub fn holds(&self, file: &Path) -> bool {
        // An empty path is the current folder (the folder of `run.json` is
        // ""), so it is judged as `.`.
        let file = if file.as_os_str().is_empty() { Path::new(".") } else { file };
        // (`absolute`: the path from the top of the disk, with the current
        // folder put in front of a relative one; nothing is looked up.)
        let Ok(file) = std::path::absolute(file) else {
            return false;
        };
        // (`is_ok_and`: the path could be followed, and where it lands is inside.)
        real_place(&file).is_ok_and(|real| real.starts_with(&self.top))
    }

    /// The place on disk a path names, or why it is refused.
    fn inside(&self, path: &str) -> Result<PathBuf, String> {
        let parts = path_parts(path)?;
        if parts.first().is_some_and(|first| is_hosts_own(first)) {
            return Err(hosts_own_refused(path));
        }
        let mut place = self.top.clone();
        for part in parts {
            place.push(part);
        }
        let real = real_place(&place).map_err(|problem| format!("{path}: cannot be checked: {problem}."))?;
        // (`strip_prefix`: the rest of `real` after the top; an `Err` when
        // `real` is not under the top at all.)
        let Ok(below_top) = real.strip_prefix(&self.top) else {
            return Err(format!("{path}: a link leads out of the folder."));
        };
        // A link inside the folder may still lead into the host's own folder.
        let first_below = below_top.components().next().map(|first| first.as_os_str().to_string_lossy().to_string());
        if first_below.is_some_and(|first| is_hosts_own(&first)) {
            return Err(hosts_own_refused(path));
        }
        if self.is_closed(&real) {
            return Err(format!("{path}: is the app's own; the engine may not use it."));
        }
        Ok(place)
    }

    /// Whether a real place is a closed one, or inside one.
    fn is_closed(&self, real: &Path) -> bool {
        // (`ancestors`: the path itself, then each folder above it.)
        !self.closed.is_empty() && real.ancestors().any(|above| OnDisk::at(above).is_some_and(|found| self.closed.contains(&found)))
    }
}

/// Whether two paths lead to the same file or folder on the disk.
pub fn same_place(one: &Path, other: &Path) -> bool {
    let found = OnDisk::at(one);
    found.is_some() && found == OnDisk::at(other)
}

/// Whether a name is the host's own folder. A Mac's disk does not tell
/// capitals from small letters, so `.DRY` is the same folder.
fn is_hosts_own(name: &str) -> bool {
    name.eq_ignore_ascii_case(HOSTS_OWN)
}

fn hosts_own_refused(path: &str) -> String {
    format!("{path}: `{HOSTS_OWN}` is the host's own folder; the engine may not use it.")
}

/// Whether a path goes through git's own folder (or names it). Its hooks and
/// settings are commands git runs later by itself, so writing there would be
/// a way past the person's yes. Reading it is harmless.
///
/// The folder is `.git`, or one of any name that holds what git looks for
/// to know its own: a repository with no files (`backup.git`), or one kept
/// apart from them.
fn in_git(place: &Path) -> bool {
    place.components().any(|part| part.as_os_str().eq_ignore_ascii_case(".git"))
        || place.ancestors().any(|above| ["HEAD", "objects", "refs"].iter().all(|inside| above.join(inside).exists()))
}

/// Where the deepest existing part of a path really is, with every link
/// followed. A link that points nowhere cannot be followed, and is an `Err`.
fn real_place(place: &Path) -> std::io::Result<PathBuf> {
    fs::canonicalize(deepest_there(place))
}

/// The deepest part of a path that exists: the path itself, or the nearest
/// folder above it.
fn deepest_there(place: &Path) -> PathBuf {
    let mut existing = place.to_path_buf();
    // `symlink_metadata` looks at a link itself, not where it points, so a
    // link to a place that is not there still counts as existing here.
    // (`pop` takes the last part off the path; it gives false at the top.)
    while fs::symlink_metadata(&existing).is_err() {
        if !existing.pop() {
            break;
        }
    }
    existing
}

/// Why an existing file must not be read or written, if it must not: it is
/// not a plain file, or it is also a file elsewhere (a hard link: two names
/// for one file, and the other name may be outside the folder).
fn not_a_plain_file(path: &str, place: &Path) -> Option<String> {
    let data = fs::metadata(place).ok()?;
    if !data.is_file() {
        return Some(format!("{path} is not a plain file."));
    }
    if has_another_name(&data) {
        return Some(format!("{path}: is also a file elsewhere (a hard link); not touched."));
    }
    None
}

/// Whether a file has a second name somewhere (a hard link).
#[cfg(unix)]
fn has_another_name(data: &fs::Metadata) -> bool {
    data.nlink() > 1
}

/// On Windows this cannot be asked with Rust's library, so there a hard
/// link that leads out of the folder is not noticed. Only what can already
/// make one inside the folder could use that: a command the person allowed.
#[cfg(not(unix))]
fn has_another_name(_data: &fs::Metadata) -> bool {
    false
}

impl Folder for DiskFolder {
    fn read(&self, path: &str) -> Result<String, String> {
        let place = self.inside(path)?;
        if place.is_dir() {
            return Err(format!("{path} is a folder."));
        }
        if let Some(problem) = not_a_plain_file(path, &place) {
            return Err(problem);
        }
        // (`is_ok_and`: the size could be read, and it is too large.)
        if fs::metadata(&place).is_ok_and(|data| data.len() > MOST_READ) {
            return Err(format!("{path} is larger than {MOST_READ} bytes, so it is not read. Use the terminal (head, sed -n) to see a part."));
        }
        fs::read_to_string(&place).map_err(|problem| match problem.kind() {
            ErrorKind::NotFound => format!("{path}: no such file."),
            ErrorKind::InvalidData => format!("{path} is not a text file."),
            _ => format!("{path}: cannot be read: {problem}."),
        })
    }

    fn write(&mut self, path: &str, text: &str) -> Result<(), String> {
        let place = self.inside(path)?;
        if in_git(&place) || real_place(&place).is_ok_and(|real| in_git(&real)) {
            return Err(format!("{path}: is git's own; a file there can make git run a command. Use git in the terminal, where the person is asked."));
        }
        if place == self.top {
            return Err("write: give the file's path.".to_string());
        }
        if place.is_dir() {
            return Err(format!("{path} is a folder."));
        }
        if let Some(problem) = not_a_plain_file(path, &place) {
            return Err(problem);
        }
        if let Some(parent) = place.parent() {
            fs::create_dir_all(parent).map_err(|problem| format!("{path}: its folder cannot be made: {problem}."))?;
        }
        fs::write(&place, text).map_err(|problem| format!("{path}: cannot be written: {problem}."))
    }

    fn names(&self, path: &str) -> Option<Vec<String>> {
        // (`.ok()?`: a refused path gives `None` here. The read that follows
        // a `None` gives the reason.)
        let place = self.inside(path).ok()?;
        // Not a folder (or not there): `None`, as the trait promises.
        let entries = fs::read_dir(&place).ok()?;
        let mut names = Vec::new();
        for entry in entries {
            match entry {
                Ok(entry) => names.push(shown_name(&entry)),
                Err(problem) => names.push(format!("(one name could not be read: {problem})")),
            }
        }
        names.sort();
        Some(names)
    }

    fn is_there(&self, path: &str) -> bool {
        self.inside(path).is_ok_and(|place| place.exists())
    }

    /// The file's path in the folder with every link followed, as the disk
    /// writes it: on a Mac `Notes.txt` and `notes.txt` are one file.
    fn one_name(&self, path: &str) -> Result<String, String> {
        let place = self.inside(path)?;
        let existing = deepest_there(&place);
        let real = fs::canonicalize(&existing).map_err(|problem| format!("{path}: cannot be checked: {problem}."))?;
        // What is not there yet goes back on the end, as it was written.
        let not_there = place.strip_prefix(&existing).unwrap_or(Path::new(""));
        let below_top = real.strip_prefix(&self.top).unwrap_or(&real);
        let parts = below_top.components().chain(not_there.components());
        let parts: Vec<String> = parts.map(|part| part.as_os_str().to_string_lossy().to_string()).collect();
        Ok(parts.join("/"))
    }
}

/// One name in a folder as listed: a folder's name ends in `/`. A name that
/// is not text cannot be given back to `read`, so it is said, not shown.
fn shown_name(entry: &fs::DirEntry) -> String {
    let name = match entry.file_name().into_string() {
        Ok(name) => name,
        Err(_) => return "(a name that is not text)".to_string(),
    };
    if entry.path().is_dir() { format!("{name}/") } else { name }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;
    use std::os::unix::fs::symlink;

    /// A folder holding `notes.txt` and `src/main.rs`.
    fn folder(scratch: &Scratch) -> DiskFolder {
        let top = scratch.path.join("box");
        fs::create_dir_all(top.join("src")).unwrap();
        fs::write(top.join("notes.txt"), "hello\n").unwrap();
        fs::write(top.join("src/main.rs"), "fn main() {}\n").unwrap();
        DiskFolder::open(&top).unwrap()
    }

    #[test]
    fn a_file_inside_is_read() {
        let scratch = Scratch::new("disk-read");
        let folder = folder(&scratch);
        assert_eq!(folder.read("notes.txt").unwrap(), "hello\n");
        assert_eq!(folder.read("./src/main.rs").unwrap(), "fn main() {}\n");
        assert_eq!(folder.read("nope.txt").unwrap_err(), "nope.txt: no such file.");
        assert_eq!(folder.read("src").unwrap_err(), "src is a folder.");
    }

    #[test]
    fn a_write_makes_the_folders_on_the_way() {
        let scratch = Scratch::new("disk-write");
        let mut folder = folder(&scratch);
        folder.write("new/deeper/a.txt", "x").unwrap();
        assert_eq!(fs::read_to_string(folder.top().join("new/deeper/a.txt")).unwrap(), "x");
        assert_eq!(folder.write("src", "x").unwrap_err(), "src is a folder.");
        assert_eq!(folder.write("", "x").unwrap_err(), "write: give the file's path.");
    }

    #[test]
    fn names_lists_a_folder_sorted_with_folders_marked() {
        let scratch = Scratch::new("disk-names");
        let folder = folder(&scratch);
        fs::write(folder.top().join(".hidden"), "").unwrap();
        assert_eq!(folder.names("").unwrap(), [".hidden", "notes.txt", "src/"]);
        assert_eq!(folder.names("src").unwrap(), ["main.rs"]);
        assert_eq!(folder.names("notes.txt"), None);
        assert_eq!(folder.names("nowhere"), None);
    }

    #[test]
    fn an_absolute_path_is_refused() {
        let scratch = Scratch::new("disk-absolute");
        let mut folder = folder(&scratch);
        assert!(folder.read("/etc/passwd").unwrap_err().contains("not one from the top of the disk"));
        assert!(folder.write("/tmp/x.txt", "x").is_err());
    }

    #[test]
    fn a_path_with_two_dots_is_refused() {
        let scratch = Scratch::new("disk-dots");
        let mut folder = folder(&scratch);
        fs::write(scratch.path.join("secret.txt"), "secret").unwrap();
        assert!(folder.read("../secret.txt").unwrap_err().contains("leads out of the folder"));
        assert!(folder.write("src/../../secret.txt", "x").is_err());
        assert_eq!(fs::read_to_string(scratch.path.join("secret.txt")).unwrap(), "secret");
    }

    #[test]
    fn a_link_that_leads_out_of_the_folder_is_refused() {
        let scratch = Scratch::new("disk-link");
        let mut folder = folder(&scratch);
        let outside = scratch.path.join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("secret.txt"), "secret").unwrap();
        symlink(&outside, folder.top().join("door")).unwrap();
        symlink(outside.join("secret.txt"), folder.top().join("secret-link.txt")).unwrap();

        assert_eq!(folder.read("door/secret.txt").unwrap_err(), "door/secret.txt: a link leads out of the folder.");
        assert!(folder.read("secret-link.txt").is_err());
        assert!(folder.write("door/new.txt", "x").is_err());
        assert!(folder.write("secret-link.txt", "x").is_err());
        assert_eq!(folder.names("door"), None);
        // A link to a file not made yet would make it outside on a write.
        symlink(outside.join("later.txt"), folder.top().join("later.txt")).unwrap();
        assert!(folder.write("later.txt", "x").is_err());
        assert!(!outside.join("new.txt").exists() && !outside.join("later.txt").exists());
        assert_eq!(fs::read_to_string(outside.join("secret.txt")).unwrap(), "secret");
    }

    #[test]
    fn a_write_under_a_dangling_link_is_refused() {
        let scratch = Scratch::new("disk-dangling");
        let mut folder = folder(&scratch);
        symlink(scratch.path.join("not-made"), folder.top().join("dangling")).unwrap();
        assert!(folder.write("dangling/x.txt", "x").unwrap_err().contains("cannot be checked"));
        assert!(!scratch.path.join("not-made").exists());
    }

    #[test]
    fn a_link_that_stays_inside_the_folder_is_followed() {
        let scratch = Scratch::new("disk-link-inside");
        let folder = folder(&scratch);
        symlink(folder.top().join("src"), folder.top().join("code")).unwrap();
        assert_eq!(folder.read("code/main.rs").unwrap(), "fn main() {}\n");
    }

    #[test]
    fn the_hosts_own_dry_folder_is_refused() {
        let scratch = Scratch::new("disk-hosts-own");
        let mut folder = folder(&scratch);
        fs::create_dir_all(folder.top().join(".dry")).unwrap();
        fs::write(folder.top().join(".dry/run.json"), "{}").unwrap();
        symlink(folder.top().join(".dry"), folder.top().join("history")).unwrap();
        for path in [".dry/run.json", ".DRY/run.json", "./.dry/run.json.saving/x", "history/run.json"] {
            assert!(folder.write(path, "forged").unwrap_err().contains("the host's own folder"), "{path}");
        }
        assert!(folder.read(".dry/run.json").unwrap_err().contains("the host's own folder"));
        assert_eq!(fs::read_to_string(folder.top().join(".dry/run.json")).unwrap(), "{}");
        assert!(!folder.top().join(".dry/run.json.saving").exists());
    }

    /// A hook is run by git at the next commit, with nobody asked.
    #[test]
    fn git_s_own_folder_can_be_read_but_never_written() {
        let scratch = Scratch::new("git");
        let mut folder = folder(&scratch);
        let git = folder.top().join(".git");
        fs::create_dir_all(git.join("hooks")).unwrap();
        fs::write(git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        std::os::unix::fs::symlink(&git, folder.top().join("notes")).unwrap();
        assert!(folder.read(".git/HEAD").is_ok());
        for path in [".git/hooks/pre-commit", ".GIT/config", "notes/hooks/pre-commit", "inner/.git/hooks/pre-push", ".git"] {
            let refused = folder.write(path, "#!/bin/sh\n").unwrap_err();
            assert!(refused.contains("git's own"), "{path}: {refused}");
        }
        assert!(folder.write(".gitignore", "target\n").is_ok());
    }

    /// A worktree or submodule has a file `.git` naming where git's folder
    /// is; pointed elsewhere, git would take its commands from there.
    #[test]
    fn a_git_file_is_git_s_own_too() {
        let scratch = Scratch::new("git-file");
        let mut folder = folder(&scratch);
        fs::write(folder.top().join(".git"), "gitdir: /repo/.git/worktrees/one\n").unwrap();
        for path in [".git", ".GIT", "./.git", "src/../.git", "src/.git"] {
            assert!(folder.write(path, "gitdir: src\n").is_err(), "{path}");
        }
        assert_eq!(folder.read(".git").unwrap(), "gitdir: /repo/.git/worktrees/one\n");
    }

    /// A repository with no files of its own, or one kept apart from them,
    /// is git's folder under any name.
    #[test]
    fn git_s_folder_by_another_name_is_known_by_what_is_in_it() {
        let scratch = Scratch::new("git-bare");
        let mut folder = folder(&scratch);
        let bare = folder.top().join("backup.git");
        for inside in ["objects", "refs"] {
            fs::create_dir_all(bare.join(inside)).unwrap();
        }
        fs::write(bare.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        symlink(&bare, folder.top().join("door")).unwrap();
        for path in ["backup.git/config", "backup.git/hooks/post-receive", "door/config"] {
            let refused = folder.write(path, "x").unwrap_err();
            assert!(refused.contains("git's own"), "{path}: {refused}");
        }
        // A folder with one of those names in it is the person's.
        fs::create_dir_all(folder.top().join("src/refs")).unwrap();
        folder.write("src/config", "x").unwrap();
    }

    #[test]
    fn a_hard_link_to_a_file_outside_is_refused() {
        let scratch = Scratch::new("disk-hard-link");
        let mut folder = folder(&scratch);
        fs::write(scratch.path.join("outside.txt"), "secret").unwrap();
        fs::hard_link(scratch.path.join("outside.txt"), folder.top().join("copy.txt")).unwrap();
        assert!(folder.read("copy.txt").unwrap_err().contains("a hard link"));
        assert!(folder.write("copy.txt", "changed").unwrap_err().contains("a hard link"));
        assert_eq!(fs::read_to_string(scratch.path.join("outside.txt")).unwrap(), "secret");
    }

    /// `folder`, holding the app's `state/models/local.md`, which is closed.
    fn folder_with_state(scratch: &Scratch) -> DiskFolder {
        let folder = folder(scratch);
        let state = folder.top().join("state");
        fs::create_dir_all(state.join("models")).unwrap();
        fs::write(state.join("models/local.md"), "the endpoint").unwrap();
        folder.without(&state)
    }

    #[test]
    fn a_closed_place_cannot_be_read_listed_or_changed_by_any_path_to_it() {
        let scratch = Scratch::new("disk-closed");
        let mut folder = folder_with_state(&scratch);
        let top = folder.top().to_path_buf();
        symlink(top.join("state"), top.join("door")).unwrap();
        symlink(top.join("state/models/local.md"), top.join("model-link.md")).unwrap();
        symlink(top.join("state/not-made-yet.md"), top.join("later.md")).unwrap();
        fs::hard_link(top.join("state/models/local.md"), top.join("copy.md")).unwrap();
        let ways = [
            "state/models/local.md",
            "./state//models/local.md",
            "src/../state/models/local.md",
            "door/models/local.md",
            "model-link.md",
            "copy.md",
            "state/new/deeper/run.json",
            "door/run.json",
            "later.md",
            "state",
        ];
        // Where the disk tells capitals apart, `STATE` is another folder, and no way in.
        let capitals = top.join("STATE").exists().then_some("STATE/models/local.md");
        for path in ways.into_iter().chain(capitals) {
            assert!(folder.read(path).is_err(), "read {path}");
            assert!(folder.write(path, "forged").is_err(), "write {path}");
        }
        for path in ["state", "state/models", "STATE", "door", "door/models"] {
            assert_eq!(folder.names(path), None, "{path}");
        }
        assert_eq!(folder.read("state/models/local.md").unwrap_err(), "state/models/local.md: is the app's own; the engine may not use it.");
        assert_eq!(fs::read_to_string(top.join("state/models/local.md")).unwrap(), "the endpoint");
        assert_eq!(fs::read_dir(top.join("state")).unwrap().count(), 1, "nothing was made there");
        // All beside it is as it was.
        assert_eq!(folder.read("notes.txt").unwrap(), "hello\n");
        folder.write("state-of-things.md", "x").unwrap();
    }

    #[test]
    fn one_file_has_one_name_whatever_path_leads_to_it() {
        let scratch = Scratch::new("disk-one-name");
        let folder = folder(&scratch);
        symlink(folder.top().join("src"), folder.top().join("code")).unwrap();
        for path in ["src/main.rs", "./src/main.rs", "code/main.rs"] {
            assert_eq!(folder.one_name(path).unwrap(), "src/main.rs", "{path}");
        }
        assert_eq!(folder.one_name("code/new/a.txt").unwrap(), "src/new/a.txt", "not there yet");
        // Where the disk does not tell capitals apart, they are one file too.
        if folder.top().join("NOTES.TXT").exists() {
            assert_eq!(folder.one_name("NOTES.TXT").unwrap(), "notes.txt");
        }
        assert!(folder.one_name("../x").is_err());
        assert!(folder.is_there("notes.txt") && folder.is_there("src") && !folder.is_there("nope.txt") && !folder.is_there("../box"));
    }

    #[test]
    fn a_special_file_is_refused() {
        let scratch = Scratch::new("disk-special");
        let folder = folder(&scratch);
        // A named pipe: reading it would wait for a writer forever.
        let made = std::process::Command::new("mkfifo").arg(folder.top().join("pipe")).status().unwrap();
        assert!(made.success());
        assert_eq!(folder.read("pipe").unwrap_err(), "pipe is not a plain file.");
    }

    #[test]
    fn a_very_large_file_is_refused_not_loaded() {
        let scratch = Scratch::new("disk-large");
        let folder = folder(&scratch);
        // A file with a hole: large on paper, nearly nothing on the disk.
        let file = fs::File::create(folder.top().join("large.log")).unwrap();
        file.set_len(MOST_READ + 1).unwrap();
        assert!(folder.read("large.log").unwrap_err().contains("is larger than"));
    }

    #[test]
    fn a_folder_that_is_not_there_is_refused_at_the_start_or_made() {
        let scratch = Scratch::new("disk-missing");
        assert!(DiskFolder::open(&scratch.path.join("nowhere")).unwrap_err().contains("cannot be opened"));
        let made = DiskFolder::make(&scratch.path.join("new/work")).unwrap();
        assert!(made.top().is_dir());
    }

    #[test]
    fn a_file_inside_is_held_and_one_outside_is_not() {
        let scratch = Scratch::new("disk-holds");
        let folder = folder(&scratch);
        fs::write(scratch.path.join("model.md"), "x").unwrap();
        assert!(folder.holds(&folder.top().join("notes.txt")));
        assert!(!folder.holds(&scratch.path.join("model.md")));
    }

    #[test]
    fn a_file_not_made_yet_is_held_by_the_folder_it_would_be_in() {
        let scratch = Scratch::new("disk-holds-later");
        let folder = folder(&scratch);
        assert!(folder.holds(&folder.top().join("not-there.md")));
        assert!(folder.holds(&folder.top().join("sub/deeper/run.json")));
        assert!(!folder.holds(&scratch.path.join("elsewhere/run.json")));
        // The empty path, the folder of a bare `run.json`, is the current folder.
        assert!(DiskFolder::open(Path::new(".")).unwrap().holds(Path::new("")));
    }
}
