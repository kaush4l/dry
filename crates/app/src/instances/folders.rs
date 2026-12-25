//! Folders: where an instance works on this machine's disk. Each has a new
//! folder of its own in the app's state, or works in one of the person's
//! that they chose when it was started.
//!
//! | `works_in`        | the folder                          | closed to its file tools |
//! |-------------------|-------------------------------------|--------------------------|
//! | `None`            | `<state>/folders/helper-1`, made when first needed | nothing: only its own files are there |
//! | `Some("/a/b")`    | `/a/b`, which must be there already | the app's state folder and the personal one, when `/a/b` holds them |
//!
//! The state folder holds every run, the endpoint files and the server's
//! key. An agent that could write there could change its own run or the
//! address its model is asked at, so its file tools never can (`DiskFolder::
//! without`). The personal folder says which programs an engine starts, so
//! it is closed as well. The terminal tool is no such box: a command runs as the
//! person, which is why it asks first.
//!
//! The desktop's only: a browser page and a phone cannot choose a folder
//! (`host::CANNOT_CHOOSE_FOLDER`).

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use dry_agent::DiskFolder;
use dry_agent::disk::same_place;
use dry_core::engine::Folder;

use super::{Instance, folder};
use crate::store::Store;
use crate::store::personal;

/// The real path of a folder the person chose, or why an instance cannot
/// work there.
pub fn chosen(store: &dyn Store, typed: &str) -> Result<String, String> {
    // (`var_os`: the variable as the system has it, text or not.)
    let home = std::env::var_os("HOME").map(PathBuf::from);
    check(typed.trim(), home.as_deref(), store.state_folder())
}

/// `chosen`, with the person's home folder and the app's state folder
/// given, so a test can use others.
fn check(typed: &str, home: Option<&Path>, state: Option<&Path>) -> Result<String, String> {
    let written = whole_path(typed, home)?;
    let real = std::fs::canonicalize(&written).map_err(|problem| match problem.kind() {
        ErrorKind::NotFound => format!("{typed:?}: there is no folder there. Make it first, or leave the box empty for a new one."),
        _ => format!("{typed:?}: the folder cannot be opened: {problem}."),
    })?;
    if !real.is_dir() {
        return Err(format!("{typed:?}: is a file, not a folder."));
    }
    if holds_everything(&real, home) {
        return Err(format!("{typed:?}: holds your whole home folder, or the whole disk. Choose a folder inside it."));
    }
    if state.is_some_and(|state| is_inside(&real, state)) {
        return Err(format!("{typed:?}: is the app's own state. Choose another folder."));
    }
    if state.is_some_and(|state| is_inside(&real, &personal::of(state))) {
        return Err(format!("{typed:?}: is your personal folder. Choose another folder."));
    }
    // (`to_str`: `None` for a path that is not text.)
    real.to_str().map(str::to_string).ok_or_else(|| format!("{typed:?}: its path is not text, so it cannot be kept."))
}

/// What was typed as a path from the top of the disk: `~/notes` starts at
/// the person's home folder. One that starts nowhere is refused: which
/// folder it is would depend on where the app was started.
fn whole_path(typed: &str, home: Option<&Path>) -> Result<PathBuf, String> {
    if typed.starts_with('/') {
        return Ok(PathBuf::from(typed));
    }
    // (`strip_prefix`: what comes after `~`, or `None` when it does not start so.)
    match (typed.strip_prefix('~'), home) {
        (Some(""), Some(home)) => Ok(home.to_path_buf()),
        (Some(rest), Some(home)) if rest.starts_with('/') => Ok(home.join(rest.trim_start_matches('/'))),
        _ => Err(format!("{typed:?}: write the folder's whole path, such as ~/notes.")),
    }
}

/// Whether a folder is the top of the disk, the home folder, or any folder
/// the home folder is in.
fn holds_everything(real: &Path, home: Option<&Path>) -> bool {
    real.parent().is_none() || home.is_some_and(|home| home.ancestors().any(|above| same_place(above, real)))
}

/// Whether a folder is the app's state folder, or inside it.
fn is_inside(real: &Path, state: &Path) -> bool {
    real.ancestors().any(|above| same_place(above, state))
}

/// The folder an instance works in, opened for its tools: what must stay
/// closed to them is closed.
pub fn open(store: &dyn Store, instance: &Instance) -> Result<DiskFolder, String> {
    let state = store.state_folder().ok_or("The app's state is on no disk, so there is no folder to work in.")?;
    let Some(works_in) = &instance.works_in else {
        return DiskFolder::make(&state.join(folder(&instance.id)));
    };
    // Checked again each time: since it was chosen, the folder may have been
    // moved, or a link to somewhere else put in its place. The path itself
    // is not said: a paired device reads this sentence on the card.
    if chosen(store, works_in).as_ref() != Ok(works_in) {
        return Err("The folder it works in is not there any more, or another was put in its place. Put it back, then press Try again.".to_string());
    }
    Ok(DiskFolder::open(Path::new(works_in))?.without(state).without(&personal::of(state)))
}

/// As `open`, for a reader who needs only the files.
pub fn files_of(store: &dyn Store, instance: &Instance) -> Result<Box<dyn Folder>, String> {
    Ok(Box::new(open(store, instance)?))
}

/// As `files_of`, for one who only looks (`seeing.rs`): `None` for an
/// instance whose own folder was never made. `open` makes that folder, and
/// looking at a page must make nothing; a folder that is not there holds
/// nothing to look at.
pub fn files_to_look_at(store: &dyn Store, instance: &Instance) -> Result<Option<Box<dyn Folder>>, String> {
    let never_made = instance.works_in.is_none() && !store.state_folder().is_some_and(|state| state.join(folder(&instance.id)).is_dir());
    if never_made {
        return Ok(None);
    }
    files_of(store, instance).map(Some)
}

// (Links and permissions as a Mac and Linux have them.)
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    /// A home folder with a project in it, whose `state` is the app's, for
    /// one test; gone when the test ends.
    struct Home(PathBuf);

    impl Home {
        fn new(test: &str) -> Home {
            let home = std::env::temp_dir().join(format!("dry-folders-{test}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&home);
            std::fs::create_dir_all(home.join("project/state/folders")).unwrap();
            std::fs::write(home.join("project/notes.txt"), "hello\n").unwrap();
            Home(std::fs::canonicalize(&home).unwrap())
        }

        fn check(&self, typed: &str) -> Result<String, String> {
            super::check(typed, Some(&self.0), Some(&self.0.join("project/state")))
        }

        /// The sentence `typed` is refused with.
        fn refused(&self, typed: &str) -> String {
            self.check(typed).unwrap_err()
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_folder_is_kept_by_its_real_path() {
        let home = Home::new("real");
        let project = home.0.join("project");
        let real = project.to_str().unwrap().to_string();
        symlink(&project, home.0.join("shortcut")).unwrap();
        for typed in [real.clone(), "~/project".into(), "~/project/".into(), "~/shortcut".into(), format!("{real}/../project")] {
            assert_eq!(home.check(&typed), Ok(real.clone()), "{typed}");
        }
    }

    #[test]
    fn a_path_that_starts_nowhere_or_is_no_folder_is_refused() {
        let home = Home::new("wrong");
        for typed in ["project", "./project", "", "~other/project"] {
            assert!(home.refused(typed).ends_with("write the folder's whole path, such as ~/notes."), "{typed}");
        }
        assert!(home.refused("~/nowhere").contains("there is no folder there"));
        assert!(home.refused("~/project/notes.txt").contains("is a file, not a folder"));
    }

    #[test]
    fn the_home_folder_and_all_that_holds_it_is_refused() {
        let home = Home::new("home");
        symlink("/", home.0.join("disk")).unwrap();
        symlink(&home.0, home.0.join("me")).unwrap();
        let above = home.0.parent().unwrap().to_str().unwrap().to_string();
        for typed in ["/", "~", "~/", "~/project/..", "~/disk", "~/me", &above] {
            assert!(home.refused(typed).contains("holds your whole home folder"), "{typed}");
        }
    }

    #[test]
    fn the_apps_own_state_is_refused() {
        let home = Home::new("state");
        symlink(home.0.join("project/state"), home.0.join("door")).unwrap();
        for typed in ["~/project/state", "~/project/state/folders", "~/door", "~/door/folders"] {
            assert!(home.refused(typed).contains("is the app's own state"), "{typed}");
        }
    }
}
