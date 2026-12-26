//! key.rs: the kind `key`, one binding at a time. The person's keys are one file, `keys.md`; here one chord
//! of it is read, put in or taken out, and the rest stays. Without a chord, it is the whole file.

use dry_core::Preferences;
use dry_core::ui::keys::{Binding, Chord, InForce, NOTHING, as_called};
use dry_core::ui::outline;
use serde_json::json;

use super::{At, Plan, Press, Step, Thing, Want};
use crate::store::Store;
use crate::{fonts, keys, live, state};

pub fn ships() -> Vec<String> {
    dry_core::ui::shipped_keys().iter().map(|one| one.chord.written()).collect()
}

pub fn theirs(store: &dyn Store) -> Vec<String> {
    in_force(store).iter().filter(|one| one.from == keys::YOURS).map(|one| one.chord.written()).collect()
}

/// Every chord that does something now, and what.
pub fn list(store: &dyn Store) -> Vec<(String, String)> {
    in_force(store).iter().map(|one| (one.chord.written(), keys::does(&one.does))).collect()
}

/// One chord's lines, as the file has them.
pub fn read(store: &dyn Store, chord: &str) -> Result<Thing, String> {
    if chord.is_empty() {
        let text = state::read_text(store, keys::FILE)?.ok_or("no key of your own yet; list the keys for those the app has")?;
        return Ok(Thing { text, ..Thing::default() });
    }
    let chord = Chord::read(chord)?;
    let bound = in_force(store).into_iter().find(|one| one.chord == chord).ok_or_else(|| format!("{}: no key by that name does anything; app.list(key) gives those that do", chord.written()))?;
    let with: String = bound.does.with.iter().map(|(name, words)| format!("\n  - {name}: {words}")).collect();
    Ok(Thing { text: format!("- {}: {}{with}", chord.written(), bound.does.tool), ..Thing::default() })
}

pub fn plan(store: &dyn Store, chord: &str, want: &Want) -> Result<Plan, String> {
    let text = match (chord, want) {
        ("", Want::Text { text, .. }) => text.clone(),
        ("", _) => String::new(),
        (chord, Want::Text { text, .. }) => with(store, chord, Some(&bound(chord, text)?))?,
        // One that is not theirs is bound to nothing in their file.
        (chord, _) => {
            let written = Chord::read(chord)?;
            let one = in_force(store).into_iter().find(|one| one.chord == written).ok_or_else(|| format!("{}: no key by that name does anything; app.list(key) gives those that do", written.written()))?;
            let nothing = format!("- {}: {NOTHING}", written.written());
            with(store, chord, (one.from != keys::YOURS).then_some(nothing.as_str()))?
        }
    };
    let file = keys::FILE;
    if text.trim().is_empty() {
        return Ok(Plan { steps: vec![Step::Remove(file.to_string())], said: format!("{file}: taken away; the app's own keys are in force"), ..Plan::default() });
    }
    // Checked whole before anything is kept, as the app checks it when it reads it.
    let bindings = keys::read(file, &text).map_err(|problems| problems.join("\n"))?;
    let count = if bindings.len() == 1 { "1 chord".to_string() } else { format!("{} chords", bindings.len()) };
    Ok(Plan {
        said: format!("{file}: kept, {count} of your own; they are in force from the next refresh"),
        files: vec![file.to_string()],
        presses: bindings.iter().filter_map(press).collect(),
        steps: vec![Step::Write(file.to_string(), text.into_bytes())],
        ..Plan::default()
    })
}

/// What a chord calls: the tool behind the place, for one that saves there.
fn press(binding: &Binding) -> Option<Press> {
    let does = binding.does.as_ref()?;
    let tool = as_called(&does.tool);
    let place = does.with.iter().find(|(name, _)| &**name == "place").map(|(_, given)| given.as_str()).filter(|_| tool == "save_data");
    let given: serde_json::Map<String, serde_json::Value> = does.with.iter().map(|(name, words)| (name.clone(), json!(words))).collect();
    let at = At::Key(binding.number, binding.chord.written());
    let (tool, with) = place.and_then(live::tool_behind).map_or((tool, given.into()), |behind| (behind.to_string(), serde_json::Value::Null));
    Some(Press { file: keys::FILE.to_string(), at, tool, with })
}

/// The lines of this chord, bound as `text` says.
fn bound(chord: &str, text: &str) -> Result<String, String> {
    let chord = Chord::read(chord)?.written();
    let mut lines = text.lines().map(|line| line.trim().trim_start_matches("- ").trim()).filter(|line| !line.is_empty() && !line.starts_with('#'));
    let first = lines.next().ok_or("write what the key does: - cmd-e: set-preferences, and under it what the tool is called with, - page: notes")?;
    // The chord is the name already, so a text of only the tool will do.
    let tool = first.strip_prefix(&chord).and_then(|rest| rest.trim_start().strip_prefix(':')).unwrap_or(first).trim();
    let with: String = lines.map(|line| format!("\n  - {line}")).collect();
    Ok(format!("- {chord}: {}{with}", tool.replace('_', "-")))
}

/// The person's file with `lines` in place of those this chord had; nothing, when it then binds nothing.
fn with(store: &dyn Store, chord: &str, lines: Option<&str>) -> Result<String, String> {
    let chord = Chord::read(chord)?.written();
    let kept = state::read_text(store, keys::FILE)?.unwrap_or_else(|| "Keys of your own.\n\n## keys\n".to_string());
    let file = outline::set(&kept, "keys", |bound| Chord::read(bound).is_ok_and(|bound| bound.written() == chord), lines);
    Ok(if file.lines().any(|line| line.starts_with("- ")) { file } else { String::new() })
}

fn in_force(store: &dyn Store) -> Vec<InForce> {
    let preferences: Preferences = state::read_or_new(store, state::PREFERENCES);
    let (look, _) = state::read_themes(store).0.with_preferences(&preferences, &fonts::installed());
    // A file with a mistake is said among the app's notices.
    keys::in_force(store, &look.current().name, &mut Vec::new())
}
