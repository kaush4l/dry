//! File formats. A format turns a file's text into a `File`, and a `File`
//! back into text. None knows what a file holds (a theme, the preferences, the page), and
//! none is special: whoever reads or writes a file gives its name, and
//! `for_file` picks the format by the name's extension. The build reads the
//! default theme the same way; it is a `theme.toml` only because the build
//! is where a mistake must stop everything, and it checks that file
//! strictly itself.
//!
//! Outside this module a file is a tree, JSON's shape, the same tree a
//! database keeps: `from_text` and `to_text` turn text into a tree and back.
//! A file's tree is an object: `name` (text, when the file gives one) and
//! one object per section, its values text. A section written twice keeps
//! its first and notes the second, except in a file that asks to repeat
//! (the page: `from_text_repeating`), where a Markdown section may repeat
//! and each repeat is kept under its own key in the tree, `card#2`.

mod markdown;
mod toml;

use serde_json::{Map, Value};

/// What stands in a file for a line break in a value: a value is one line there, or its other lines would be
/// read as lines of the file.
const BREAK: char = '\u{2028}';

/// A value on one line, each break in it as `BREAK`.
pub fn on_a_line(value: &str) -> String {
    value.replace("\r\n", "\n").replace('\n', &BREAK.to_string())
}

/// A value as it was before it stood on one line.
pub fn off_a_line(value: &str) -> String {
    value.replace(BREAK, "\n")
}

/// A file's content, whatever its format.
pub struct File {
    /// The theme's name, if the file gives one.
    pub name: Option<String>,
    /// Every section (`[light]`, `## look`, ...), in file order.
    pub sections: Vec<Section>,
    /// What the reader could not make sense of, one line each, ready to show.
    pub problems: Vec<String>,
}

/// One section and its pairs, in file order.
pub struct Section {
    pub name: String,
    pub pairs: Vec<Pair>,
}

/// One `key, value` pair, the value kept as text, as written.
pub struct Pair {
    pub key: String,
    pub value: String,
    /// Only when writing: a value shown for reference but not set (a
    /// default), written as a comment. Readers skip comments, so a pair
    /// they give is never one.
    pub is_default: bool,
}

/// What every file format does. (Java: an interface; `Toml` and
/// `Markdown` are its two implementations.)
pub trait Format {
    /// The extension of a file in this format, without the dot: `toml`.
    fn extension(&self) -> &'static str;

    /// Read a file's text. Never fails: whatever cannot be read becomes a
    /// problem in the `File`, and the rest still reads.
    fn read(&self, text: &str) -> File;

    /// Write a `File` as this format's text.
    fn write(&self, file: &File) -> String;

    /// `before` saying what `file` says: each line that says so already
    /// stays as it is, and so do the comments and the order. `built_in` has
    /// every default. `None`: this format is always written whole.
    fn amend(&self, _before: &str, _file: &File, _built_in: &File) -> Option<String> {
        None
    }

    /// Whether a section of the same name may come twice in a file (only
    /// when the reader asks to keep repeats). A TOML file cannot say
    /// `[card]` twice, so it is not so.
    fn repeats_sections(&self) -> bool {
        false
    }
}

/// What follows a section's name, in a tree's key, for its second and later
/// times in a file that repeats sections: `card`, `card#2`, `card#3`.
const REPEAT: char = '#';

/// The section's name as a file writes it, for a key of a tree that keeps
/// repeats: `card#2` is the `card` that comes a second time.
pub fn header_of(key: &str) -> &str {
    match key.rsplit_once(REPEAT) {
        Some((header, number)) if !header.is_empty() && !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()) => header,
        _ => key,
    }
}

/// Every format, in the order a folder is searched. A new format is one
/// more file here and one more entry in this list.
const FORMATS: [&dyn Format; 2] = [&toml::Toml, &markdown::Markdown];

/// The format of the file named `file_name`, by its extension, or why there
/// is none.
pub fn for_file(file_name: &str) -> Result<&'static dyn Format, String> {
    let extension = file_name.rsplit_once('.').map(|(_, extension)| extension);
    FORMATS.into_iter().find(|format| Some(format.extension()) == extension).ok_or_else(|| {
        let known: Vec<String> = FORMATS.into_iter().map(|format| format!(".{}", format.extension())).collect();
        format!("{file_name}: not a file this app reads ({})", known.join(", "))
    })
}

/// Whether a file named `file_name` is one this app reads, or why not.
pub fn readable(file_name: &str) -> Result<(), String> {
    for_file(file_name).map(|_| ())
}

/// Every name a file called `stem` can have, one per format, in the order
/// a folder is searched: `theme` gives `theme.toml`, then `theme.md`.
pub fn file_names(stem: &str) -> impl Iterator<Item = String> {
    FORMATS.into_iter().map(move |format| format!("{stem}.{}", format.extension()))
}

/// The tree a file named `file_name` holds, read from its text, and what
/// could not be read, one line each. Fails only for a file name no format
/// has: whatever else cannot be read is a problem, and the rest still reads.
pub fn from_text(file_name: &str, text: &str) -> Result<(Value, Vec<String>), String> {
    read_tree(file_name, text, false)
}

/// As `from_text`, for a file whose sections may repeat (the page, where
/// `## card` stands for each card): in a format that allows it, a section
/// written again is kept, in file order, under the key `name#2`, `name#3`.
/// Any other format reads as `from_text` does.
pub fn from_text_repeating(file_name: &str, text: &str) -> Result<(Value, Vec<String>), String> {
    read_tree(file_name, text, true)
}

fn read_tree(file_name: &str, text: &str, repeating: bool) -> Result<(Value, Vec<String>), String> {
    let format = for_file(file_name)?;
    let repeating = repeating && format.repeats_sections();
    let file = format.read(text);
    let mut problems = file.problems;
    let mut tree = Map::new();
    if let Some(name) = file.name {
        tree.insert("name".to_string(), Value::String(name));
    }
    for section in file.sections {
        let mut key = section.name.clone();
        if tree.contains_key(&key) && !repeating {
            problems.push(format!("[{}]: twice; the first is kept", section.name));
            continue;
        }
        // The second time: the first number from 2 that is free.
        let mut number = 1;
        while tree.contains_key(&key) {
            number += 1;
            key = format!("{}{REPEAT}{number}", section.name);
        }
        let pairs = section.pairs.into_iter().map(|pair| (pair.key, Value::String(pair.value)));
        tree.insert(key, Value::Object(pairs.collect()));
    }
    Ok((Value::Object(tree), problems))
}

/// The text of a file named `file_name` holding `tree`. `defaults`, the
/// same shape, hold what the document leaves as built in: each is written
/// as a comment where it belongs, so the file shows every choice and sets
/// only its own. A tree a file cannot hold (anything but a name and
/// sections of text) is refused.
pub fn to_text(file_name: &str, tree: &Value, defaults: &Value) -> Result<String, String> {
    write_tree(file_name, tree, defaults, false)
}

/// As `to_text`, for a tree that keeps repeats (see `from_text_repeating`):
/// in a format that allows it, `card#2` is written as a second `## card`.
pub fn to_text_repeating(file_name: &str, tree: &Value, defaults: &Value) -> Result<String, String> {
    write_tree(file_name, tree, defaults, true)
}

fn write_tree(file_name: &str, tree: &Value, defaults: &Value, repeating: bool) -> Result<String, String> {
    let format = for_file(file_name)?;
    Ok(format.write(&file_of(tree, defaults, repeating && format.repeats_sections())?))
}

/// The text of a file named `file_name`, now `before`, holding `tree`: only
/// the lines whose values changed are written again, where the format can
/// (Markdown); a TOML file is written whole, and so is one whose sections
/// came to stand in another order where it counts (`in_order`: the order is
/// the one on the screen). `repeating`: as `to_text_repeating`.
pub fn amended(file_name: &str, before: &str, tree: &Value, defaults: &Value, repeating: bool, in_order: bool) -> Result<String, String> {
    let format = for_file(file_name)?;
    let repeating = repeating && format.repeats_sections();
    let file = file_of(tree, defaults, repeating)?;
    let whole = format.write(&file);
    let Some(amended) = format.amend(before, &file, &file_of(&Value::Null, defaults, repeating)?) else { return Ok(whole) };
    // Kept only when it reads as the whole one does.
    let read = |text: &str| {
        let (tree, problems) = read_tree(file_name, text, repeating)?;
        let order: Vec<String> = tree.as_object().filter(|_| in_order).map(|tree| tree.keys().cloned().collect()).unwrap_or_default();
        Ok::<_, String>((tree, problems, order))
    };
    Ok(if read(&amended)? == read(&whole)? { amended } else { whole })
}

/// A tree as a file has it, each default it leaves unset among its section's pairs.
fn file_of(tree: &Value, defaults: &Value, repeating: bool) -> Result<File, String> {
    let empty = Map::new();
    let (tree, defaults) = (tree.as_object().unwrap_or(&empty), defaults.as_object().unwrap_or(&empty));
    let mut file = File { name: None, sections: Vec::new(), problems: Vec::new() };
    for key in in_order(defaults, tree) {
        if let ("name", Some(Value::String(name))) = (key.as_str(), tree.get(key)) {
            file.name = Some(name.clone());
            continue;
        }
        let (set, built_in) = (section(key, tree.get(key), &empty)?, section(key, defaults.get(key), &empty)?);
        let mut pairs = Vec::new();
        for pair_key in in_order(built_in, set) {
            let (value, is_default) = match set.get(pair_key) {
                Some(value) => (value, false),
                None => (&built_in[pair_key], true),
            };
            pairs.push(Pair { key: pair_key.clone(), value: text(key, pair_key, value)?, is_default });
        }
        let name = if repeating { header_of(key) } else { key };
        file.sections.push(Section { name: name.to_string(), pairs });
    }
    Ok(file)
}

/// The keys of `first`, then those only `second` has.
fn in_order<'a>(first: &'a Map<String, Value>, second: &'a Map<String, Value>) -> impl Iterator<Item = &'a String> {
    first.keys().chain(second.keys().filter(|key| !first.contains_key(*key)))
}

/// A section of a tree: an object, or `empty` when there is none.
fn section<'a>(key: &str, value: Option<&'a Value>, empty: &'a Map<String, Value>) -> Result<&'a Map<String, Value>, String> {
    match value {
        None => Ok(empty),
        Some(Value::Object(pairs)) => Ok(pairs),
        Some(other) => Err(format!("{key}: a file holds a name and sections, not {other}")),
    }
}

/// A value as a file writes it: text as it is, a number or yes/no as text.
fn text(section: &str, key: &str, value: &Value) -> Result<String, String> {
    match value {
        Value::String(text) => Ok(text.clone()),
        Value::Number(_) | Value::Bool(_) => Ok(value.to_string()),
        other => Err(format!("[{section}] {key}: a file holds text, not {other}")),
    }
}
