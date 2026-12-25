//! The files store: each document a file in one folder (for the app,
//! `state/`). A name is a path: `themes/ocean/theme` is the file
//! `themes/ocean/theme.md`, or `.toml`. A file's text becomes a tree by its
//! format, and a tree becomes text the same way (the core's `from_text` and
//! `to_text`), so a person can read and edit every document as it is. When
//! a Markdown file is written again only the lines whose values changed
//! are: the person's comments and the order stay. A TOML file is written whole.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use dry_core::{amended, file_names, from_text, from_text_repeating, readable, to_text, to_text_repeating};
use serde_json::Value;

use super::{Entry, Found, Store};

pub struct Files {
    root: PathBuf,
}

impl Files {
    pub fn new(root: &Path) -> Files {
        Files { root: root.to_path_buf() }
    }

    /// The folder a name's file is in, and the file's name before its
    /// extension: `themes/ocean/theme` gives `root/themes/ocean` and `theme`.
    fn place<'a>(&self, name: &'a str) -> (PathBuf, &'a str) {
        match name.rsplit_once('/') {
            Some((folder, stem)) => (self.root.join(folder), stem),
            None => (self.root.clone(), name),
        }
    }
}

impl Files {
    /// Keep `bytes` as the file `name`: its folder made if it is not there.
    fn bytes_as(&self, name: &str, bytes: &[u8], kind: Kind) -> Result<(), String> {
        let file = self.root.join(name);
        let folder = file.parent().unwrap_or(&self.root);
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        replace(&file, bytes, kind)
    }
}

/// Who may read a file the store writes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// As any file the user makes: others on this machine may read it.
    Shared,
    /// Only this machine's user (mode 600): a secret.
    Private,
}

/// Write `bytes` to a new file beside `file`, then move it over `file`, so
/// a crash part-way never leaves half a file. The new file's name is this
/// writer's own (the process and the thread), so two threads writing the
/// same file at once never take each other's new file away.
fn replace(file: &Path, bytes: &[u8], kind: Kind) -> Result<(), String> {
    // (`{:?}` of a thread's id is `ThreadId(7)`; only its digits are kept.)
    let thread: String = format!("{:?}", std::thread::current().id()).chars().filter(char::is_ascii_digit).collect();
    let next = PathBuf::from(format!("{}.{}-{thread}.next", file.display(), std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    // (On Windows a file has the rights of its folder, and no number says them.)
    #[cfg(not(unix))]
    let _ = kind;
    #[cfg(unix)]
    if kind == Kind::Private {
        // (`OpenOptionsExt::mode`: the file's Unix permissions as it is made.)
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let written = options.open(&next).and_then(|mut opened| std::io::Write::write_all(&mut opened, bytes));
    written.map_err(|e| format!("{}: {e}", next.display()))?;
    std::fs::rename(&next, file).map_err(|e| format!("{}: {e}", file.display()))
}

type Read = fn(&str, &str) -> Result<(Value, Vec<String>), String>;
type Write = fn(&str, &Value, &Value) -> Result<String, String>;

/// How a document's text becomes a tree: the page keeps a section written
/// again (a `## card` for each card); every other document keeps the first.
fn reader(name: &str) -> Read {
    if name == crate::state::PAGE { from_text_repeating } else { from_text }
}

/// How a tree becomes a document's text; the other way of `reader`.
fn writer(name: &str) -> Write {
    if name == crate::state::PAGE { to_text_repeating } else { to_text }
}

/// Every plain file under `folder`, into `all`, named from the store's
/// root. Hidden files and folders are passed over.
fn walk(root: &Path, folder: &Path, all: &mut Vec<Entry>) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        // (`file_type` does not follow a link, so a link to a folder above
        // cannot send the walk round for ever.)
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => walk(root, &path, all),
            Ok(kind) if kind.is_file() => {
                let Ok(inside) = path.strip_prefix(root) else { continue };
                let bytes = entry.metadata().map(|about| about.len()).unwrap_or(0);
                all.push(Entry { name: inside.to_string_lossy().replace('\\', "/"), kind: "file", bytes });
            }
            _ => {}
        }
    }
}

impl Store for Files {
    fn all(&self) -> Vec<Entry> {
        let mut all = Vec::new();
        walk(&self.root, &self.root, &mut all);
        all.sort_by(|a, b| a.name.cmp(&b.name));
        all
    }

    /// The first file for `name`, in the order formats are searched. Each
    /// other file for it there is noted and not read.
    fn read(&self, name: &str) -> Option<Found> {
        let (folder, stem) = self.place(name);
        let present: Vec<String> = file_names(stem).filter(|file| folder.join(file).is_file()).collect();
        let file_name = present.first()?;
        let format = file_name.rsplit_once('.').map(|(_, extension)| extension.to_string());
        let (tree, mut notes) = match std::fs::read_to_string(folder.join(file_name)) {
            Ok(text) => reader(name)(file_name, &text).unwrap_or_else(|problem| (Value::Null, vec![problem])),
            Err(e) => (Value::Null, vec![format!("{file_name}: {e}")]),
        };
        for other in &present[1..] {
            notes.push(format!("{other}: not read, the folder also has {file_name}"));
        }
        Some(Found { tree, notes, format })
    }

    /// The text first, so a format no file has writes nothing; then the
    /// folder, made if it is not there; then a new file, moved over the old
    /// one, so a crash part-way never leaves half a file.
    fn write(&self, name: &str, format: Option<&str>, tree: &Value, defaults: &Value) -> Result<(), String> {
        let (folder, stem) = self.place(name);
        let kept = file_names(stem).find(|file| folder.join(file).is_file());
        let before = kept.as_ref().and_then(|file| std::fs::read_to_string(folder.join(file)).ok());
        let file_name = kept.unwrap_or_else(|| format!("{stem}.{}", format.unwrap_or("md")));
        let text = match before {
            // The page's parts and the records show in the order they are kept in.
            Some(before) => {
                let is_page = name == crate::state::PAGE;
                amended(&file_name, &before, tree, defaults, is_page, is_page || name.starts_with("data/"))?
            }
            None => writer(name)(&file_name, tree, defaults)?,
        };
        std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        replace(&folder.join(&file_name), text.as_bytes(), Kind::Shared)
    }

    /// Every file for `name`, in whichever format: one left would be read next.
    fn remove(&self, name: &str) -> Result<(), String> {
        let (_, stem) = self.place(name);
        let folder = name.rsplit_once('/').map(|(folder, _)| format!("{folder}/")).unwrap_or_default();
        file_names(stem).try_for_each(|file| self.remove_bytes(&format!("{folder}{file}")))
    }

    /// Every folder in `folder`; none when it is not there.
    fn names(&self, folder: &str) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(self.root.join(folder)) else { return Vec::new() };
        let mut names: Vec<String> = entries
            .flatten()
            .filter(|entry| entry.path().is_dir())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// The file as it is: no format, no text. A missing file is none kept.
    fn read_bytes(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        let path = self.root.join(name);
        match std::fs::read(&path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// As `write` does: the folder made if it is not there, a new file
    /// beside the old, then moved over it, so a crash part-way never leaves
    /// half a picture.
    fn write_bytes(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        self.bytes_as(name, bytes, Kind::Shared)
    }

    /// As `write_bytes`, but only this machine's user may read the file
    /// (mode 600): a key or a token.
    fn write_private(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        self.bytes_as(name, bytes, Kind::Private)
    }

    /// A file that is not there is already as asked.
    fn remove_bytes(&self, name: &str) -> Result<(), String> {
        let path = self.root.join(name);
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("{}: {e}", path.display())),
            _ => Ok(()),
        }
    }

    /// Every plain file in `folder` that is not a document the app reads
    /// and not hidden; none when the folder is not there. A leftover
    /// `.next` file is listed: it is not a document, so callers choose by
    /// name what they take.
    fn files(&self, folder: &str) -> Vec<String> {
        self.every_file(folder).into_iter().filter(|file| readable(file).is_err()).collect()
    }

    fn every_file(&self, folder: &str) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(self.root.join(folder)) else { return Vec::new() };
        let mut files: Vec<String> = entries
            .flatten()
            .filter(|entry| entry.path().is_file())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|file| !file.starts_with('.'))
            .collect();
        files.sort();
        files
    }

    fn agents(&self) -> Result<Arc<dyn engine::Store>, String> {
        Ok(crate::chat::ink::files_in(&self.root))
    }

    fn state_folder(&self) -> Option<&Path> {
        Some(&self.root)
    }
}

// (Links and permissions as a Mac and Linux have them.)
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// An empty folder of its own for one test, under the system's temp folder.
    fn folder(test: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("dry-files-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn two_writers_of_one_file_never_lose_the_rename() {
        let root = folder("two-writers");
        let store = Files::new(&root);
        // (`thread::scope`: threads that may borrow `store`, all ended
        // before the scope does.)
        std::thread::scope(|scope| {
            for writer in 0..8 {
                let store = &store;
                scope.spawn(move || {
                    for time in 0..50 {
                        let words = format!("writer {writer}, time {time}");
                        assert_eq!(store.write_bytes("versions.txt", words.as_bytes()), Ok(()), "{words}");
                    }
                });
            }
        });
        let kept = String::from_utf8(store.read_bytes("versions.txt").unwrap().unwrap()).unwrap();
        assert!(kept.starts_with("writer ") && kept.contains(", time 49"), "one writer's last words whole: {kept}");
        assert_eq!(store.files(""), ["versions.txt"], "no new file left behind");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The person's preferences, with words of their own among the lines.
    #[test]
    fn a_preference_changed_leaves_the_persons_comments_and_order() {
        let root = folder("comments");
        let store = Files::new(&root);
        let mine = "<!-- my look -->\n\n## look\n- font: Amarante\n<!-- dark at night -->\n- variation: dark\n";
        store.write_bytes("preferences.md", mine.as_bytes()).unwrap();
        crate::tools::call(&store, "set_preferences", serde_json::json!({ "variation": "light" })).unwrap();
        let kept = String::from_utf8(store.read_bytes("preferences.md").unwrap().unwrap()).unwrap();
        assert!(kept.starts_with(&mine.replace("variation: dark", "variation: light")), "{kept}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn secrets_are_kept_readable_by_the_owner_only() {
        let root = folder("secrets");
        let store = Files::new(&root);
        store.write_private("server/key.der", b"secret").unwrap();
        store.write_bytes("server/wish.json", b"{}").unwrap();
        let mode = |name: &str| std::fs::metadata(root.join(name)).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode("server/key.der"), 0o600);
        assert_ne!(mode("server/wish.json"), 0o600, "only a secret is kept private");
        let _ = std::fs::remove_dir_all(&root);
    }
}
