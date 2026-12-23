//! The history: everything an engine heard, asked and said, one entry after another.
//!
//! It is only ever appended to, and every entry is written before anyone is told about it.
//! So the file is the truth: an engine in memory is a cache of it, and a restart reads it back.
//!
//! As text, each entry is a `## kind` line, then what it holds:
//!
//!   ## user
//!   Count to eight.
//!
//!   ## asking
//!   the model, with 1 message
//!
//!   ## model
//!   {"say": "1", "done": "no"}

use std::io::Write;
use std::path::PathBuf;

/// What kind of thing an entry records.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// The person's words, which start a task.
    User,
    /// The person's words while a task runs: heard before the model is asked again.
    Steer,
    /// The model is being asked. Its text says with what.
    Asking,
    /// The model's words, as it gave them.
    Model,
    /// The task finished: the model said it was done.
    Done,
    /// The person stopped the task.
    Stopped,
    /// The task could not go on. Its text says why.
    Failed,
}

impl Kind {
    pub const ALL: [Kind; 7] =
        [Kind::User, Kind::Steer, Kind::Asking, Kind::Model, Kind::Done, Kind::Stopped, Kind::Failed];

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::User => "user",
            Kind::Steer => "steer",
            Kind::Asking => "asking",
            Kind::Model => "model",
            Kind::Done => "done",
            Kind::Stopped => "stopped",
            Kind::Failed => "failed",
        }
    }

    fn parse(word: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.as_str() == word)
    }
}

/// One entry. `seq` is its place in the history, counting from 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub seq: usize,
    pub kind: Kind,
    pub text: String,
}

/// Whether the last task in these entries is still going: it began and has not ended.
pub fn unfinished(entries: &[Entry]) -> bool {
    let mut going = false;
    for e in entries {
        match e.kind {
            Kind::User => going = true,
            Kind::Done | Kind::Stopped | Kind::Failed => going = false,
            Kind::Steer | Kind::Asking | Kind::Model => {}
        }
    }
    going
}

/// Where histories are kept. Send + Sync: shared by the pages and every engine.
pub trait HistoryStore: Send + Sync {
    /// Every entry of `name`, oldest first. None yet: empty.
    fn read(&self, name: &str) -> Result<Vec<Entry>, String>;
    /// Writes one more entry at the end, and gives it back with its `seq`.
    fn append(&self, name: &str, kind: Kind, text: &str) -> Result<Entry, String>;
    /// Makes an empty history for `name`, so the instance is listed before it is told anything.
    fn create(&self, name: &str) -> Result<(), String>;
    /// Every history kept, by name, in name order.
    fn names(&self) -> Result<Vec<String>, String>;
}

/// Keeps `{folder}/{name}.md`.
pub struct MarkdownHistory {
    pub folder: PathBuf,
}

impl MarkdownHistory {
    fn path(&self, name: &str) -> PathBuf {
        self.folder.join(format!("{name}.md"))
    }
}

impl HistoryStore for MarkdownHistory {
    fn read(&self, name: &str) -> Result<Vec<Entry>, String> {
        let path = self.path(name);
        match std::fs::read_to_string(&path) {
            Ok(text) => parse(&text).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    fn append(&self, name: &str, kind: Kind, text: &str) -> Result<Entry, String> {
        // One writer per engine (its runner), so counting and then appending cannot race.
        let seq = self.read(name)?.len() + 1;
        let path = self.path(name);
        std::fs::create_dir_all(&self.folder).map_err(|e| format!("{}: {e}", self.folder.display()))?;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        file.write_all(to_text(kind, text).as_bytes())
            .and_then(|()| file.sync_data())
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Entry { seq, kind, text: text.trim().to_string() })
    }

    fn create(&self, name: &str) -> Result<(), String> {
        std::fs::create_dir_all(&self.folder).map_err(|e| format!("{}: {e}", self.folder.display()))?;
        let path = self.path(name);
        std::fs::OpenOptions::new().create(true).append(true).open(&path).map(drop).map_err(|e| format!("{}: {e}", path.display()))
    }

    fn names(&self) -> Result<Vec<String>, String> {
        let files = match std::fs::read_dir(&self.folder) {
            Ok(files) => files,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(format!("{}: {e}", self.folder.display())),
        };
        let mut names: Vec<String> = files
            .filter_map(|file| file.ok()?.file_name().to_str()?.strip_suffix(".md").map(String::from))
            .collect();
        names.sort();
        Ok(names)
    }
}

/// One entry as text. A line of its own that starts with `## ` would read as a new entry,
/// so it is written as `\## ` and read back without the `\`.
fn to_text(kind: Kind, text: &str) -> String {
    let body: Vec<String> = text
        .trim()
        .lines()
        .map(|l| if l.starts_with("## ") || l.starts_with('\\') { format!("\\{l}") } else { l.to_string() })
        .collect();
    format!("## {}\n{}\n\n", kind.as_str(), body.join("\n"))
}

fn parse(text: &str) -> Result<Vec<Entry>, String> {
    let mut entries: Vec<Entry> = Vec::new();
    for line in text.lines() {
        if let Some(word) = line.strip_prefix("## ") {
            let kind = Kind::parse(word).ok_or(format!("`## {word}` is not a kind of entry"))?;
            entries.push(Entry { seq: entries.len() + 1, kind, text: String::new() });
        } else if let Some(last) = entries.last_mut() {
            last.text.push_str(line.strip_prefix('\\').unwrap_or(line));
            last.text.push('\n');
        } else if !line.trim().is_empty() {
            return Err(format!("text before the first entry: {line}"));
        }
    }
    for e in &mut entries {
        e.text = e.text.trim().to_string();
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appended_entries_read_back_the_same() {
        let folder = tempfile::tempdir().unwrap();
        let store = MarkdownHistory { folder: folder.path().into() };
        let first = store.append("chat", Kind::User, "hello\n## not a heading\n\\back").unwrap();
        let second = store.append("chat", Kind::Model, "{\"say\": \"hi\"}").unwrap();
        assert_eq!((first.seq, second.seq), (1, 2));
        assert_eq!(store.read("chat").unwrap(), vec![first, second]);
    }

    #[test]
    fn a_task_is_unfinished_until_it_ends() {
        let e = |kind| Entry { seq: 0, kind, text: String::new() };
        assert!(!unfinished(&[]));
        assert!(unfinished(&[e(Kind::User), e(Kind::Asking), e(Kind::Model)]));
        assert!(!unfinished(&[e(Kind::User), e(Kind::Model), e(Kind::Done)]));
        assert!(!unfinished(&[e(Kind::User), e(Kind::Stopped)]));
    }
}
