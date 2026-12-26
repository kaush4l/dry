//! store/markdown.rs: the data as files a person can read and edit, over any `Files` (a folder, the
//! page's storage, memory):
//!
//! ```text
//! agents/{name}/agent.md            a line for each key (metadata), then its instructions
//! agents/{name}/memory/MEMORY.md    what it noted down
//! agents/{name}/memory/USER.md      what it knows of the person
//! agents/{name}/history.jsonl       what was said, a message a line
//! agents/{name}/history.cut.txt     what was left of a message cut short while it was written
//! skills/{name}.md                  and so each kind of record; the settings are settings.md
//! ```
//!
//! The metadata is between the first two `---` lines, one `key: value` a line; the text after it, or
//! the whole file when there is none, is the kind's text. A write changes only the lines that change.

use std::sync::Arc;

use crate::Error;
use crate::files::Files;
use crate::message::{Message, Role};
use crate::store::{Key, Kind, Note, Shape, Store, Written, checked_name, cleaned, cleaned_text};

/// The folder the agents are in.
const AGENTS: &str = "agents";
const FENCE: &str = "---";

pub struct Markdown {
    pub files: Arc<dyn Files>,
}

impl Markdown {
    pub fn new(files: Arc<dyn Files>) -> Self {
        Markdown { files }
    }

    /// The file of a record.
    pub fn path(kind: Kind, name: &str) -> String {
        match kind.shape {
            Shape::Many => format!("{}/{name}.md", kind.name),
            Shape::Agents => format!("{}/{name}/agent.md", kind.name),
            Shape::One => format!("{name}.md"),
        }
    }

    /// A record as the text of its file.
    pub fn text(kind: Kind, values: &[(String, String)]) -> String {
        changed("", "", kind, values).expect("a file with nothing in it can be read")
    }

    /// The text of a record's file, read; what is wrong says its line.
    pub fn read(kind: Kind, name: &str, text: &str) -> Result<Written, Error> {
        written(&Self::path(kind, checked_name(name)?), text, kind, name)
    }

    /// The file of an agent's messages.
    pub fn history(agent: &str) -> String {
        format!("{AGENTS}/{agent}/history.jsonl")
    }

    /// Where what is left of a message cut short is kept.
    fn cut(agent: &str) -> String {
        format!("{AGENTS}/{agent}/history.cut.txt")
    }

    fn lines(&self, agent: &str) -> Result<Lines, Error> {
        let path = Self::history(agent);
        let mut bytes = self.files.bytes(&path)?.unwrap_or_default();
        let whole = bytes.iter().rposition(|byte| *byte == b'\n').map_or(0, |at| at + 1);
        let last = bytes.split_off(whole);
        let whole = String::from_utf8(bytes).map_err(|_| Error::file(&path, "it is not UTF-8 text; save it as UTF-8, or clear this chat"))?;
        if last.iter().all(u8::is_ascii_whitespace) {
            return Ok(Lines { is_ended: last.is_empty(), whole, cut: None });
        }
        // Whole but for its line's end: someone edited the file, or that is all that was cut.
        match serde_json::from_slice::<Message>(&last) {
            Ok(_) => Ok(Lines { whole: whole + String::from_utf8_lossy(&last).trim() + "\n", is_ended: false, cut: None }),
            Err(_) => Ok(Lines { whole, is_ended: false, cut: Some(String::from_utf8_lossy(&last).into_owned()) }),
        }
    }

    fn note_path(agent: &str, note: Note) -> String {
        let file = match note {
            Note::Work => "MEMORY.md",
            Note::Person => "USER.md",
        };
        format!("{AGENTS}/{agent}/memory/{file}")
    }
}

/// An agent's messages as they are written.
struct Lines {
    /// Every line that has its end, or needs only that.
    whole: String,
    /// The file ends as `whole` does: more can be added to it as it is.
    is_ended: bool,
    /// What is left of a last message that a full disk or a stopped machine cut.
    cut: Option<String>,
}

/// Says in the chat itself that a message was lost there, and where what is left of it is.
fn was_cut(place: &str) -> Message {
    Message::now(Role::Engine, format!("The last message before this was cut short while it was written down. What is left of it is in {place}."))
}

fn line_of(message: &Message) -> String {
    serde_json::to_string(message).expect("a message is JSON") + "\n"
}

impl Store for Markdown {
    fn names(&self, kind: Kind) -> Result<Vec<String>, Error> {
        let mut names: Vec<String> = match kind.shape {
            Shape::Many => self.files.names(kind.name).iter().filter_map(|file| file.strip_suffix(".md")).map(str::to_string).collect(),
            Shape::Agents => self.files.folders(kind.name),
            Shape::One => vec![kind.name.to_string()],
        };
        // One that cannot be read is listed too: whoever asks for it is told why.
        let is_there = |name: &str| !matches!(self.files.bytes(&Self::path(kind, name)), Ok(None));
        // Many: what is listed is a file already, but not always one of ours (`._brief.md`).
        names.retain(|name| checked_name(name).is_ok() && (kind.shape == Shape::Many || is_there(name)));
        names.sort();
        Ok(names)
    }

    fn record(&self, kind: Kind, name: &str) -> Result<Option<Written>, Error> {
        let path = Self::path(kind, checked_name(name)?);
        self.files.read(&path)?.map(|text| written(&path, &text, kind, name)).transpose()
    }

    fn write(&self, kind: Kind, name: &str, values: &[(String, String)]) -> Result<(), Error> {
        let values = cleaned(kind, name, values)?;
        let path = Self::path(kind, name);
        let before = self.files.read(&path)?.unwrap_or_default();
        // A file that cannot be read is the person's to mend: it is not written over.
        written(&path, &before, kind, name)?;
        let after = changed(&path, &before, kind, &values)?;
        self.files.write(&path, &after)
    }

    fn remove(&self, kind: Kind, name: &str) -> Result<(), Error> {
        checked_name(name)?;
        match kind.shape {
            Shape::Agents => self.files.remove(&format!("{}/{name}", kind.name)),
            _ => self.remove_record(kind, name),
        }
    }

    fn remove_record(&self, kind: Kind, name: &str) -> Result<(), Error> {
        self.files.remove(&Self::path(kind, checked_name(name)?))
    }

    fn note(&self, agent: &str, note: Note) -> Result<String, Error> {
        let text = self.files.read(&Self::note_path(checked_name(agent)?, note))?;
        Ok(cleaned_text(&text.unwrap_or_default()))
    }

    fn set_note(&self, agent: &str, note: Note, text: &str) -> Result<(), Error> {
        let path = Self::note_path(checked_name(agent)?, note);
        let text = cleaned_text(text);
        if text.is_empty() {
            return self.files.remove(&path);
        }
        // One that cannot be read is not written over: nobody has seen what would go.
        self.files.read(&path)?;
        self.files.write(&path, &format!("{text}\n"))
    }

    fn messages(&self, agent: &str) -> Result<Vec<Message>, Error> {
        let path = Self::history(checked_name(agent)?);
        let Lines { whole, cut, .. } = self.lines(agent)?;
        let mut messages = Vec::new();
        for (n, line) in whole.lines().enumerate().filter(|(_, line)| !line.trim().is_empty()) {
            messages.push(serde_json::from_str(line).map_err(|e| Error::file(format!("{path}:{}", n + 1), e.to_string()))?);
        }
        // (Said at the time of the one before it: whoever reads it twice reads the same.)
        let at = messages.last().map(|before: &Message| before.at.clone());
        messages.extend(cut.map(|_| was_cut(&path)).map(|said| Message { at: at.unwrap_or_else(|| said.at.clone()), ..said }));
        Ok(messages)
    }

    fn append(&self, agent: &str, messages: &[Message]) -> Result<(), Error> {
        let path = Self::history(checked_name(agent)?);
        if messages.is_empty() {
            return Ok(());
        }
        let added: String = messages.iter().map(line_of).collect();
        let Lines { whole, is_ended, cut } = self.lines(agent)?;
        if is_ended {
            return self.files.append(&path, &added);
        }
        let Some(cut) = cut else {
            return self.files.write(&path, &(whole + &added));
        };
        // Aside first: until the chat is written without it, it is in both.
        self.files.append(&Self::cut(agent), &format!("{cut}\n"))?;
        self.files.write(&path, &(whole + &line_of(&was_cut(&Self::cut(agent))) + &added))
    }

    fn clear(&self, agent: &str) -> Result<(), Error> {
        self.files.remove(&Self::history(checked_name(agent)?))?;
        self.files.remove(&Self::cut(agent))
    }

    fn remembering(&self) -> Result<Vec<String>, Error> {
        // One that cannot be read counts: whoever reads it is told why.
        let has_text = |path: String| self.files.bytes(&path).map_or(true, |bytes| bytes.is_some_and(|bytes| !bytes.trim_ascii().is_empty()));
        let remembers = |agent: &String| has_text(Self::history(agent)) || Note::EVERY.iter().any(|note| has_text(Self::note_path(agent, *note)));
        Ok(self.files.folders(AGENTS).into_iter().filter(remembers).collect())
    }
}

/// A file's two parts, as they are written.
struct Parts<'a> {
    /// The lines between the two `---`; none when the file has no metadata.
    metadata: Option<Vec<&'a str>>,
    body: &'a str,
}

fn parts<'a>(path: &str, text: &'a str) -> Result<Parts<'a>, Error> {
    // split_inclusive: each line keeps its own end, so what is put back is what was there.
    let mut lines = text.split_inclusive('\n');
    let Some(first) = lines.next().filter(|line| line.trim() == FENCE) else {
        return Ok(Parts { metadata: None, body: text });
    };
    let mut read = first.len();
    let mut metadata = Vec::new();
    for line in lines {
        read += line.len();
        if line.trim() == FENCE {
            return Ok(Parts { metadata: Some(metadata), body: &text[read..] });
        }
        metadata.push(line);
    }
    Err(Error::file(path, "the metadata is never closed with ---"))
}

fn key_of(line: &str) -> Option<&str> {
    line.split_once(':').map(|(key, _)| key.trim())
}

/// A file read into its keys, each with its line.
fn written(path: &str, text: &str, kind: Kind, name: &str) -> Result<Written, Error> {
    let Parts { metadata, body } = parts(path, text)?;
    let mut keys: Vec<Key> = Vec::new();
    for (n, line) in metadata.iter().flatten().enumerate().filter(|(_, line)| !line.trim().is_empty()) {
        let place = format!("{path}:{}", n + 2);
        let (key, value) = line.split_once(':').ok_or_else(|| Error::file(&place, format!("expected 'key: value', found {:?}", line.trim_end())))?;
        let (key, value) = (key.trim(), value.trim());
        if keys.iter().any(|before| before.key == key) {
            return Err(Error::file(place, format!("{key}: written twice")));
        }
        if key == "name" && value != name {
            return Err(Error::file(place, format!("name: this one is {name}, as its file is named")));
        }
        if kind.text == Some(key) {
            return Err(Error::file(place, format!("{key}: it is the text under the metadata, not a line of it")));
        }
        if key != "name" && !value.is_empty() {
            keys.push(Key { key: key.to_string(), value: value.to_string(), place });
        }
    }
    let body = cleaned_text(body);
    if let (Some(key), false) = (kind.text, body.is_empty()) {
        let line = metadata.map_or(1, |lines| lines.len() + 3);
        keys.push(Key { key: key.to_string(), value: body, place: format!("{path}:{line}") });
    }
    Ok(Written { place: format!("{path}:1"), keys })
}

/// The file's text with these values: a line that says the same stays as it is written.
fn changed(path: &str, before: &str, kind: Kind, values: &[(String, String)]) -> Result<String, Error> {
    let Parts { metadata, body } = parts(path, before)?;
    let is_text = |key: &str| kind.text == Some(key);
    let given = |key: &str| values.iter().find(|(name, _)| name == key).map(|(_, value)| value.as_str());
    let had_metadata = metadata.is_some();
    let mut lines: Vec<String> = Vec::new();
    let mut known: Vec<&str> = Vec::new();
    for line in metadata.into_iter().flatten() {
        let Some(key) = key_of(line).filter(|key| *key != "name") else {
            lines.push(line.to_string());
            continue;
        };
        known.push(key);
        let value = line.split_once(':').map_or("", |(_, value)| value.trim());
        match given(key) {
            Some(new) if new == value => lines.push(line.to_string()),
            Some(new) => lines.push(format!("{key}: {new}\n")),
            None => {}
        }
    }
    for (key, value) in values.iter().filter(|(key, _)| !is_text(key) && !known.contains(&key.as_str())) {
        lines.push(format!("{key}: {value}\n"));
    }
    let text = kind.text.and_then(given).unwrap_or_default();
    // A kind with no text: what a person wrote there is not ours to change.
    let body = match kind.text.is_none() || cleaned_text(body) == text {
        true => body.to_string(),
        false if text.is_empty() => String::new(),
        false => format!("{text}\n"),
    };
    // A text that starts with `---` would be read as metadata, were there none before it.
    if lines.is_empty() && !had_metadata && !body.trim_start().starts_with(FENCE) {
        return Ok(body);
    }
    Ok(format!("{FENCE}\n{}{FENCE}\n{body}", lines.concat()))
}
