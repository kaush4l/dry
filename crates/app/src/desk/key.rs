//! key.rs: the kind `key`, one binding at a time. The person's keys are one file, `keys.md`, kept
//! whole by `save_keys`; here one chord of it is read, put in or taken out, and the rest stays.
//!
//! ```text
//!   app.create(key, cmd-e, "- cmd-e: set-preferences …") ─► the person's file with that chord in it ─► save_keys
//! ```

use dry_core::Preferences;
use dry_core::ui::keys::{Chord, InForce, NOTHING};
use serde_json::{Value, json};

use crate::store::Store;
use crate::{fonts, keys, state};

/// Every chord that does something now, a line each, and whose it is.
pub fn list(store: &dyn Store) -> String {
    let line = |one: &InForce| format!("{}: {} ({})", one.chord.written(), keys::does(&one.does), one.from);
    in_force(store).iter().map(line).collect::<Vec<_>>().join("\n")
}

/// One chord's lines, as the file has them.
pub fn read(store: &dyn Store, chord: &str) -> Result<String, String> {
    let chord = Chord::read(chord.trim())?;
    let bound = in_force(store).into_iter().find(|one| one.chord == chord).ok_or_else(|| format!("{}: no key by that name does anything; app.list(key) gives those that do", chord.written()))?;
    let with: String = bound.does.with.iter().map(|(name, words)| format!("\n  - {name}: {words}")).collect();
    Ok(format!("- {}: {}{with}", chord.written(), bound.does.tool))
}

/// The person's file with this chord bound as `text` says.
pub fn bound(store: &dyn Store, chord: &str, text: &str) -> Result<(String, Value), String> {
    let chord = Chord::read(chord.trim())?.written();
    let mut lines = text.lines().map(|line| line.trim().trim_start_matches("- ").trim()).filter(|line| !line.is_empty() && !line.starts_with('#'));
    let first = lines.next().ok_or("write what the key does: - cmd-e: set-preferences, and under it what the tool is called with, - page: notes")?;
    // The chord is the name already, so a text of only the tool will do.
    let tool = first.strip_prefix(&chord).and_then(|rest| rest.trim_start().strip_prefix(':')).unwrap_or(first).trim();
    let with: String = lines.map(|line| format!("\n  - {line}")).collect();
    saved(store, &chord, Some(format!("- {chord}: {}{with}", tool.replace('_', "-"))))
}

/// The person's file without this chord; one that is not theirs is bound to nothing there.
pub fn unbound(store: &dyn Store, chord: &str) -> Result<(String, Value), String> {
    let chord = Chord::read(chord.trim())?;
    let theirs = in_force(store).iter().any(|one| one.chord == chord && one.from == keys::YOURS);
    let chord = chord.written();
    saved(store, &chord, (!theirs).then(|| format!("- {chord}: {NOTHING}")))
}

fn in_force(store: &dyn Store) -> Vec<InForce> {
    let preferences: Preferences = state::read_or_new(store, state::PREFERENCES);
    let (look, _) = state::read_themes(store).0.with_preferences(&preferences, &fonts::installed());
    // A file with a mistake is said among the app's notices.
    keys::in_force(store, &look.current().name, &mut Vec::new())
}

/// What `save_keys` is given: the file with this chord's lines in place of those it had.
fn saved(store: &dyn Store, chord: &str, lines: Option<String>) -> Result<(String, Value), String> {
    let kept = state::read_text(store, keys::FILE)?.unwrap_or_else(|| "Keys of your own.\n\n## keys\n".to_string());
    let (mut file, mut is_replaced) = (Vec::new(), false);
    for line in kept.lines() {
        if let Some((bound, _)) = line.strip_prefix("- ").and_then(|line| line.split_once(':')) {
            is_replaced = Chord::read(bound.trim()).is_ok_and(|bound| bound.written() == chord);
        }
        // (A line further in belongs to the chord above it.)
        if !is_replaced {
            file.push(line.to_string());
        }
    }
    file.extend(lines);
    let binds = file.iter().any(|line| line.starts_with("- "));
    let text = if binds { file.join("\n") + "\n" } else { String::new() };
    Ok(("save_keys".to_string(), json!({ "text": text })))
}
