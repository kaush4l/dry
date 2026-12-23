//! Where a run is kept between steps, and between two starts of the
//! program. A `Keeper` keeps it; `InFile` keeps it in a file, as pretty
//! JSON, so a person can open and read it.
//!
//! A save writes the whole run to `<file>.saving` first, makes sure it is
//! on the disk, then renames it over the file. A rename is all or nothing,
//! so a crash or a power cut in the middle of a save leaves the last whole
//! run, never half of one.
//!
//! (Java: `Keeper` is an interface. `InFile` keeps runs in a file; the app
//! or a server may keep them elsewhere; `Refusing` fails every time, for
//! the tests.)

use dry_core::engine::Run;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

/// Keeps a run after every step, so it can be carried on later.
// (`: Send`: a keeper may be handed to another thread with its host.)
pub trait Keeper: Send {
    /// Keep the run as it is now, or say why it could not be kept.
    fn keep(&mut self, run: &Run) -> Result<(), String>;
}

/// Keeps the run in one file.
#[derive(Clone, Debug, PartialEq)]
pub struct InFile {
    pub file: PathBuf,
}

impl Keeper for InFile {
    fn keep(&mut self, run: &Run) -> Result<(), String> {
        save(run, &self.file)
    }
}

/// A keeper that never keeps: every save fails, for the tests.
#[cfg(test)]
pub struct Refusing;

#[cfg(test)]
impl Keeper for Refusing {
    fn keep(&mut self, _run: &Run) -> Result<(), String> {
        Err("The run cannot be kept (a test).".to_string())
    }
}

/// Save the run in the file, making the file's folder if needed.
pub fn save(run: &Run, file: &Path) -> Result<(), String> {
    let text = serde_json::to_string_pretty(run).map_err(|problem| format!("The run cannot be put into words for its file: {problem}."))?;
    if let Some(folder) = file.parent() {
        // (A bare file name has an empty folder: the folder the program runs in.)
        if !folder.as_os_str().is_empty() {
            fs::create_dir_all(folder).map_err(|problem| format!("{}: the run's folder cannot be made: {problem}.", folder.display()))?;
        }
    }
    let saving = saving_name(file);
    write_to_disk(&saving, &text).map_err(|problem| format!("{}: the run cannot be saved: {problem}.", saving.display()))?;
    fs::rename(&saving, file).map_err(|problem| format!("{}: the run cannot be saved: {problem}.", file.display()))
}

/// Write the text to a file and wait until it is on the disk, not only in
/// the system's memory.
fn write_to_disk(file: &Path, text: &str) -> std::io::Result<()> {
    let mut opened = fs::File::create(file)?;
    opened.write_all(text.as_bytes())?;
    opened.sync_all()
}

/// The run in the file, opened to carry on; or a new run for the engine
/// named, when there is no file yet. A run of another engine is refused.
pub fn open(file: &Path, engine: &str) -> Result<Run, String> {
    // Only "not there" means a new run. A file that is there but cannot be
    // read is a problem: starting anew would replace it at the first save.
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(problem) if problem.kind() == ErrorKind::NotFound => return Ok(Run::new(engine)),
        Err(problem) => return Err(format!("{}: the saved run cannot be read: {problem}.", file.display())),
    };
    let run: Run = serde_json::from_str(&text).map_err(|problem| format!("{}: is not a saved run: {problem}.", file.display()))?;
    if run.engine != engine {
        return Err(format!("{}: is a run of {}, not of {engine}. Give another file with --run.", file.display(), run.engine));
    }
    Ok(run.reopened())
}

/// The name a run is written under before it takes the file's place.
fn saving_name(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(".saving");
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;
    use dry_core::engine::Turn;

    #[test]
    fn a_saved_run_opens_the_same() {
        let scratch = Scratch::new("saved-same");
        let file = scratch.path.join(".dry/run.json");
        let mut run = Run::new("helper");
        run.turns.push(Turn::Person { words: "Hi".into() });
        InFile { file: file.clone() }.keep(&run).unwrap();
        assert_eq!(open(&file, "helper").unwrap(), run);
        assert!(!saving_name(&file).exists());
    }

    #[test]
    fn no_file_is_a_new_run() {
        let scratch = Scratch::new("saved-none");
        assert_eq!(open(&scratch.path.join("run.json"), "helper").unwrap(), Run::new("helper"));
    }

    #[test]
    fn a_file_that_is_not_a_run_is_said() {
        let scratch = Scratch::new("saved-bad");
        let file = scratch.path.join("run.json");
        fs::write(&file, "not json").unwrap();
        assert!(open(&file, "helper").unwrap_err().contains("is not a saved run"));
    }

    #[test]
    fn a_run_of_another_engine_is_refused() {
        let scratch = Scratch::new("saved-other-engine");
        let file = scratch.path.join("run.json");
        save(&Run::new("writer"), &file).unwrap();
        assert!(open(&file, "helper").unwrap_err().contains("is a run of writer, not of helper"));
    }

    #[test]
    fn a_run_file_that_cannot_be_read_is_not_replaced() {
        let scratch = Scratch::new("saved-unreadable");
        // A folder where the file should be: it is there, and cannot be read as text.
        let file = scratch.path.join("run.json");
        fs::create_dir_all(&file).unwrap();
        assert!(open(&file, "helper").unwrap_err().contains("cannot be read"));
    }
}
