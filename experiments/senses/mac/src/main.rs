//! senses: the channels of this Mac as a window: a row each, its state now, a Try, and what came.
//!
//! ```text
//! senses                  the window
//! senses --silent-check   for a test: writes the table and what the quiet channels give into the
//!                         folder named next, then ends. It uses only channels that are ready, so it
//!                         can make no question appear; a clipboard of its own; and no sound aloud.
//! ```

mod panel;

use std::path::Path;

use channels::{Ask, Host, State, TABLE, state_without};
use senses_mac::given::Board;
use senses_mac::{senses, wait};
use serde_json::json;

/// What the check may run: no device, no person, nothing of the person's.
const QUIET: [&str; 4] = ["own window", "copy", "paste", "speech"];

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => panel::open(None),
        ["--silent-check", folder] => panel::open(Some(folder.to_string())),
        _ => eprintln!("senses, or senses --silent-check <folder>"),
    }
}

/// Runs beside the open window, as `own window` needs one.
fn silent_check(folder: &Path) -> Result<(), String> {
    let board = Board::Private("dry-senses-check");
    let mut lines = Vec::new();
    let senses = senses(false, board);
    for row in TABLE {
        let sense = senses.iter().find(|sense| sense.name() == row.name);
        let state = sense.map_or_else(|| state_without(row, Host::Mac), |sense| wait(sense.state()));
        let mut line = json!({"channel": row.name, "now": state});
        // Reading a clipboard of its own needs nobody's yes, whatever the state says of the person's.
        let is_quiet = QUIET.contains(&row.name) && (state == State::Ready || row.name == "paste");
        if let Some(sense) = sense.filter(|_| is_quiet && row.name != "paste") {
            line["came"] = came(folder, row.name, wait(sense.run(&Ask::default())))?;
        }
        lines.push(line);
    }
    // After `copy`: it reads back what that put there.
    let paste = senses.iter().find(|sense| sense.name() == "paste").ok_or("the table has no paste")?;
    lines.push(json!({"channel": "paste, after copy", "came": came(folder, "paste", wait(paste.run(&Ask::default())))?}));
    let words = lines.iter().map(|line| format!("{line}\n")).collect::<String>();
    std::fs::write(folder.join("check.jsonl"), words).map_err(|problem| problem.to_string())
}

fn came(folder: &Path, name: &str, came: Result<channels::Got, String>) -> Result<serde_json::Value, String> {
    let got = match came {
        Ok(got) => got,
        Err(why) => return Ok(json!({"wrong": why})),
    };
    if !got.bytes.is_empty() {
        let file = format!("{name}.{}", got.mime.rsplit('/').next().unwrap_or("bin"));
        std::fs::write(folder.join(file), &got.bytes).map_err(|problem| problem.to_string())?;
    }
    Ok(json!({"words": got.words, "facts": got.facts}))
}
