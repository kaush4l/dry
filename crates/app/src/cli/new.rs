//! `dry new`: start a session of a kind, or an instance of an engine, and
//! print its id.
//!
//! ```text
//!   dry new shell [--folder ~/notes]   ──► tool start_session  ──► "shell-1: its terminal opens …" ──► shell-1
//!   dry new --engine helper            ──► tool start_instance ──► "helper-1: started"             ──► helper-1
//!                    └─ --say "…"      ──► then tool say_to_instance: its first words
//! ```
//!
//! The tools are the app's own, the ones its pages' buttons call, so a
//! session made here is the one the app's window shows next. The host
//! looks before it answers: the session's program runs by the time the id
//! is printed.
//!
//! What is printed is the id alone, on a line, for a script to keep
//! (`id=$(dry new shell)`). With `--json` it is what the host's server
//! answers an opening with (`Opened`): `{"done":"…","id":"shell-1"}`.
//!
//! The id is read from the tool's own words, which start with it
//! (`shell-1: …`); words that start with no id are said as they are, and
//! the command fails rather than guess.

use std::path::Path;

use dry_client::LocalHost;
use dry_core::remote::{Opened, session_id};
use serde_json::json;

use super::parse::What;
use super::{Failed, Says, reach};

/// Make what was asked for, and say its id.
pub fn new(host: &LocalHost, folder: &Path, what: &What, as_json: bool, says: &mut Says) -> Result<(), Failed> {
    let (tool, mut arguments, given_folder, say) = match what {
        What::Session { kind, folder } => ("start_session", json!({ "kind": kind }), folder, &None),
        What::Instance { engine, say, folder, mode } => ("start_instance", json!({ "engine": engine, "mode": mode }), folder, say),
    };
    if let Some(given) = given_folder {
        arguments["folder"] = json!(given);
    }
    let opened = opened(&reach::said(host, folder, tool, arguments)?)?;
    if as_json {
        says.json(&opened)?;
    } else {
        says.line(&opened.id)?;
        // An instance that was kept but cannot start says why: the person
        // reads it now, not when its first words go unanswered. (With
        // first words to say, their refusal says it, below.)
        if let (Some(more), None) = (more_than_started(&opened), say) {
            says.note(&more);
        }
    }
    if let Some(words) = say {
        let id = &opened.id;
        let said = reach::said(host, folder, "say_to_instance", json!({ "id": id, "words": words }));
        said.map_err(|failed| Failed::refused(format!("{id} was made, but its first words were not said to it: {}", failed.sentence)))?;
    }
    Ok(())
}

/// A tool's words as an opening: the id they start with, and the words.
fn opened(done: &str) -> Result<Opened, Failed> {
    let id = done.split_once(": ").map(|(id, _)| id).filter(|id| session_id(id).is_ok());
    match id {
        Some(id) => Ok(Opened { done: done.to_string(), id: id.to_string() }),
        None => Err(Failed::refused(format!("The host made it, but its answer names no id: {done}"))),
    }
}

/// What a tool said beyond "it is started", when it said more: a line for
/// the person. A session's words say where its terminal shows in the
/// app's window, which is of no use in a terminal: they are not repeated.
fn more_than_started(opened: &Opened) -> Option<String> {
    let after = opened.done.strip_prefix(&format!("{}: ", opened.id))?;
    let as_expected = after == "started" || after.starts_with("its terminal opens");
    (!as_expected).then(|| opened.done.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_id_is_what_the_tools_words_start_with() {
        let session = opened("shell-3: its terminal opens in the app's window, on the server page").unwrap();
        assert_eq!(session.id, "shell-3");
        assert_eq!(serde_json::to_string(&session).unwrap(), r#"{"done":"shell-3: its terminal opens in the app's window, on the server page","id":"shell-3"}"#);
        assert_eq!(opened("helper-1: started").unwrap().id, "helper-1");
        // Words that start with no id are said, never guessed from.
        for odd in ["started", "It is started: ask again", ": started"] {
            assert_eq!(opened(odd).unwrap_err().sentence, format!("The host made it, but its answer names no id: {odd}"));
        }
    }

    #[test]
    fn what_a_tool_said_beyond_started_is_a_note_for_the_person() {
        assert_eq!(more_than_started(&opened("helper-1: started").unwrap()), None);
        assert_eq!(more_than_started(&opened("shell-1: its terminal opens in the app's window, on the server page").unwrap()), None);
        let kept = "helper-1: kept, but it cannot start: models/local.md is not there";
        assert_eq!(more_than_started(&opened(kept).unwrap()), Some(kept.to_string()));
    }
}
