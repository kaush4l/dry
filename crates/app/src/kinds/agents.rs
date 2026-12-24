//! agents.rs: the kinds an agent is made of: what the chat keeps, a record each (`chat::records`), and the
//! engine files of the instances. What one of them says gives rights, by itself or to whoever names it, so a
//! change is made on a trial first, and what everyone can do is compared before and after.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use chat::quest::{Needs, needs, shape};
use chat::records::{Table, table};
use chat::rights::Rights;
use dry_core::Preferences;
use dry_core::engine::phase::Phase;
use dry_core::ui::word;
use engine::store::{Values, Written};

use super::{Plan, Step, Thing, Want};
use crate::store::Store;
use crate::tools::trial::Trial;
use crate::{instances, state};

fn of(kind: &str) -> &'static Table {
    table(kind).expect("every kind of the chat's has a table")
}

fn words(problem: engine::Error) -> String {
    problem.to_string()
}

// ── What the chat keeps ──────────────────────────────────────────────────

pub fn ships(kind: &str) -> Vec<String> {
    of(kind).ships()
}

fn found(store: &dyn Store, kind: &str, name: &str) -> Result<Written, String> {
    let name = chat::checked(name).map_err(words)?;
    store.agents()?.record(of(kind).kind, name).map_err(words)?.ok_or_else(|| format!("{name}: there is no {kind} by that name"))
}

/// Each with what it says it is for.
pub fn list(store: &dyn Store, kind: &str) -> Result<Vec<(String, String)>, String> {
    let (agents, table) = (store.agents()?, of(kind));
    let one = |name: String| {
        let about = match agents.record(table.kind, &name) {
            Ok(written) => written.into_iter().flat_map(|written| written.values()).find(|(key, _)| key == "description").map_or(String::new(), |(_, about)| about),
            Err(problem) => format!("it cannot be read: {problem}"),
        };
        (name, about)
    };
    Ok(agents.names(table.kind).map_err(words)?.into_iter().map(one).collect())
}

pub fn theirs(store: &dyn Store, kind: &str) -> Vec<String> {
    let names = store.agents().and_then(|agents| agents.names(of(kind).kind).map_err(words)).unwrap_or_default();
    names.into_iter().filter(|name| !store.agents().is_ok_and(|agents| is_as_shipped(&agents, kind, name))).collect()
}

/// Whether the app ships one by this name, and the person changed nothing of it.
pub fn is_as_shipped(agents: &Arc<dyn engine::Store>, kind: &str, name: &str) -> bool {
    let kind = of(kind).kind;
    let sorted = |written: Option<Written>| written.map(|written| written.values().into_iter().collect::<BTreeMap<_, _>>());
    match (agents.shipped(kind, name), agents.record(kind, name)) {
        (Ok(shipped @ Some(_)), Ok(now)) => sorted(shipped) == sorted(now),
        _ => false,
    }
}

pub fn read(store: &dyn Store, kind: &str, name: &str) -> Result<Thing, String> {
    let values = found(store, kind, name)?.values();
    Ok(Thing { text: of(kind).text(&values), values: Some(values), ..Thing::default() })
}

pub fn plan(store: &dyn Store, kind: &str, name: &str, want: &Want) -> Result<Plan, String> {
    let (agents, table) = (store.agents()?, of(kind));
    // In other letters it can be the same folder on a disk, so it would pass for one that is not there.
    let names = agents.names(table.kind).map_err(words)?;
    if let Some(one) = names.iter().find(|one| one.eq_ignore_ascii_case(name)).filter(|_| !names.iter().any(|one| one == name)) {
        return Err(format!("{name}: there is one written {one}; use that name, or another"));
    }
    let is_there = found(store, kind, name).is_ok();
    let values: Values = match want {
        Want::Gone => return taken_away(store, kind, name),
        Want::Text { text, .. } => table.read(&agents, name, text).map_err(words)?,
        Want::Value { key, value } => {
            let kept = found(store, kind, name)?;
            if value.is_none() && !kept.keys.iter().any(|one| one.key == *key) {
                return Err(format!("{name}: it has no value `{key}` of its own"));
            }
            table.set(&agents, name, kept, key, value.as_deref().unwrap_or_default()).map_err(words)?
        }
    };
    let said = format!("{name}: {}", if is_there { "changed" } else { "made" });
    Ok(Plan { steps: vec![Step::Record(table.kind, name.to_string(), values)], said, ..Plan::default() })
}

/// The person's own over one that ships is taken away, and an agent keeps its chat and its memory. One that is
/// all theirs goes whole, and what is written down of the places it made with it.
fn taken_away(store: &dyn Store, kind: &str, name: &str) -> Result<Plan, String> {
    found(store, kind, name)?;
    let (agents, table) = (store.agents()?, of(kind));
    if is_as_shipped(&agents, kind, name) {
        return Err(format!("{name}: it is as the app ships it; it stays"));
    }
    let is_shipped = agents.shipped(table.kind, name).map_err(words)?.is_some();
    let gone = chat::records::gone(&agents, table, name).map_err(words)?;
    let said = match (is_shipped, kind, gone.len()) {
        (true, ..) => format!("{name}: as the app ships it again"),
        (_, "agent", 1) => format!("{name}: removed, with its chat and its memory"),
        (_, "agent", _) => format!("{name}: removed, with its chat and its memory, and those of its team: {}", gone[..gone.len() - 1].join(", ")),
        _ => format!("{name}: removed"),
    };
    let goes_too = (kind == "agent" && !is_shipped).then(|| match gone.len() {
        1 => (word::PARTS_GOES_TOO, String::new()),
        more => (word::PARTS_GOES_TOO_TEAM, gone[..more - 1].join(", ")),
    });
    let forget = (kind == "agent" && !is_shipped).then(|| Step::Forget(gone.clone()));
    let steps = gone.into_iter().map(|name| Step::RemoveRecord { kind: table.kind, name, all: !is_shipped }).chain(forget).collect();
    Ok(Plan { steps, said, goes_too, ..Plan::default() })
}

/// Who works now, where it is an agent, and the quests that are not finished and have work for it. A role of the person's over one that ships may be put
/// back meanwhile: there is one by that name still, as after a change.
pub fn used_by(store: &dyn Store, kind: &str, name: &str) -> Vec<String> {
    let Ok(agents) = store.agents() else { return Vec::new() };
    let is_agent = kind == "agent";
    if !is_agent && ships(kind).iter().any(|one| one == name) {
        return Vec::new();
    }
    let said = |needs: Needs| {
        let does = if needs.is_at_work { "is worked on by it now" } else { "has work for it" };
        let items = if needs.items.is_empty() { String::new() } else { format!(" (item {})", needs.items.join(", ")) };
        format!("{name}: the quest {} {does}{items}; remove it once that quest has ended", needs.quest)
    };
    let works = (is_agent && crate::agents::is_working(&agents, name)).then(|| format!("{name}: it works now, or for the one that does; it is not removed before that is over"));
    works.into_iter().chain(needs(&agents, name, is_agent).into_iter().map(said)).collect()
}

/// The quests that are not finished and go by this shape. Also one that ships is not put back under them: its numbers
/// are read anew at each turn, and what is at work would go on by others.
pub fn shape_used_by(store: &dyn Store, name: &str) -> Vec<String> {
    let needs = store.agents().map(|agents| shape::needs(&agents, name)).unwrap_or_default();
    needs.into_iter().map(|needs| format!("{name}: the quest {} goes by it (item {}); remove it once that quest has ended", needs.quest, needs.items.join(", "))).collect()
}

// ── The engine files of the instances ────────────────────────────────────

pub fn engines(store: &dyn Store) -> Vec<(String, String)> {
    let said = |about: Result<String, String>| about.unwrap_or_else(|problem| format!("it cannot be read: {}", problem.lines().next().unwrap_or_default()));
    instances::engines(Some(store)).into_iter().map(|(name, about)| (name, said(about))).collect()
}

fn engine_file(name: &str) -> Result<String, String> {
    if name.is_empty() || name != dry_core::plain(name) {
        return Err(format!("{name:?}: an engine's name is letters a-z, digits and dashes"));
    }
    Ok(format!("{}/{name}.md", instances::ENGINE_FILES))
}

pub fn engine(store: &dyn Store, name: &str) -> Result<Thing, String> {
    let text = match instances::shipped_text(name) {
        Some(text) => Some(text.to_string()),
        None => state::read_text(store, &engine_file(name)?)?,
    };
    Ok(Thing { text: text.ok_or_else(|| format!("{name}: there is no engine by that name"))?, ..Thing::default() })
}

pub fn engine_plan(store: &dyn Store, name: &str, want: &Want) -> Result<Plan, String> {
    let file = engine_file(name)?;
    if instances::shipped_text(name).is_some() {
        return Err(format!("{name}: it is an engine the app ships; it stays as it is. Make one like it under another name"));
    }
    let is_there = state::read_text(store, &file)?.is_some();
    let Want::Text { text, .. } = want else {
        if !is_there {
            return Err(format!("{name}: there is no engine by that name"));
        }
        return Ok(Plan { steps: vec![Step::Remove(file)], said: format!("{name}: removed"), ..Plan::default() });
    };
    dry_core::engine::Engine::read(name, text).map_err(|problems| problems.join("\n"))?;
    Ok(Plan { steps: vec![Step::Write(file, text.clone().into())], said: format!("{name}: {}", if is_there { "changed; an instance that runs keeps the one it began with" } else { "made" }), ..Plan::default() })
}

pub fn engine_used_by(store: &dyn Store, name: &str) -> Vec<String> {
    let picked = state::read_or_new::<Preferences>(store, state::PREFERENCES).view.engine;
    let of_home = picked.filter(|picked| picked == name).map(|_| format!("{name}: the home page starts it; pick another there first, then remove it"));
    let instances = instances::all(store, &mut Vec::new());
    of_home.into_iter().chain(instances.iter().filter(|one| one.instance.engine == name).map(|one| format!("{name}: the instance {} runs it; remove that first", one.instance.id))).collect()
}

// ── What a change gives, and what it breaks ──────────────────────────────

/// Everyone who works here, and what each can do; an engine's servers too, as they are started.
type Everyone = BTreeMap<String, (Result<Rights, String>, Vec<String>)>;

fn everyone(store: &dyn Store) -> Result<Everyone, String> {
    let of_the_chat = chat::rights::everyone(&store.agents()?).into_iter().map(|(who, rights)| (who, (rights, Vec::new())));
    let of_an_engine = |(name, _): (String, String)| {
        let read = instances::engine_named(store, &name);
        let servers = read.iter().flat_map(|engine| &engine.mcp).map(|server| format!("{server:?}")).collect();
        let rights = read.map(|engine| {
            let of_servers = engine.mcp.iter().flat_map(|server| server.tools.iter().map(move |tool| format!("{}.{tool}", server.name)));
            let of_phases = engine.phases.iter().flat_map(|phase| phase.tools.clone().unwrap_or_default());
            let calls: BTreeSet<String> = engine.tools.iter().cloned().chain(of_servers).chain(of_phases).collect();
            let of_a_phase = |phase: &Phase| (phase.name.clone(), calls.iter().filter(|call| phase.has(call)).cloned().collect());
            let in_phases = engine.phases.iter().map(of_a_phase).collect();
            Rights::of(calls, in_phases, engine.model)
        });
        (format!("the engine {name}"), (rights, servers))
    };
    Ok(of_the_chat.chain(engines(store).into_iter().map(of_an_engine)).collect())
}

/// Looks at what everyone could do with this change made, and says of it in the plan: what is gained, that it is
/// the person's where another model would be asked or another program started, and who would be without what
/// they name, or could work no more.
pub fn compared(store: &dyn Store, name: &str, plan: &mut Plan) -> Result<(), String> {
    let trial = Trial::over(store);
    plan.steps.iter().try_for_each(|step| step.done(&trial))?;
    let (before, after) = (everyone(store)?, everyone(&trial)?);
    let nobody = (Err(String::new()), Vec::new());
    let mut lost = Vec::new();
    for (who, (now, servers)) in &after {
        let (was, had) = before.get(who).unwrap_or(&nobody);
        let now = match (was, now) {
            (_, Ok(now)) => now,
            (Ok(_), Err(why)) => {
                lost.push(format!("{who}: {why}"));
                continue;
            }
            _ => continue,
        };
        let gone_before = was.as_ref().map(|was| was.gone.as_slice()).unwrap_or_default();
        lost.extend(now.gone.iter().filter(|gone| !gone.is_among(gone_before)).map(|gone| format!("{who}: {}", gone.why)));
        plan.gains.extend(now.gained(was.as_ref().ok()).into_iter().map(|gained| format!("{who} could {gained}")));
        if now.model != was.as_ref().ok().and_then(|was| was.model.clone()) {
            plan.is_the_persons = Some(format!("{who}: which model is asked is the person's to choose. Leave its model as it is: with no such line, it asks the one they picked."));
        }
        if servers != had {
            plan.is_the_persons = Some(format!("{who}: which programs are started for it (`## mcp`) is the person's to say. Leave that part as it is."));
        }
    }
    if !lost.is_empty() {
        plan.refused = Some(format!("{name}: not done: it is used, and these would be without it or could not work:\n{}", lost.join("\n")));
    }
    Ok(())
}

/// In a browser page, where the chat's own store is the one of the page, whatever store is given.
#[cfg(all(test, target_family = "wasm"))]
mod tests {
    use dry_core::engine::Heard;
    use engine::{Message, Role};
    use serde_json::json;

    use super::*;
    use crate::store::{Database, Saved};
    use crate::tools::{self, model};

    fn everything(agents: &std::sync::Arc<dyn engine::Store>) -> String {
        let of = |table: &Table| agents.names(table.kind).unwrap().into_iter().map(|name| format!("{:?}\n", agents.record(table.kind, &name).unwrap())).collect::<String>();
        chat::records::EVERY.iter().map(of).collect::<String>() + &format!("{:?}", agents.messages("chat").unwrap())
    }

    #[wasm_bindgen_test::wasm_bindgen_test]
    async fn what_is_refused_in_a_page_leaves_what_its_agents_are_as_it_was() {
        chat::prepare().await.unwrap();
        let store = Saved::new(Database::in_memory());
        let agents = store.agents().unwrap();
        agents.append("chat", &[Message::now(Role::Person, "hello")]).unwrap();
        tools::call(&store, "set", json!({ "address": "agent/chat#tools", "value": "theme, app" })).unwrap();
        for (tool, with) in [
            ("save", json!({ "kind": "skill", "name": "letters", "text": "---\ndescription: Letters.\n---\nWrite.\n" })),
            ("save", json!({ "kind": "agent", "name": "new", "text": "---\ntools: files\n---\nHi.\n" })),
            ("set", json!({ "address": "request#shorten-at", "value": "70" })),
            ("remove", json!({ "kind": "agent", "name": "chat" })),
        ] {
            let before = everything(&agents);
            let Heard::Asks(question) = model::called(&store, tool, with.clone(), None) else { panic!("{tool} {with}: not asked about") };
            assert!(question.with["changes"].as_array().is_some_and(|changes| !changes.is_empty()), "{question:?}");
            assert_eq!(everything(&agents), before, "{tool} {with}: written before the yes");
            assert!(matches!(model::called(&store, tool, with.clone(), Some(false)), Heard::CameBack { failed: true, .. }));
            assert_eq!(everything(&agents), before, "{tool} {with}: written after a no");
        }
        assert!(matches!(model::called(&store, "remove", json!({ "kind": "agent", "name": "chat" }), Some(true)), Heard::CameBack { failed: false, .. }));
        assert_eq!(agents.messages("chat").unwrap().len(), 1, "its chat stays");
        agents.clear("chat").unwrap();
    }
}
