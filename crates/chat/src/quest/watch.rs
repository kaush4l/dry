//! watch.rs: what is read of the calls that somebody made: the calls among the messages of a chat, what each
//! changes, and a line of any of them. And the signs that a quest of before was watched by: its record names them.

use engine::format::block;
use engine::react::untold;
use engine::{Called, Message, Role};
use serde::{Deserialize, Serialize};

/// What was seen to be off in the work on an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sign {
    SameResult,
    SameError,
    MoreThanOne,
    NothingMoves,
    Outside,
    OnlySaid,
    Full,
    NoAnswer,
}

/// The calls among these messages, oldest first, without what the engine told the model about them.
pub fn calls(messages: &[Message]) -> Vec<Called> {
    let read = |message: &Message| (message.role == Role::Tool).then(|| Called::read(&message.words)).flatten();
    messages.iter().filter_map(read).map(|called| Called { result: untold(&called.result).to_string(), ..called }).collect()
}

/// The file a call changes, or what of the app: `page/notes`. None for one that does not say.
pub fn what_it_changes(called: &Called) -> Option<String> {
    let of = |most: usize| block::parts(&called.input, most).unwrap_or_default().into_iter().map(|part| part.text).collect::<Vec<_>>();
    match called.name.as_str() {
        "files.write" => of(2).into_iter().next(),
        // (All three, or two blocks are read as one that does not end, and no file is known.)
        "files.edit" => of(3).into_iter().next(),
        "app.create" | "app.update" | "app.delete" => of(3).get(..2).map(|kind_and_name| kind_and_name.join("/")),
        // (The thing alone: another value of it is the same thing changed.)
        "app.set" => of(2).into_iter().next().map(|address| address.rsplit_once('#').map_or(address.clone(), |(thing, _)| thing.to_string())),
        _ => None,
    }
}

/// Its beginning, on one line: this many letters at the most.
pub fn short(text: &str, most: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = line.chars().take(most).collect();
    if cut.len() < line.len() { format!("{cut}…") } else { cut }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edit_whose_texts_are_blocks_names_its_file() {
        let edit = Called { name: "files.edit".into(), input: "b.py, <<<\none, two\n>>>, <<<\nthree\n>>>".into(), result: "instance 1: changed b.py".into() };
        assert_eq!(what_it_changes(&edit).as_deref(), Some("b.py"));
    }
}
