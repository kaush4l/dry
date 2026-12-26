//! lists.rs: the kind `list`: records of one sort that the person keeps, on a page of their own. Its text is
//! an object's, with how the page shows them. The code writes the rest: the object, a card with one record's
//! change and removal, and the page with its form. They are files like any other, read and changed as such.
//!
//! ```text
//!   list/films ─► object/films · component/films-card · page/films ─► one plan, one question
//!              ◄─ read back from the three, for as long as the last two are as the code writes them
//! ```

use dry_core::ui::{File, ValueKind, Word, titled, values_of_object, word};

use super::{Plan, Press, Step, Thing, Want, ui};
use crate::state;
use crate::store::Store;

/// The kinds a list is written as: who may not see or change one of these may not by a list either.
pub const MADE_OF: [&str; 3] = ["object", "component", "page"];

/// The section of a list's text that says how its page shows them; the rest of the text is the object's.
const SHOWN: &str = "## page";
/// How they stand where the text does not say.
const ORDER: &str = "order: newest first";

/// With more values than this the page's form is folded away, so that what is in the list is seen first.
const FEW: usize = 3;

/// The three files of a list, each with its folder and its text.
type Written = [(&'static str, String, String); 3];

/// The files a list is kept in, by their kind and name.
fn parts(name: &str) -> [(&'static str, String); 3] {
    [(MADE_OF[0], name.to_string()), (MADE_OF[1], format!("{name}-card")), (MADE_OF[2], name.to_string())]
}

fn folder(kind: &str) -> &'static str {
    ui::folder_of(kind).expect("a list is made of kinds of the UI")
}

/// A list's text, apart: the object's, and the lines on how its page shows them.
fn split(text: &str) -> Result<(String, Vec<String>), String> {
    let (mut object, mut shown, mut is_shown) = (Vec::new(), Vec::new(), false);
    for (at, line) in text.lines().enumerate() {
        match line.trim() {
            SHOWN => is_shown = true,
            _ if !is_shown => object.push(line),
            "" => {}
            heading if heading.starts_with("## ") => (is_shown, _) = (false, object.push(line)),
            said => match said.strip_prefix("- ").filter(|said| said.starts_with("order:") || said.starts_with("only:")) {
                Some(said) => shown.push(said.to_string()),
                None => return Err(format!("line {}: `{said}`: `{SHOWN}` of a list has only `- order: ...` and `- only: ...`. For more on its page, change the page once it is there", at + 1)),
            },
        }
    }
    Ok((format!("{}\n", object.join("\n").trim()), shown))
}

/// The word behind this key, as a file points at it: the page then speaks the person's language.
fn say(word: Word) -> String {
    format!("{{{}}}", word.key())
}

/// The three files of the list `name`, as the code writes them.
fn written(name: &str, text: &str) -> Result<Written, String> {
    let (object, mut shown) = split(text)?;
    let held = values_of_object(name, &object).map_err(|problems| problems.join("\n"))?;
    if !shown.iter().any(|line| line.starts_with("order:")) {
        shown.insert(0, ORDER.to_string());
    }
    let shown: String = shown.iter().map(|line| format!("    - {line}\n")).collect();
    let about = object.split("\n## ").next().unwrap_or_default().trim();
    let add = say(word::LISTS_ADD);
    let form = match held.len() > FEW {
        true => format!("- collapsible: {}\n  - form: {name}\n    - button: {add}\n", say(word::LISTS_NEW)),
        false => format!("- form: {name}\n  - button: {add}\n"),
    };
    let page = format!(
        "{about}\n\n## content\n- page-title\n{form}- grid\n  - {name}-card: {name}\n{shown}    - empty: {}\n",
        say(word::LISTS_EMPTY)
    );
    let (first, _) = held.first().ok_or_else(|| format!("{name}: it holds nothing: add `## data`"))?;
    let card = format!(
        "One of {name}, with its change and its removal.\n\n## layout\n- card: {{{first}}}\n{values}  - row\n    - dialog: {edit}\n      - form\n    - dialog: {remove}\n      - label: {{{first}}}\n      - button.danger: {remove}\n        - call: remove\n",
        values = values(name, &held[1..]),
        edit = say(word::LISTS_EDIT),
        remove = say(word::LISTS_REMOVE)
    );
    let [(_, object_name), (_, card_name), (_, page_name)] = parts(name);
    Ok([(folder(MADE_OF[0]), object_name, object), (folder(MADE_OF[1]), card_name, card), (folder(MADE_OF[2]), page_name, page)])
}

/// The lines of the card for every value after the first, each as its kind is best read: a yes or no is
/// turned there, tags stand in a row, and what could not be told apart without it has its name before it.
fn values(name: &str, rest: &[(String, ValueKind)]) -> String {
    let is_words = |kind: &ValueKind| matches!(kind, ValueKind::Text | ValueKind::OptionalText | ValueKind::OneOf(_));
    let is_alone = rest.iter().filter(|(_, kind)| is_words(kind)).count() == 1;
    let line = |(value, kind): &(String, ValueKind)| match kind {
        ValueKind::YesNo => format!("  - setting: {}\n    - change: {name}.{value}\n", titled(value)),
        ValueKind::List => format!("  - row\n    - tag.quiet.small: {{{value}}}\n"),
        ValueKind::Lines => format!("  - label: {{{value}}}\n"),
        kind if is_words(kind) && is_alone => format!("  - label: {{{value}}}\n"),
        _ => format!("  - label: {}: {{{value}}}\n", titled(value)),
    };
    rest.iter().map(line).collect()
}

/// The text of the list `name`, and whether its card and its page are as the code writes them; none where
/// one of the three is not there.
fn kept(store: &dyn Store, name: &str) -> Option<(String, bool)> {
    let [object, card, page] = parts(name).map(|(kind, name)| state::read_text(store, &state::ui_file(folder(kind), &name)).ok().flatten());
    let (object, card, page) = (object?, card?, page?);
    let inside = |line: &str| line.strip_prefix("    - ").filter(|said| said.starts_with("order:") || said.starts_with("only:")).map(str::to_string);
    let shown: Vec<String> = page.lines().filter_map(inside).collect();
    let mut text = object.clone();
    if shown != [ORDER] {
        text = format!("{}\n\n{SHOWN}\n{}", object.trim_end(), shown.iter().map(|line| format!("- {line}\n")).collect::<String>());
    }
    let is_as_written = written(name, &text).is_ok_and(|[_, (_, _, own_card), (_, _, own_page)]| own_card == card && own_page == page);
    Some((text, is_as_written))
}

pub fn theirs(store: &dyn Store) -> Vec<String> {
    ui::theirs(store, MADE_OF[0]).into_iter().filter(|name| kept(store, name).is_some()).collect()
}

pub fn list(store: &dyn Store) -> Vec<(String, String)> {
    theirs(store).into_iter().map(|name| (name, String::new())).collect()
}

pub fn read(store: &dyn Store, name: &str) -> Result<Thing, String> {
    let (text, _) = kept(store, name).ok_or_else(|| format!("{name}: there is no list by that name"))?;
    Ok(Thing { text, ..Thing::default() })
}

pub fn used_by(store: &dyn Store, name: &str) -> Vec<String> {
    let broken = ui::with_files(store, &gone(name)).map(|(_, broken)| broken).unwrap_or_default();
    if broken.is_empty() { broken } else { [vec![format!("{name}: not taken away: it breaks")], broken].concat() }
}

/// The three with no text: taken away.
fn gone(name: &str) -> Vec<File> {
    parts(name).into_iter().map(|(kind, name)| File { folder: folder(kind).to_string(), name, text: String::new() }).collect()
}

pub fn plan(store: &dyn Store, name: &str, want: &Want) -> Result<Plan, String> {
    if !dry_core::ui::outline::is_name(name) {
        return Err(format!("{name}: a name is lower-case letters, digits and dashes"));
    }
    let known = kept(store, name);
    let files = match (want, &known) {
        (Want::Text { text, .. }, _) if !text.trim().is_empty() => {
            free(store, name, known.as_ref().map(|(_, is_as_written)| *is_as_written))?;
            written(name, text)?.into_iter().map(|(folder, name, text)| File { folder: folder.to_string(), name, text }).collect()
        }
        (_, None) => return Err(format!("{name}: there is no list by that name to take away")),
        _ => gone(name),
    };
    let (now, broken) = ui::with_files(store, &files)?;
    let before = state::ui(store, &mut Vec::new());
    let is_gone = files.iter().all(|file| file.text.is_empty());
    let step = |file: &File| {
        let (at, waits) = (state::ui_file(&file.folder, &file.name), state::pending_file(&file.folder, &file.name));
        [if is_gone { Step::Remove(at) } else { Step::Write(at, file.text.clone().into_bytes()) }, Step::Remove(waits)]
    };
    let shown: Vec<String> = files.iter().map(|file| format!("{}/{}.md", file.folder, file.name)).collect();
    let presses: Vec<Press> = if is_gone { Vec::new() } else { files.iter().flat_map(|file| ui::presses(&before, &now, &file.folder, &file.name)).collect() };
    let said = match (is_gone, &known) {
        (true, _) => format!("{name}: the list is taken away; what was in it is kept, and there again with a list by that name"),
        (_, Some(_)) => format!("{name}: changed"),
        _ => format!("added the list {name}. Its page, `{name}`, has a form that adds one and a card for each, to change and to remove it there. Each file can be changed by itself: {}", parts(name).map(|(kind, name)| format!("{kind}/{name}")).join(", ")),
    };
    Ok(Plan {
        // (From the object on, so that nothing is ever kept that shows what is not there; taken away, back again.)
        steps: if is_gone { files.iter().rev().flat_map(step).collect() } else { files.iter().flat_map(step).collect() },
        said,
        refused: (!broken.is_empty()).then(|| format!("{name}: not kept: it breaks\n{}", broken.join("\n"))),
        presses,
        files: shown,
        ..Plan::default()
    })
}

/// Whether the three names are free for this list, or are its own as the code wrote them; else what stands in the way.
fn free(store: &dyn Store, name: &str, is_as_written: Option<bool>) -> Result<(), String> {
    let there = |(kind, name): &(&'static str, String)| ui::read(store, kind, name).is_ok();
    let taken: Vec<String> = parts(name).iter().filter(|part| there(part)).map(|(kind, name)| format!("{kind}/{name}")).collect();
    match is_as_written {
        Some(true) => Ok(()),
        Some(false) => Err(format!("{name}: its card or its page was changed since the app wrote it, and would be lost. Change that one file: {}", taken.join(", "))),
        None if taken.is_empty() => Ok(()),
        None => Err(format!("{name}: there is {} already. Show that one with a page of its own, or give this list another name", taken.join(", "))),
    }
}
