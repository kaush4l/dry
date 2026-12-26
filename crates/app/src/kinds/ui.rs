//! ui.rs: the kinds the pages are made of, as `ui/` has them: page, component, object and pet, each one
//! Markdown file, and element, which the app's code draws. A change to one that is there waits until the
//! person confirms it, and one that would break another is not kept.

use dry_core::pet::{self, Pet};
use dry_core::ui::{Call, File, Given, Route, Ui, Words, shipped_text};
use serde_json::Value;

use super::{At, Plan, Press, Step, Thing, Want};
use crate::store::Store;
use crate::{pages, state, tools};

/// The folder `kind` is saved in: a page's, a component's, an object's or a pet's.
pub fn folder_of(kind: &str) -> Result<&'static str, String> {
    let kinds = state::SAVED.iter().find(|(_, one)| *one == kind).map(|(folder, _)| *folder);
    kinds.ok_or_else(|| format!("{kind}: not a kind of the UI (object, component, page, pet)"))
}

/// What the app ships of `kind` under this name.
fn shipped(kind: &str, name: &str) -> Option<&'static str> {
    match folder_of(kind) {
        Ok(state::PETS) => pet::shipped(name),
        Ok(folder) => shipped_text(folder, name),
        Err(_) => shipped_text("elements", name),
    }
}

pub fn ships(kind: &str) -> Vec<String> {
    let names = named(Ui::shipped(), kind);
    if kind == "pet" { pet::SHIPPED_PETS.iter().map(|(name, _)| name.to_string()).collect() } else { names }
}

/// The names of a kind in `ui`.
fn named(ui: &Ui, kind: &str) -> Vec<String> {
    match kind {
        "page" => ui.pages().iter().map(|page| page.name.to_string()).collect(),
        kind => ui.describe()[format!("{kind}s")].as_object().map(|named| named.keys().cloned().collect()).unwrap_or_default(),
    }
}

pub fn theirs(store: &dyn Store, kind: &str) -> Vec<String> {
    let folder = folder_of(kind).expect("a kind of the UI's own");
    // (One taken away leaves its folder.)
    store.names(folder).into_iter().filter(|name| matches!(state::read_text(store, &state::ui_file(folder, name)), Ok(Some(_)))).collect()
}

pub fn list(store: &dyn Store, kind: &str) -> Result<Vec<(String, String)>, String> {
    let names = match kind {
        "pet" => state::pet_names(store).into_iter().filter(|name| name != pet::NO_PET).collect(),
        kind => named(&state::ui(store, &mut Vec::new()), kind),
    };
    Ok(names.into_iter().map(|name| (name, String::new())).collect())
}

pub fn read(store: &dyn Store, kind: &str, name: &str) -> Result<Thing, String> {
    let ships = shipped(kind, name).map(str::to_string);
    let kept = |folder| state::read_text(store, &state::ui_file(folder, name));
    let text = match folder_of(kind) {
        // A pinned page as it is shown: the person's own, when they keep one.
        Ok(folder) if ships.is_none() || (folder == "pages" && pages::shipped(name).is_some()) => kept(folder)?.or(ships),
        _ => ships,
    };
    Ok(Thing { text: text.ok_or_else(|| format!("{name}: there is no {kind} by that name"))?, ..Thing::default() })
}

/// The change to this one that waits.
pub fn waiting(store: &dyn Store, kind: &str, name: &str) -> Result<String, String> {
    state::read_text(store, &state::pending_file(folder_of(kind)?, name))?.ok_or_else(|| format!("{name}: no change waits"))
}

pub fn used_by(store: &dyn Store, kind: &str, name: &str) -> Vec<String> {
    let broken = folder_of(kind).and_then(|folder| with_file(store, folder, name, "")).map(|(_, broken)| broken).unwrap_or_default();
    if broken.is_empty() { broken } else { [vec![format!("{name}: not kept: it breaks")], broken].concat() }
}

pub fn plan(store: &dyn Store, kind: &str, name: &str, want: &Want) -> Result<Plan, String> {
    let folder = folder_of(kind)?;
    // Another writing of a name can be the same file on a disk: `home/`, or `Home`.
    if !name.split('/').all(dry_core::ui::outline::is_name) {
        return Err(format!("{name}: a name is lower-case letters, digits and dashes"));
    }
    // (A text of nothing asks for the same as `Gone`, but for a page the app ships.)
    let text = if let Want::Text { text, .. } = want { text.as_str() } else { "" };
    let is_taken_away = text.trim().is_empty();
    let (file, pending) = (state::ui_file(folder, name), state::pending_file(folder, name));
    // A page the app ships always exists: its content changes, or goes back to what ships.
    let is_shipped = folder == "pages" && pages::shipped(name).is_some();
    if is_shipped && is_taken_away {
        if *want != Want::Gone {
            return Err(pages::stays(name));
        }
        let had = state::read_text(store, &file)?.is_some() || state::read_text(store, &pending)?.is_some();
        let said = if had { format!("{name}: as shipped again") } else { format!("{name}: already as shipped") };
        return Ok(Plan { steps: vec![Step::Remove(file), Step::Remove(pending)], said, ..Plan::default() });
    }
    // What such a page shows until the person's own is kept is the
    // shipped one, so their first change waits as any change does.
    let kept = match state::read_text(store, &file)? {
        None if is_shipped => pages::shipped(name).map(str::to_string),
        kept => kept,
    };
    if is_taken_away && kept.is_none() {
        let ships = shipped(kind, name).is_some();
        return Err(if ships { format!("{name}: a {kind} the app ships; it stays") } else { format!("{name}: there is no {kind} by that name to take away") });
    }
    // A file with a mistake is refused here, before anything is kept.
    let (now, broken) = with_file(store, folder, name, text)?;
    let before = state::ui(store, &mut Vec::new());
    let presses = if folder == state::PETS || is_taken_away { Vec::new() } else { presses(&before, &now, folder, name) };
    let shown = format!("{folder}/{name}.md");
    let breaks = |head: &str| (!broken.is_empty()).then(|| format!("{name}: {head}: it breaks\n{}", broken.join("\n")));
    let Some(kept) = kept else {
        let shows = match folder {
            "pages" => ": it shows in the page list",
            state::PETS => ": set_preferences picks it",
            _ => "",
        };
        return Ok(Plan { steps: vec![Step::Write(file, text.into())], said: format!("added {kind} {name}{shows}"), refused: breaks("not added"), presses, files: vec![shown], ..Plan::default() });
    };
    if kept == text {
        return Ok(Plan { steps: vec![Step::Remove(pending)], said: format!("{name}: no change"), presses, files: vec![shown], ..Plan::default() });
    }
    let changes = if folder == state::PETS { line_changes(&kept, text) } else { before.changes(&now, folder, name) };
    let changes = if changes.is_empty() { "only its words are written another way".to_string() } else { changes.join("\n") };
    let waits = match broken.is_empty() {
        true => format!("{name}: this change waits; confirm_ui keeps it, discard_ui drops it\n{changes}"),
        false => format!("{name}: this change waits, and cannot be kept: it breaks others; discard_ui drops it\n{changes}\nit breaks:\n{}", broken.join("\n")),
    };
    let (kept, said) = match is_taken_away {
        true => (Step::Remove(file), format!("{name}: taken away")),
        false => (Step::Write(file, text.into()), format!("{name}: changed")),
    };
    Ok(Plan {
        waits: Some((Step::Write(pending.clone(), text.into()), waits)),
        steps: vec![kept, Step::Remove(pending)],
        said,
        refused: breaks("not kept"),
        presses,
        files: vec![shown],
        ..Plan::default()
    })
}

/// What the app shows with `text` as the file `folder`/`name`, beside the
/// rest of what is saved, and what it breaks elsewhere; refused when the
/// file itself has a mistake. With no text, without that file.
fn with_file(store: &dyn Store, folder: &str, name: &str, text: &str) -> Result<(Ui, Vec<String>), String> {
    // A pet is no part of a page: only its own file can be wrong.
    if folder == state::PETS {
        pet::check_name(name)?;
        if !text.trim().is_empty() {
            Pet::read(&format!("{folder}/{name}.md"), text).map_err(|problems| problems.join("\n"))?;
        }
        return Ok((state::ui(store, &mut Vec::new()), Vec::new()));
    }
    with_files(store, &[File { folder: folder.to_string(), name: name.to_string(), text: text.to_string() }])
}

/// The same with several files at once, each of which may need the others.
pub fn with_files(store: &dyn Store, changed: &[File]) -> Result<(Ui, Vec<String>), String> {
    let mut files = state::saved_files(store, &mut Vec::new());
    let problems = |files: &[File]| {
        let (ui, mut problems) = Ui::with(files, crate::words::spoken(store));
        problems.extend(call_problems(&ui));
        (ui, problems)
    };
    let (_, before) = problems(&files);
    files.retain(|file| !changed.iter().any(|one| (&one.folder, &one.name) == (&file.folder, &file.name)));
    files.extend(changed.iter().filter(|one| !one.text.trim().is_empty()).cloned());
    let (ui, after) = problems(&files);
    let is_own = |problem: &String| changed.iter().any(|one| problem.starts_with(&format!("{}/{}.md", one.folder, one.name)));
    let (own, others): (Vec<String>, Vec<String>) = after.into_iter().partition(is_own);
    match own.is_empty() {
        true => Ok((ui, others.into_iter().filter(|problem| !before.contains(problem)).collect())),
        false => Err(own.join("\n")),
    }
}

/// What is wrong with the calls in `ui` as the app runs them: each route
/// names a tool and fixes only what it takes, and each call reaches a tool
/// or a route there is, giving nothing a route fixes. One line each, the
/// file first.
fn call_problems(ui: &Ui) -> Vec<String> {
    let mut problems = Vec::new();
    for page in ui.pages() {
        for route in page.routes() {
            let at = format!("pages/{}.md: api {}", page.name, route.name);
            let Some(entry) = tools::entry(&route.call.tool) else {
                problems.push(format!("{at}: {}: no tool by that name", route.call.tool));
                continue;
            };
            let takes = tools::takes(entry);
            for (name, _) in route.call.with.iter().filter(|(name, _)| !takes.contains(&name.to_string())) {
                problems.push(format!("{at}: {} takes no `{name}` ({})", entry.name, takes.join(", ")));
            }
        }
    }
    for (file, call) in ui.calls() {
        match call.tool.rsplit_once('/') {
            None if tools::entry(&call.tool).is_none() => problems.push(format!("{file}: a call to {}: no tool by that name", call.tool)),
            None => {}
            Some((page, name)) => match tools::routed(ui, page, name) {
                Err(problem) => problems.push(format!("{file}: a call to {problem}")),
                Ok(route) => {
                    for (given, _) in call.with.iter().filter(|(given, _)| route.call.with.iter().any(|(fixed, _)| fixed == given)) {
                        problems.push(format!("{file}: a call to {}: `{given}` is fixed by the route", call.tool));
                    }
                }
            },
        }
    }
    problems
}

/// What a change to a pet's file does, line by line: the first few that
/// come or go. (A page's says it in the page's own terms.)
fn line_changes(old: &str, new: &str) -> Vec<String> {
    const SHOWN: usize = 12;
    let only_in = |one: &str, other: &str, sign: &str| {
        let others: Vec<&str> = other.lines().collect();
        one.lines().filter(|line| !line.trim().is_empty() && !others.contains(line)).map(|line| format!("{sign} {}", line.trim())).collect::<Vec<_>>()
    };
    let mut changes = [only_in(old, new, "no longer:"), only_in(new, old, "now:")].concat();
    if changes.len() > SHOWN {
        let more = changes.split_off(SHOWN).len();
        changes.push(format!("and {more} more lines"));
    }
    changes
}

// ── What a press on it would call ────────────────────────────────────────

/// Everything that can be pressed in the file `folder`/`name` of `now`; and every form that this change
/// brings to an object, wherever it stands: in the file itself, or in another that shows the component
/// changed or calls the route.
pub fn presses(before: &Ui, now: &Ui, folder: &str, name: &str) -> Vec<Press> {
    let file = format!("{folder}/{name}.md");
    let press = |file: &str, at: At, tool: String, with: Value| Press { file: file.to_string(), at, tool, with };
    // A call of another page's route is a call of the tool the route names, with what the route fixes.
    let made = |call: &Call| match call.tool.rsplit_once('/') {
        Some((page, route)) => tools::routed(now, page, route).map(|route| (route.call.tool.to_string(), values(&[&route.call.with[..], &call.with[..]].concat()))).unwrap_or_default(),
        None => (call.tool.to_string(), values(&call.with)),
    };
    let own = now.calls().into_iter().filter(|(in_file, _)| *in_file == file);
    let mut presses: Vec<Press> = own.map(|(_, call)| made(&call)).map(|(tool, with)| press(&file, At::Button, tool, with)).collect();
    if folder == "pages" {
        let routes = now.page(name).map(|page| page.routes().to_vec()).unwrap_or_default();
        presses.extend(routes.iter().map(|route: &Route| press(&file, At::Route(route.name.to_string()), route.call.tool.to_string(), values(&route.call.with))));
    }
    // One of the app's own places stands for a tool, so a form is a call of it too. (What it would be given is not known.)
    let known = before.saves();
    for save in now.saves() {
        let is_new = !known.contains(&save);
        if is_new || save.file == file {
            let tool = save.object.as_deref().and_then(crate::live::tool_behind).unwrap_or("save_data");
            presses.push(press(&save.file, At::Place { object: save.object.clone(), is_new }, tool.to_string(), Value::Null));
        }
    }
    if folder == "pages" {
        presses.extend(now.calls_shown_on(name).iter().map(|call| press(&file, At::Shown, call.tool.to_string(), values(&call.with))));
    }
    presses
}

/// What a call written in a file gives its tool. What is typed into an input is a hole, as what a record
/// fills in is: `{its id}`.
pub fn values(with: &[(Words, Given)]) -> Value {
    let value = |given: &Given| match given {
        Given::Words(words) => Value::from(&**words),
        Given::Typed(id) => Value::from(format!("{{{id}}}")),
        Given::Lines(lines) => values(lines),
    };
    with.iter().map(|(name, given)| (name.to_string(), value(given))).collect::<serde_json::Map<String, Value>>().into()
}
