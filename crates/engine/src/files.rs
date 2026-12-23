//! files.rs: where the app's files are read and written, by their path in the app's folder
//! (`agents/chat/agent.md`, `agents/chat/history.jsonl`). On this Mac: a folder (`Disk`). In a browser: the
//! page's storage, over the files built into the app (in the chat crate). In tests: `Memory`.

use std::collections::{BTreeMap, BTreeSet};
#[cfg(not(target_family = "wasm"))]
use std::{fs, io::{self, ErrorKind, Write}, path::Path};
use std::sync::Mutex;
#[cfg(not(target_family = "wasm"))]
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::Error;

pub trait Files: Send + Sync {
    /// A file's bytes; none when there is no such file. One that is there and cannot be read is an
    /// error: taken for none, it would be written over.
    fn bytes(&self, path: &str) -> Result<Option<Vec<u8>>, Error>;
    /// Keeps the file as this text. When it cannot, the file is as it was.
    fn write(&self, path: &str, text: &str) -> Result<(), Error>;
    /// Every file's name, without its folder, in one folder: `skills` → `brief.md`, `build.md`.
    fn names(&self, folder: &str) -> Vec<String>;
    /// Every folder's name in one folder: `agents` → `builder`, `chat`.
    fn folders(&self, folder: &str) -> Vec<String>;
    /// Removes a file, or a folder with all that is in it. One that is not there is removed already.
    fn remove(&self, path: &str) -> Result<(), Error>;

    /// A file's text, as `bytes` gives it.
    fn read(&self, path: &str) -> Result<Option<String>, Error> {
        let text = self.bytes(path)?.map(String::from_utf8).transpose();
        text.map_err(|_| Error::file(path, "it is not UTF-8 text; save it as UTF-8, or remove it"))
    }

    fn append(&self, path: &str, text: &str) -> Result<(), Error> {
        let before = self.read(path)?.unwrap_or_default();
        self.write(path, &(before + text))
    }
}

/// Files held in memory, by path. Starts from the files given.
#[derive(Default)]
pub struct Memory(Mutex<BTreeMap<String, String>>);

impl Memory {
    pub fn of<'a>(files: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        Memory(Mutex::new(files.into_iter().map(|(path, text)| (path.to_string(), text.to_string())).collect()))
    }
}

impl Files for Memory {
    fn bytes(&self, path: &str) -> Result<Option<Vec<u8>>, Error> {
        Ok(self.0.lock().unwrap().get(path).map(|text| text.clone().into_bytes()))
    }

    fn write(&self, path: &str, text: &str) -> Result<(), Error> {
        self.0.lock().unwrap().insert(path.to_string(), text.to_string());
        Ok(())
    }

    fn names(&self, folder: &str) -> Vec<String> {
        let prefix = format!("{folder}/");
        self.0.lock().unwrap().keys().filter_map(|path| path.strip_prefix(&prefix)).filter(|name| !name.contains('/')).map(str::to_string).collect()
    }

    fn folders(&self, folder: &str) -> Vec<String> {
        folders_of(self.0.lock().unwrap().keys().map(String::as_str), folder)
    }

    fn remove(&self, path: &str) -> Result<(), Error> {
        self.0.lock().unwrap().retain(|kept, _| !is_in(kept, path));
        Ok(())
    }
}

/// The folders right inside `folder`, read from whole paths: for files kept with no folders of
/// their own.
pub fn folders_of<'a>(paths: impl Iterator<Item = &'a str>, folder: &str) -> Vec<String> {
    let prefix = format!("{folder}/");
    let inside: BTreeSet<&str> = paths.filter_map(|path| path.strip_prefix(&prefix)?.split_once('/')).map(|(name, _)| name).collect();
    inside.into_iter().map(str::to_string).collect()
}

/// Whether the file `kept` is `path`, or is somewhere in the folder `path`.
pub fn is_in(kept: &str, path: &str) -> bool {
    kept.strip_prefix(path).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// A folder on this Mac.
#[cfg(not(target_family = "wasm"))]
pub struct Disk(pub std::path::PathBuf);

#[cfg(not(target_family = "wasm"))]
impl Files for Disk {
    fn bytes(&self, path: &str) -> Result<Option<Vec<u8>>, Error> {
        match fs::read(self.0.join(path)) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(problem) if matches!(problem.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(None),
            Err(problem) => Err(Error::file(path, problem.to_string())),
        }
    }

    fn write(&self, path: &str, text: &str) -> Result<(), Error> {
        replaced(&self.0.join(path), text).map_err(|e| Error::file(path, e.to_string()))
    }

    fn append(&self, path: &str, text: &str) -> Result<(), Error> {
        added(&self.0.join(path), text).map_err(|e| Error::file(path, e.to_string()))
    }

    fn names(&self, folder: &str) -> Vec<String> {
        self.inside(folder, false)
    }

    fn folders(&self, folder: &str) -> Vec<String> {
        self.inside(folder, true)
    }

    fn remove(&self, path: &str) -> Result<(), Error> {
        let full = self.0.join(path);
        let removed = if full.is_dir() { fs::remove_dir_all(&full) } else { fs::remove_file(&full) };
        match removed {
            Err(problem) if problem.kind() != ErrorKind::NotFound => Err(Error::file(path, problem.to_string())),
            _ => Ok(()),
        }
    }
}

#[cfg(not(target_family = "wasm"))]
impl Disk {
    /// The names in a folder, in order: its folders, or its files.
    fn inside(&self, folder: &str, folders: bool) -> Vec<String> {
        let entries = fs::read_dir(self.0.join(folder)).into_iter().flatten().flatten();
        let mut names: Vec<String> = entries.filter(|entry| entry.path().is_dir() == folders).filter_map(|entry| entry.file_name().into_string().ok()).collect();
        names.sort();
        names
    }
}

/// Puts a new text in a file's place: written beside it, on the disk whole, then given its name. A
/// full disk or a machine that stops leaves the old text, never a half one.
#[cfg(not(target_family = "wasm"))]
fn replaced(path: &Path, text: &str) -> io::Result<()> {
    // (A link stays a link: the file it leads to is the one replaced.)
    let path = &fs::canonicalize(path).unwrap_or(path.to_path_buf());
    let folder = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(folder)?;
    // A name of this write's own: another may write the same file now.
    static WRITES: AtomicUsize = AtomicUsize::new(0);
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let beside = folder.join(format!(".{name}.{}-{}.new", std::process::id(), WRITES.fetch_add(1, Ordering::Relaxed)));
    let done = written_beside(&beside, path, text).and_then(|()| fs::rename(&beside, path));
    if done.is_err() {
        // There is none when it could not even be made.
        let _ = fs::remove_file(&beside);
        return done;
    }
    settle_names(folder);
    Ok(())
}

/// The new file, whole on the disk, allowing what the old one allows.
#[cfg(not(target_family = "wasm"))]
fn written_beside(beside: &Path, path: &Path, text: &str) -> io::Result<()> {
    let old = match fs::OpenOptions::new().write(true).open(path) {
        Ok(old) => Some(old.metadata()?.permissions()),
        Err(problem) if problem.kind() == ErrorKind::NotFound => None,
        // One the person closed to writing is not written.
        Err(problem) => return Err(problem),
    };
    let mut new = fs::OpenOptions::new().write(true).create_new(true).open(beside)?;
    if let Some(permissions) = old {
        new.set_permissions(permissions)?;
    }
    new.write_all(text.as_bytes())?;
    new.sync_all()
}

/// Adds to the end of a file, on the disk when it returns. What could be added only in part is taken
/// off again.
#[cfg(not(target_family = "wasm"))]
fn added(path: &Path, text: &str) -> io::Result<()> {
    let folder = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(folder)?;
    let is_new = !path.exists();
    let mut file = fs::OpenOptions::new().create(true).append(true).open(path)?;
    let before = file.metadata()?.len();
    let done = file.write_all(text.as_bytes()).and_then(|()| file.sync_data());
    if done.is_err() {
        // The first problem is the one to tell; a half line left here is mended by whoever reads it.
        let _ = file.set_len(before);
        return done;
    }
    if is_new {
        settle_names(folder);
    }
    Ok(())
}

/// The names in a folder are on the disk too, where the system lets a folder be asked that. What the
/// files hold is safe without it.
#[cfg(not(target_family = "wasm"))]
fn settle_names(folder: &Path) {
    let _ = fs::File::open(folder).and_then(|folder| folder.sync_all());
}
