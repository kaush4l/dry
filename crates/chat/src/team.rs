//! team.rs: an agent that another one made. Agents made others for a team of their own until 2026-12-25; now a
//! mission has leads and workers (`mission/`). One that was made so opens as any other, and says who made it:
//!
//! ```text
//! agents/lead-tester/agent.md    team: lead ─► in lead's folder, with no more than lead still has
//! ```

use std::sync::Arc;

use engine::{BY_SKILL, EngineSpec, Error, Record, Store};

use crate::{agents, folder};

/// Tools that were an agent's then: `team`, and `job` of who led a quest.
pub(crate) const BEFORE: [&str; 2] = ["team", "job"];

/// This agent and every one made for it: its team, their teams, and so on.
pub fn with_team(files: &Arc<dyn Store>, name: &str) -> Vec<String> {
    let maker_of = |name: &String| agents::or_nothing(files.record(EngineSpec::KIND, name)).and_then(|written| written.keys.iter().find(|line| line.key == "team").map(|line| line.value.clone()));
    let every: Vec<(String, Option<String>)> = agents::agents(files).into_iter().map(|name| (maker_of(&name), name)).map(|(maker, name)| (name, maker)).collect();
    let mut found = vec![name.to_string()];
    let mut at = 0;
    while at < found.len() {
        let made: Vec<String> = every.iter().filter(|(name, maker)| maker.as_ref() == Some(&found[at]) && !found.contains(name)).map(|(name, _)| name.clone()).collect();
        found.extend(made);
        at += 1;
    }
    found
}

/// An agent, a role or what they name, from then, without what is no more: its file opens, and stays as it is.
pub(crate) fn without_team(spec: &mut EngineSpec) {
    let is_there = |tool: &String| !BEFORE.contains(&tool.split('.').next().unwrap_or(tool));
    spec.tools.retain(is_there);
    spec.without.retain(is_there);
    let of_artifacts = spec.artifacts.iter_mut().flat_map(|artifact| {
        artifact.tools.retain(is_there);
        artifact.skills.iter_mut().chain(&mut artifact.always)
    });
    spec.skills.iter_mut().chain(&mut spec.always).chain(of_artifacts).for_each(|skill| skill.tools.retain(is_there));
}

/// Whether this line names the skill or the artifact `team`, which shipped.
pub(crate) fn is_of_before(line: &str, name: &str) -> bool {
    ["skills", "always", "artifacts"].contains(&line) && name == "team"
}

/// An agent as it works: one on a team is in its maker's folder as that is now, and has of its tools
/// and artifacts only those that its maker still has. `asked` are the agents whose makers are looked
/// for already: two that were written by hand may each say that the other made them.
pub(crate) fn as_it_works(files: &Arc<dyn Store>, name: &str, asked: &mut Vec<String>) -> Result<EngineSpec, Error> {
    let mut spec = agents::agent(files, name)?;
    asked.push(name.to_string());
    let Some(maker) = spec.maker().map(str::to_string).filter(|maker| !asked.contains(maker)) else { return Ok(spec) };
    // One whose maker is gone, or cannot be read, is an agent on its own.
    let Ok(maker) = as_it_works(files, &maker, asked) else { return Ok(spec) };
    // A place of its own, which its file could name, would be another machine than its maker was given.
    (spec.place, spec.folder, spec.new_folder) = (maker.place.clone(), Some(folder::name_of(&maker)), maker.new_folder);
    spec.tools.retain(|tool| tool == BY_SKILL || maker.has_all(tool));
    for skill in spec.skills.iter_mut().chain(&mut spec.always) {
        skill.tools.retain(|tool| maker.has_all(tool));
    }
    spec.artifacts.retain(|artifact| gives(&maker, &artifact.name));
    if !maker.may_use.is_empty() {
        let is_let = |model: &String| maker.may_use.contains(model);
        spec.model = spec.model.filter(is_let);
        spec.may_use.retain(is_let);
        if spec.may_use.is_empty() {
            spec.may_use = maker.may_use.clone();
        }
    }
    Ok(spec)
}

/// Whether this maker has the whole of an artifact made from a file, and so may give it.
fn gives(maker: &EngineSpec, artifact: &str) -> bool {
    maker.artifacts.iter().any(|given| given.name == artifact && given.tools.iter().all(|tool| maker.has_all(tool)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::building::seen;
    use crate::stand_in::StandIn;
    use crate::tests::{on_every_place, store};
    use crate::{self as chat, values};

    /// One that leads, one that it made, and one that this one made, as their files were.
    fn with_a_team_of_a_team(files: &Arc<dyn Store>) {
        agents::make_of(files, "lead", &values(&[("tools", "canvas, team"), ("artifacts", "workspace, team"), ("skills", "team, files"), ("folder", "dev/lead"), ("instructions", "Lead.")])).unwrap();
        for (name, maker) in [("lead-tester", "lead"), ("lead-tester-helper", "lead-tester")] {
            agents::make_of(files, name, &values(&[("tools", "canvas"), ("artifacts", "workspace, team"), ("folder", "dev/lead"), ("team", maker), ("instructions", "Help.")])).unwrap();
        }
    }

    #[test]
    fn one_from_when_agents_had_teams_opens_with_all_else_it_had_and_its_file_stays() {
        on_every_place(|files| {
            with_a_team_of_a_team(files);
            let machine = StandIn::new("team-before");
            let view = seen(files, &machine, "lead");
            assert!(view.tools.iter().any(|(call, _)| call.starts_with("files.write")) && !view.tools.iter().any(|(call, _)| call.starts_with("team")));
            assert_eq!(agents::agent_without(files, "lead").unwrap().1.len(), 0);
            assert_eq!(agents::named(files, "lead", "artifacts").unwrap(), ["workspace", "team"]);
            machine.end();
        });
    }

    #[test]
    fn an_agent_that_goes_takes_its_team_and_theirs_with_it() {
        on_every_place(|files| {
            with_a_team_of_a_team(files);
            assert_eq!(with_team(files, "lead"), ["lead", "lead-tester", "lead-tester-helper"]);
            agents::delete(files, "lead").unwrap();
            assert_eq!(chat::agents(files), ["builder", "chat", "developer"]);
        });
    }

    #[test]
    fn a_member_works_where_its_maker_works_now_and_with_what_its_maker_still_has() {
        let (files, machine) = (store(), StandIn::new("team-moved"));
        with_a_team_of_a_team(&files);
        for (key, value) in [("folder", "dev/shop"), ("artifacts", "team"), ("tools", "files")] {
            agents::set(&files, "lead", key, value).unwrap();
        }
        for name in ["lead-tester", "lead-tester-helper"] {
            let view = seen(&files, &machine, name);
            assert!(view.tools.iter().all(|(call, _)| !call.starts_with("canvas") && !call.starts_with("terminal")), "{:?}", view.tools);
            assert_eq!(folder::name_of(&as_it_works(&files, name, &mut Vec::new()).unwrap()), "dev/shop");
        }
        // Two that each say the other made them, by hand: each is read once.
        agents::set(&files, "lead", "team", "lead-tester").unwrap();
        assert!(as_it_works(&files, "lead", &mut Vec::new()).is_ok());
        machine.end();
    }

    #[test]
    fn a_maker_with_some_calls_of_a_tool_leaves_those_it_made_no_more_than_those() {
        let files = store();
        with_a_team_of_a_team(&files);
        agents::set(&files, "lead", "without", "files.write").unwrap();
        for (key, value) in [("tools", "files, files.open"), ("artifacts", "workspace")] {
            agents::set(&files, "lead-tester", key, value).unwrap();
        }
        let works = as_it_works(&files, "lead-tester", &mut Vec::new()).unwrap();
        assert_eq!((works.tools, works.artifacts.len()), (vec!["files.open".to_string()], 0));
    }

    #[test]
    fn a_copy_of_one_that_was_made_is_nobodys() {
        on_every_place(|files| {
            with_a_team_of_a_team(files);
            agents::set(files, "lead-tester", "folder", "dev/lead-tester").unwrap();
            agents::duplicate(files, "lead-tester", "bo").unwrap();
            let bo = agents::agent(files, "bo").unwrap();
            assert_eq!((bo.team, bo.folder, bo.new_folder), (None, None, true));
        });
    }
}
