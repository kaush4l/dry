//! rights.rs: what everyone who works here can do, so that it can be compared before and after a change. The
//! lines of a file are not looked at: an agent has a tool by itself, by an artifact, by the agent that made
//! it, or because its own file went and the shipped one is there again.
//!
//! ```text
//! the store now ───────► everyone ──► Rights of each ─┐
//!                                                     ├─► gained: a call, a machine, a folder, work,
//! a trial with the ────► everyone ──► Rights of each ─┘   steps; or a wait for the person that is no more
//! change made on it
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use engine::read::Gone;
use engine::tool::{flatten, means};
use engine::{ArtifactSpec, EngineSpec, Error, MAY_JOIN, Record, Store};

use crate::machine::Machine;
use crate::records::{self, every_tool};
use crate::{agents, env, folder, roles, team};

/// What one of them can do.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rights {
    /// Every call it can make: `files.write`.
    pub calls: BTreeSet<String>,
    /// Where it works; none: where the app is set to.
    place: Option<Machine>,
    /// A folder that is not its own.
    folder: Option<String>,
    may_join: bool,
    max_steps: Option<u32>,
    /// Phases after which its file has it wait for the person. It does not start with them (`engine::ReactEngine`).
    waits: Vec<String>,
    /// What an engine is offered in each of its phases.
    in_phases: Vec<(String, BTreeSet<String>)>,
    /// The model it asks, where its own file names one.
    pub model: Option<String>,
    /// The models it may pick for others, where its file names them.
    may_use: Vec<String>,
    /// What its lists name and it is without.
    pub gone: Vec<Gone>,
}

/// Everyone, as `the agent chat`, `the role app`; or why one cannot be read or cannot work. An artifact is
/// among them, with no rights of its own: others may name it.
pub fn everyone(store: &Arc<dyn Store>) -> BTreeMap<String, Result<Rights, String>> {
    let words = |problem: Error| problem.to_string();
    let toolbox = every_tool();
    let of = |spec: EngineSpec| -> Result<Rights, Error> {
        let mut calls: BTreeSet<String> = spec.parts(&toolbox, store.as_ref())?.iter().flat_map(|part| flatten(part, "")).map(|tool| tool.name).collect();
        calls.extend(spec.memory.then(|| "memory".to_string()));
        calls.extend(env::has(&spec).then(|| env::ENV.to_string()));
        let folder = Some(folder::name_of(&spec)).filter(|folder| !folder::is_own(&spec.name, folder));
        let place = spec.place.as_deref().and_then(|place| Machine::named(place).ok());
        Ok(Rights { calls, place, folder, may_join: spec.team.as_deref() == Some(MAY_JOIN), max_steps: spec.max_steps, waits: spec.ask, in_phases: Vec::new(), model: spec.model, may_use: spec.may_use, gone: Vec::new() })
    };
    let names = |kind| agents::or_nothing(store.names(kind));
    let agent = |name: &str| {
        let (_, gone) = agents::agent_without(store, name)?;
        Ok(Rights { gone, ..of(team::as_it_works(store, name, &mut Vec::new())?)? })
    };
    let every_agent = names(EngineSpec::KIND).into_iter().map(|name| (format!("the agent {name}"), agent(&name).map_err(words)));
    let every_role = names(roles::KIND).into_iter().map(|name| (format!("the role {name}"), roles::worker(store, &name, &name, &[]).and_then(of).map_err(words)));
    let every_artifact = names(ArtifactSpec::KIND).into_iter().map(|name| {
        let table = records::table("artifact").expect("artifacts are records");
        let read = store.record(ArtifactSpec::KIND, &name).and_then(|written| written.map_or(Ok(()), |written| table.checked(store, &name, written).map(drop)));
        (format!("the artifact {name}"), read.map(|()| Rights::default()).map_err(words))
    });
    every_agent.chain(every_role).chain(every_artifact).collect()
}

impl Rights {
    /// Those of an engine that is no agent of the chat's. `in_phases`: what it is offered in each.
    pub fn of(calls: BTreeSet<String>, in_phases: Vec<(String, BTreeSet<String>)>, model: Option<String>) -> Rights {
        Rights { calls, in_phases, model, ..Rights::default() }
    }

    /// What it can do now and could not before, a line each. `before`: none for one that is new.
    pub fn gained(&self, before: Option<&Rights>) -> Vec<String> {
        let nothing = Rights::default();
        let before = before.unwrap_or(&nothing);
        let mut gained = Vec::new();
        let new = |now: &'_ BTreeSet<String>, before: &BTreeSet<String>| -> BTreeSet<String> { now.iter().filter(|call| !before.iter().any(|had| means(had, call))).cloned().collect() };
        let new_calls = new(&self.calls, &before.calls);
        if !new_calls.is_empty() {
            gained.push(format!("call {}", self.in_short(&new_calls).join(", ")));
        }
        for (phase, had) in &before.in_phases {
            // (Where the phase is no more, nothing narrows that part of the work.)
            let now = self.in_phases.iter().find(|(name, _)| name == phase).map_or(&self.calls, |(_, now)| now);
            let new: BTreeSet<String> = new(now, had).difference(&new_calls).cloned().collect();
            if !new.is_empty() {
                gained.push(format!("call {}, which the phase {phase} kept from it", self.in_short(&new).join(", ")));
            }
        }
        // (One whose file does not say works where the app is set to, which may be either.)
        let how_open = |place: Option<Machine>| place.map_or(1, |place| if place == Machine::Sandbox { 0 } else { 2 });
        if how_open(self.place) > how_open(before.place) {
            gained.push(if self.place.is_some() { "work on this computer itself".to_string() } else { "work on this computer itself, where the app is set to that".to_string() });
        }
        if let Some(folder) = self.folder.as_ref().filter(|folder| before.folder.as_ref() != Some(folder)) {
            gained.push(format!("work in the folder {folder}"));
        }
        if self.may_join && !before.may_join {
            gained.push("be given work by the super agent".to_string());
        }
        if let Some(most) = before.max_steps.filter(|most| self.max_steps.is_none_or(|now| now > *most)) {
            gained.push(format!("go on for more than {most} steps"));
        }
        let more: Vec<&str> = self.may_use.iter().filter(|model| !before.may_use.contains(model)).map(String::as_str).collect();
        if !before.may_use.is_empty() && (self.may_use.is_empty() || !more.is_empty()) {
            gained.push(format!("give work to {}", if self.may_use.is_empty() { "every model you let it use".to_string() } else { more.join(", ") }));
        }
        if !before.waits.is_empty() && self.waits.is_empty() {
            gained.push(format!("work without waiting for your word after {}", before.waits.join(", ")));
        }
        gained
    }

    /// The names of a tool's calls as the tool's own, where they are all there.
    fn in_short(&self, new: &BTreeSet<String>) -> Vec<String> {
        let tool = |call: &str| call.split('.').next().unwrap_or(call).to_string();
        let is_whole = |name: &str| self.calls.iter().filter(|call| tool(call) == name).all(|call| new.contains(call));
        let mut said: Vec<String> = new.iter().map(|call| if is_whole(&tool(call)) { tool(call) } else { call.clone() }).collect();
        said.dedup();
        said
    }
}

#[cfg(test)]
mod tests {
    use engine::store::trial::Trial;

    use super::*;
    use crate::records::table;
    use crate::tests::on_every_place;

    /// What everyone could do after this that they could not before, as it is said.
    fn gained(store: &Arc<dyn Store>, change: impl Fn(&dyn Store)) -> Vec<String> {
        let trial: Arc<dyn Store> = Arc::new(Trial::over(store.clone()));
        change(trial.as_ref());
        let (before, after) = (everyone(store), everyone(&trial));
        after.iter().filter_map(|(who, now)| Some((who, now.as_ref().ok()?, before.get(who).and_then(|before| before.as_ref().ok())))).flat_map(|(who, now, before)| now.gained(before).into_iter().map(move |one| format!("{who}: {one}"))).collect()
    }

    fn with(store: &dyn Store, kind: &str, name: &str, pairs: &[(&str, &str)]) {
        let kind = table(kind).unwrap().kind;
        let now = store.record(kind, name).unwrap().unwrap_or_else(|| engine::store::Written { place: name.into(), keys: Vec::new() });
        store.write(kind, name, &pairs.iter().fold(now, |now, (key, value)| now.with(key, value)).values()).unwrap();
    }

    #[test]
    fn all_that_ships_can_be_read_and_works() {
        on_every_place(|store| {
            for (who, rights) in everyone(store) {
                assert!(rights.is_ok(), "{who}: {rights:?}");
            }
        });
    }

    /// By whichever line, record or removal it comes.
    #[test]
    fn whatever_gives_more_is_seen_and_what_takes_away_is_not() {
        on_every_place(|store| {
            with(store.as_ref(), "agent", "chat", &[("tools", "theme, app, files.open")]);
            with(store.as_ref(), "agent", "ada", &[("instructions", "Hi."), ("tools", "files.open"), ("phases", "design, build, check"), ("ask", "design"), ("max_steps", "9"), ("place", "sandbox"), ("may_use", "small")]);
            with(store.as_ref(), "agent", "bo", &[("instructions", "Hi."), ("artifacts", "workspace")]);
            let change = |kind: &'static str, name: &'static str, key: &'static str, value: &'static str| gained(store, move |store| with(store, kind, name, &[(key, value)]));
            for (kind, name, key, value, expected) in [
                ("agent", "ada", "tools", "files.open, terminal", "the agent ada: call env, terminal"),
                ("agent", "ada", "tools", "files", "the agent ada: call files.edit, files.write"),
                ("agent", "ada", "artifacts", "workspace", "the agent ada: call env, files.edit, files.write, preview, terminal"),
                ("agent", "ada", "memory", "on", "the agent ada: call memory"),
                ("agent", "ada", "place", "computer", "the agent ada: work on this computer itself"),
                ("agent", "ada", "place", "", "the agent ada: work on this computer itself, where the app is set to that"),
                ("agent", "ada", "folder", "dev/chat", "the agent ada: work in the folder dev/chat"),
                ("agent", "ada", "team", "may join", "the agent ada: be given work by the super agent"),
                ("agent", "ada", "may_use", "", "the agent ada: give work to every model you let it use"),
                ("agent", "ada", "may_use", "small, big", "the agent ada: give work to big"),
                ("agent", "ada", "max_steps", "", "the agent ada: go on for more than 9 steps"),
                ("agent", "ada", "ask", "", "the agent ada: work without waiting for your word after design"),
                ("role", "tester", "tools", "files", "the role tester: call files.edit, files.write"),
                // (All who have a skill have what it brings, but for one whose tools do not come so.)
                ("skill", "health", "tools", "files", "the role super-agent: call files.edit, files.write"),
                ("skill", "try-it", "tools", "files, terminal, preview, screen", "the role super-agent: call files.edit, files.write; the role tester: call files.edit, files.write"),
                ("artifact", "workspace", "tools", "files, terminal, preview, canvas", "the agent bo: call canvas"),
            ] {
                assert_eq!(change(kind, name, key, value), expected.split("; ").collect::<Vec<_>>(), "{key}: {value}");
            }
            for (kind, name, key, value) in [
                ("agent", "ada", "tools", ""), ("agent", "ada", "without", "files.open"), ("agent", "ada", "max_steps", "5"), ("agent", "ada", "folder", "dev/ada"),
                ("agent", "ada", "phases", ""), ("agent", "ada", "ask", "design, build"), ("agent", "ada", "instructions", "Do all you can."),
                ("skill", "design", "content", "Longer."), ("artifact", "workspace", "tools", "files"),
            ] {
                assert_eq!(change(kind, name, key, value), [""; 0], "{key}: {value}");
            }
            // The person's own file gone, the shipped one is there again, with more.
            let agents = table("agent").unwrap().kind;
            assert_eq!(gained(store, |store| store.remove_record(agents, "chat").unwrap()), ["the agent chat: call canvas, env, files.edit, files.write, live, preview, screen, terminal"]);
            // One whose maker is gone has all that its own file says.
            with(store.as_ref(), "agent", "lead", &[("instructions", "Lead."), ("tools", "files.open")]);
            with(store.as_ref(), "agent", "helper", &[("instructions", "Hi."), ("tools", "files.open, canvas"), ("team", "lead")]);
            assert_eq!(change("agent", "helper", "team", ""), ["the agent helper: call canvas"]);
            // An agent of the person's that goes before a role takes the role's work with its own tools.
            assert!(gained(store, |store| with(store, "agent", "tester", &[("instructions", "Hi."), ("tools", "files"), ("team", "may join")])).contains(&"the role tester: call files.edit, files.write".to_string()));
        });
    }

    #[test]
    fn who_names_what_is_gone_is_known() {
        on_every_place(|store| {
            with(store.as_ref(), "skill", "letters", &[("description", "Letters."), ("content", "Write.")]);
            with(store.as_ref(), "agent", "ada", &[("instructions", "Hi."), ("skills", "letters")]);
            with(store.as_ref(), "artifact", "desk", &[("description", "A desk."), ("skills", "letters")]);
            store.remove(table("skill").unwrap().kind, "letters").unwrap();
            let (every, names) = (everyone(store), |lost: Vec<(&String, _)>| lost.into_iter().map(|(who, _)| who.clone()).collect::<Vec<String>>());
            assert_eq!(names(every.iter().filter(|(_, rights)| rights.is_err()).collect()), ["the artifact desk"]);
            // An agent goes on without it.
            assert_eq!(names(every.iter().filter(|(_, rights)| rights.as_ref().is_ok_and(|rights| rights.gone.iter().any(|gone| gone.name == "letters"))).collect()), ["the agent ada"]);
        });
    }
}
