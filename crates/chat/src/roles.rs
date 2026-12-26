//! roles.rs: who can do an item of a job, and with what. A role is a file, `roles/{name}.md`, with the
//! lines of an agent's; or an agent of the person's own whose file says `team: may join`.
//!
//! ```text
//! roles/builder.md      tools, artifacts, skills, model              the person's
//!        │              then away with what the item says            without: terminal
//!        ▼
//! worker(…)             the engine of who does it: it has these calls, and no others
//! ```
//!
//! A model picks a role and may take from it. What it writes is a name and names of calls that go, so
//! there is nothing it could write that gives more. The file is read anew for each item: what the person
//! changes in it holds from the next one on. The Chat page lists agents, and these are not among them.

use std::collections::BTreeSet;
use std::sync::Arc;

use engine::read::typed;
use engine::store::Written;
use engine::tool::{artifacts, flatten, means};
use engine::{EngineSpec, Error, Kind, MAY_JOIN, Record, Store, Toolbox};
use serde::{Deserialize, Serialize};

use crate::machine::Machine;
use crate::{agents, checked};

/// A role as whoever gives out work sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Role {
    pub name: String,
    pub description: String,
    /// All it can call, `files.open`, but for what every engine has: reply, its skills and its plan.
    pub calls: Vec<String>,
    /// The skills it can open, each with what it is for.
    pub skills: Vec<(String, String)>,
    /// Why it cannot work in this app; none when it can.
    pub missing: Option<String>,
}

/// An agent's lines, kept as a role: under a name that may also be an agent's.
#[derive(Serialize, Deserialize)]
#[serde(transparent)]
struct Kept(EngineSpec);

pub(crate) const KIND: Kind = Kept::KIND;

impl Record for Kept {
    const KIND: Kind = Kind::many("roles").with_text("instructions");
    const DEFAULTS: &'static [(&'static str, &'static str)] = EngineSpec::DEFAULTS;
    const LISTS: &'static [&'static str] = EngineSpec::LISTS;

    fn pointers() -> Vec<engine::record::Pointer> {
        EngineSpec::pointers()
    }
}

/// A role's file as an agent's lines, before it is kept.
pub(crate) fn typed_role(store: &Arc<dyn Store>, name: &str, written: &Written) -> Result<EngineSpec, Error> {
    let mut now = written.clone();
    agents::renamed(store, &mut now)?;
    let mut role = typed::<Kept>(store.as_ref(), name, &now)?.0;
    crate::team::without_team(&mut role);
    Ok(role)
}

/// The most skills that stand open as an item is begun: each is read in every prompt.
const MOST_SKILLS: usize = 2;

/// The one who sees to a mission (`mission::LEADS`): its file stands beside the roles, and nobody makes one.
pub const SUPER_AGENT: &str = crate::mission::LEADS;

/// Every role there is, by name, but for the super agent. One that cannot work here is among them, and says why.
pub fn roles(store: &Arc<dyn Store>, toolbox: &Toolbox) -> Vec<Role> {
    let own = agents::agents(store).into_iter().filter(|name| may_join(store, name));
    let names: BTreeSet<String> = own.chain(agents::or_nothing(store.names(KIND))).filter(|name| name != SUPER_AGENT).collect();
    let role = |name: String| {
        let read = worker(store, &name, &name, &[]).map(|spec| (spec.description.clone(), can_open(&spec), calls(store, &spec, toolbox)));
        let (description, skills, calls) = read.unwrap_or_else(|problem| (String::new(), Vec::new(), Err(problem.to_string())));
        Role { name, description, skills, missing: calls.as_ref().err().cloned(), calls: calls.unwrap_or_default() }
    };
    names.into_iter().map(role).collect()
}

/// The skills that stand closed in its prompt until it opens one.
fn can_open(spec: &EngineSpec) -> Vec<(String, String)> {
    spec.every_skill().skills.iter().map(|skill| (skill.name.clone(), skill.description.clone())).collect()
}

/// All that a role can call here as its file is now, the super agent's too: nothing where it cannot work.
pub(crate) fn calls_of(store: &Arc<dyn Store>, toolbox: &Toolbox, role: &str) -> Vec<String> {
    worker(store, role, role, &[]).ok().and_then(|spec| calls(store, &spec, toolbox).ok()).unwrap_or_default()
}

/// What this one can call; or a tool that this app has not, or that can do nothing here, as on a phone,
/// where no machine runs.
fn calls(store: &Arc<dyn Store>, spec: &EngineSpec, toolbox: &Toolbox) -> Result<Vec<String>, String> {
    let parts = spec.parts(toolbox, store.as_ref()).map_err(|problem| problem.to_string())?;
    let missing = parts.iter().flat_map(|part| artifacts(part, "")).find_map(|(_, artifact)| artifact.context.as_ref()?.missing());
    missing.map_or_else(|| Ok(parts.iter().flat_map(|part| flatten(part, "")).map(|tool| tool.name).collect()), Err)
}

/// Whoever does an item in this role, under a name of its own, with all of the role's calls but these.
/// Where it works is not the role's to say, unless its file keeps it in the sandbox: that takes from it, and
/// gives nothing. It brings no memory: it is told all it needs.
pub fn worker(store: &Arc<dyn Store>, name: &str, role: &str, without: &[String]) -> Result<EngineSpec, Error> {
    let mut role = if may_join(store, role) {
        agents::agent(store, role)?
    } else {
        let written = store.record(KIND, checked(role)?)?.ok_or_else(|| Error::file(role, "no role by that name"))?;
        typed_role(store, role, &written)?
    };
    crate::without_memory(&mut role);
    let without = [&role.without, without].concat();
    // (`shop-1.3.1`, one who works on a quest: no agent can have such a name, and so none its chat.)
    name.split('.').try_for_each(|part| checked(part).map(|_| ()))?;
    Ok(EngineSpec { name: name.to_string(), without, memory: false, place: role.place.clone().filter(|place| place.trim() == Machine::Sandbox.name()), folder: None, new_folder: false, team: None, ..role })
}

/// An agent of the person's own that they let be given work. It goes before a role of the same name.
pub fn may_join(store: &Arc<dyn Store>, name: &str) -> bool {
    let written = checked(name).ok().and_then(|name| agents::or_nothing(store.record(EngineSpec::KIND, name)));
    written.is_some_and(|written| written.keys.iter().any(|line| line.key == "team" && line.value == MAY_JOIN))
}

impl Role {
    /// As whoever gives out work is told of it: what it does, and the skills an item can be given open.
    pub fn told(&self) -> String {
        let skills: String = self.skills.iter().map(|(name, about)| format!("\n  - skill {name}: {about}")).collect();
        format!("- {}: {}{skills}", self.name, self.description)
    }

    /// Whether it can open each of these.
    pub fn can_open(&self, skills: &[String]) -> Result<(), String> {
        let names = || if self.skills.is_empty() { "none".to_string() } else { self.skills.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(", ") };
        match skills.iter().find(|skill| !self.skills.iter().any(|(name, _)| name == *skill)) {
            Some(unknown) => Err(format!("skills: {unknown} is no skill that {} can open (it can open: {})", self.name, names())),
            None if skills.len() > MOST_SKILLS => Err(format!("skills: {} are too many to read at once: name the one or two it needs most, and it opens others itself", skills.len())),
            None => Ok(()),
        }
    }

    /// Whether it can work here, and has each of these to be taken from it. One misspelt would leave it
    /// what somebody meant to take away.
    pub fn can_work_without(&self, without: &[String]) -> Result<(), String> {
        if let Some(why) = &self.missing {
            return Err(format!("{} cannot work here: {why}", self.name));
        }
        match without.iter().find(|gone| !self.calls.iter().any(|call| means(gone, call))) {
            Some(unknown) => Err(format!("without: {unknown} is no tool that {} has (it has: {})", self.name, self.calls.join(", "))),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use engine::{ReactEngine, Scripted};

    use super::*;
    use crate::building::tools;
    use crate::machine::Machines;
    use crate::stand_in::StandIn;
    use crate::tests::{on_every_place, store};
    use crate::{Desk, Themes};

    fn closed() -> Toolbox {
        crate::toolbox(Arc::new(Mutex::new(Themes::of(Vec::new()))), &Desk::closed())
    }

    fn role(files: &Arc<dyn Store>, toolbox: &Toolbox, name: &str) -> Role {
        roles(files, toolbox).into_iter().find(|role| role.name == name).unwrap()
    }

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    /// One answer of a worker's, and then its reply (twice: a plan holds the first back): its prompt, and
    /// all that was said in its chat.
    fn worked(files: &Arc<dyn Store>, toolbox: &Toolbox, spec: EngineSpec, act: &str) -> (String, String) {
        let reply = "think [x]\nact [reply(ok)]".to_string();
        let (name, model) = (spec.name.clone(), Arc::new(Scripted::new([format!("think [x]\nact [{act}]"), reply.clone(), reply])));
        let mut engine = ReactEngine::new(spec, model, files.clone(), toolbox).unwrap();
        pollster::block_on(engine.run("go")).unwrap();
        // (What it did opened the skills that it has it by.)
        let prompt = engine.write();
        (prompt, files.messages(&name).unwrap().into_iter().map(|message| message.words + "\n").collect())
    }

    /// The table of docs/super-agent.md, section 3: what each has, and by that what it has not.
    #[test]
    fn each_shipped_role_has_its_own_tools_and_no_others() {
        let has = |role: &Role| {
            let mut groups: Vec<&str> = role.calls.iter().map(|call| call.split('.').next().unwrap()).collect();
            groups.dedup();
            groups.join(" ")
        };
        let there = roles(&store(), &closed());
        let table: Vec<(&str, String, Option<String>)> = there.iter().map(|role| (role.name.as_str(), has(role), role.missing.clone())).collect();
        let expected = [("app", "theme screen app"), ("builder", "files terminal preview"), ("designer", "files canvas"), ("lead", "pad agent health status files terminal preview canvas screen"), ("tester", "files terminal preview screen"), ("worker", "status files terminal preview canvas screen")];
        assert_eq!(table, expected.map(|(name, tools)| (name, tools.to_string(), None)));
        assert!(there.iter().all(|role| !role.description.is_empty()));
        let files_of_tester: Vec<&String> = there[4].calls.iter().filter(|call| call.starts_with("files.")).collect();
        assert_eq!(files_of_tester, ["files.open"]);
    }

    #[test]
    fn the_chat_pages_agents_are_those_it_had_and_its_builder_is_not_the_role() {
        let files = store();
        assert_eq!(agents::agents(&files), ["builder", "chat", "developer"]);
        assert!(agents::agent(&files, "builder").unwrap().memory);
        assert!(!role(&files, &closed(), "builder").calls.iter().any(|call| call.starts_with("canvas")));
    }

    #[test]
    fn a_tester_reads_and_runs_and_no_call_of_its_writes_a_file() {
        let (files, machine) = (store(), StandIn::new("tester"));
        std::fs::create_dir_all(machine.folder("dev/t")).unwrap();
        std::fs::write(machine.folder("dev/t/a.txt"), "one\n").unwrap();
        let tester = worker(&files, "t", "tester", &[]).unwrap();
        let act = "files.open(a.txt), terminal.run(cat a.txt), files.write(b.txt, two), files(write(b.txt, two)), files.edit(a.txt, one, two), reply(Shall I go on?)";
        let (prompt, said) = worked(&files, &tools(&machine), tester, act);
        assert!(prompt.contains(".open(path") && !prompt.contains(".write(path"), "{prompt}");
        assert!(said.contains("one\n[exit 0]") && said.contains("error: no tool named files.write") && said.contains("error: no tool named files.edit"), "{said}");
        assert!(!machine.folder("dev/t/b.txt").exists());
        assert_eq!(std::fs::read_to_string(machine.folder("dev/t/a.txt")).unwrap(), "one\n");
        machine.end();
    }

    #[test]
    fn what_is_taken_away_for_one_item_is_gone_for_that_one_and_nothing_can_be_added() {
        let (files, machine) = (store(), StandIn::new("narrowed"));
        let toolbox = tools(&machine);
        let narrow = worker(&files, "n", "builder", &names(&["terminal", "files.write"])).unwrap();
        let (_, said) = worked(&files, &toolbox, narrow, "terminal.run(touch a.txt), files.write(a.txt, x)");
        assert!(said.contains("error: no tool named terminal.run") && said.contains("error: no tool named files.write"), "{said}");
        assert!(!machine.folder("dev/n/a.txt").exists());
        let (_, said) = worked(&files, &toolbox, worker(&files, "w", "builder", &[]).unwrap(), "terminal.run(touch b.txt)");
        assert!(said.contains("[exit 0]") && machine.folder("dev/w/b.txt").exists(), "the next one has all of its role: {said}");
        // One who works on a quest has a name with dots; one that leaves its folder is none.
        assert!(worker(&files, "shop-1.3.1", "tester", &[]).is_ok());
        for name in ["../x", "a/b", "a..b", ""] {
            assert!(worker(&files, name, "tester", &[]).is_err(), "{name}");
        }
        // What the role has not cannot be named, not as more and not misspelt: neither to the one who
        // gives out the work, nor past it.
        for unknown in ["app", "files.wirte", "file", ""] {
            let without = names(&[unknown]);
            assert!(role(&files, &toolbox, "tester").can_work_without(&without).unwrap_err().contains("is no tool that tester has (it has: files.open, terminal.run"));
            assert!(worker(&files, "x", "tester", &without).unwrap().parts(&toolbox, files.as_ref()).err().unwrap().to_string().contains("is no tool it has"), "{unknown}");
        }
        drop(toolbox); // it holds the desk, and the machine ends once nobody does
        machine.end();
    }

    #[test]
    fn what_the_roles_own_file_takes_away_stays_away() {
        let files = store();
        agents::make(&files, "ada", "", "").unwrap();
        for (key, value) in [("team", MAY_JOIN), ("tools", "files, terminal"), ("without", "files.edit, terminal")] {
            agents::set(&files, "ada", key, value).unwrap();
        }
        assert_eq!(role(&files, &closed(), "ada").calls, ["files.open", "files.write"]);
        let spec = worker(&files, "x", "ada", &names(&["files.write"])).unwrap();
        assert_eq!(calls(&files, &spec, &closed()).unwrap(), ["files.open"]);
    }

    #[test]
    fn an_agent_of_the_persons_is_a_role_only_where_its_file_says_so() {
        on_every_place(|files| {
            agents::make(files, "ada", "Writes letters.", "Be kind.").unwrap();
            assert!(!roles(files, &closed()).iter().any(|role| role.name == "ada") && worker(files, "x", "ada", &[]).is_err());
            // One that was made for another's team is that one's.
            agents::set(files, "ada", "team", "lead").unwrap();
            assert!(!roles(files, &closed()).iter().any(|role| role.name == "ada"));
            for (key, value) in [("team", MAY_JOIN), ("folder", "dev/hers"), ("place", "computer"), ("model", "small")] {
                agents::set(files, "ada", key, value).unwrap();
            }
            assert_eq!((role(files, &closed(), "ada").description.as_str(), role(files, &closed(), "ada").missing), ("Writes letters.", None));
            let works = worker(files, "x", "ada", &[]).unwrap();
            assert_eq!((works.name.as_str(), works.model.as_deref(), works.memory, works.folder, works.place), ("x", Some("small"), false, None, None));
            // A place that gives more is not theirs to bring; one that keeps it from the computer holds.
            agents::set(files, "ada", "place", "sandbox").unwrap();
            assert_eq!(worker(files, "x", "ada", &[]).unwrap().place.as_deref(), Some("sandbox"));
            agents::set(files, "ada", "place", "computer").unwrap();
            // On the Chat page it is as it was: on nobody's team, with its own folder and its own places.
            let engine = crate::engine(files, &closed(), "ada", Arc::new(Scripted::new([""; 0]))).unwrap();
            assert!(engine.tools.every().iter().any(|tool| tool.name == "env.create"));
            // Of two of one name, the person's own is the role.
            agents::set(files, "builder", "team", MAY_JOIN).unwrap();
            assert_eq!(roles(files, &closed()).iter().filter(|role| role.name == "builder").count(), 1);
            assert!(role(files, &closed(), "builder").calls.iter().any(|call| call.starts_with("canvas")));
        });
    }

    #[test]
    fn a_role_that_needs_what_this_app_has_not_says_why_and_cannot_be_given_work() {
        let (files, (desk, _wishes)) = (store(), crate::desk::desk());
        desk.works_in(Machines { sandbox: Err("no Linux machine starts here".into()), ..Machines::default() });
        let mut toolbox = crate::toolbox(Arc::new(Mutex::new(Themes::of(Vec::new()))), &desk);
        toolbox.parts.retain(|part| part.name() != "screen");
        let why: Vec<(String, String)> = roles(&files, &toolbox).into_iter().filter_map(|role| Some((role.name.clone(), role.can_work_without(&[]).err()?))).collect();
        let expected = [("app", "app cannot work here: skills/theme.md: tools: no tool named screen"), ("builder", "builder cannot work here: no Linux machine starts here"), ("designer", "no Linux machine"), ("lead", "no tool named screen"), ("tester", "no tool named screen"), ("worker", "no tool named screen")];
        assert_eq!(why.len(), expected.len(), "{why:?}");
        for ((name, why), (expected, reason)) in why.iter().zip(expected) {
            assert!(name == expected && why.contains(reason), "{name}: {why}");
        }
    }

    #[test]
    fn what_the_person_changes_in_a_role_holds_from_the_next_item_on() {
        on_every_place(|files| {
            let written_with = |files: &Arc<dyn Store>, tools: &str| files.record(KIND, "tester").unwrap().unwrap().with("tools", tools).values();
            files.write(KIND, "tester", &written_with(files, "files.open")).unwrap();
            assert_eq!(role(files, &closed(), "tester").calls, ["files.open"]);
            files.write(KIND, "tester", &written_with(files, "files.open, files.wirte")).unwrap();
            assert!(role(files, &closed(), "tester").missing.unwrap().contains("no tool named files.wirte"));
            // One that cannot be read is there, with the reason, and keeps no other from work.
            files.write(KIND, "cook", &crate::values(&[("tols", "files"), ("instructions", "Cook.")])).unwrap();
            assert!(role(files, &closed(), "cook").missing.unwrap().contains("tols") && role(files, &closed(), "builder").missing.is_none());
        });
    }
}
