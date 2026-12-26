//! The missions, as tools: what the person says to one, and what they see of it. None of them works on anything:
//! each writes the mission's record, and the host sees to what follows (`hosting/missions.rs`), with a window or
//! without.

use std::sync::{Arc, Mutex};

use chat::mission::{self, May, Mission, State, run};
use chat::Themes;

use super::*;

fn told(problem: engine::Error) -> String {
    match problem {
        engine::Error::File { message, .. } => message,
        other => other.to_string(),
    }
}

fn is_on(words: &Option<String>, otherwise: bool) -> Result<bool, String> {
    match words.as_deref().map(str::trim) {
        None | Some("") => Ok(otherwise),
        Some("on" | "yes") => Ok(true),
        Some("off" | "no") => Ok(false),
        Some(other) => Err(format!("{other:?}: this is on or off")),
    }
}

/// Where it stands, in a word, for a list and a command line.
pub fn stands(mission: &Mission) -> String {
    match &mission.state {
        State::Stopped(_) if mission.is_ending => "stopping: what it runs is being ended".into(),
        State::AtWork => "at work".into(),
        State::Waits(why) => format!("waits: {why}"),
        State::Stopped(why) if why.is_empty() => "stopped".into(),
        State::Stopped(why) => format!("stopped: {why}"),
    }
}

/// One in a line of its own: name, state, how much is made, its goal.
fn line(mission: &Mission) -> String {
    let made = mission.progress().map_or(String::new(), |percent| format!(", {percent}%"));
    let wants = if mission.paper.goal.is_empty() { &mission.paper.mission } else { &mission.paper.goal };
    let asks = match mission.open_questions().count() {
        0 => String::new(),
        n => format!(", {n} to answer"),
    };
    format!("{}: {}{made}{asks} - {}", mission.name, stands(mission), wants.lines().next().unwrap_or_default())
}

tool! {
    /// Begin a mission: what the person wants, worked on feature by feature by
    /// a super agent, its leads and their workers, until all of it is there. In
    /// the mission's folder they may write, run commands and start servers
    /// without asking; nothing outside it, nothing sent anywhere, no push. It
    /// uses the plan of the model's program until it is stopped.
    fn begin_mission(
        store: &dyn Store,
        /// What is wanted, in the person's own words.
        wants: String,
        /// The folder it is made in, from the agents' own folder (Permissions);
        /// left out, a new one. One with a GOAL.md goes on with its list.
        folder: Option<String>,
        /// "no": each command waits for a yes, none is held to the folder.
        folder_yes: Option<String>,
        /// "on": it may fetch packages.
        fetch: Option<String>,
        /// "on": it goes on where the plan is used up, and more is paid for.
        beyond: Option<String>,
    ) -> Result<String, String> {
        let files = store.agents()?;
        let folder = folder.map(|folder| folder.trim().trim_matches('/').to_string()).filter(|folder| !folder.is_empty());
        if folder.as_deref().is_some_and(|folder| folder.starts_with('~') || folder.split('/').any(|step| step == ".." || step == "." || step.is_empty())) {
            return Err("folder: write it plainly, from the agents' own folder, such as shop".into());
        }
        let home = crate::host::computers_home(&crate::place::wish(store)?.home)?;
        let goal_file = folder.as_ref().and_then(|folder| std::fs::read_to_string(home.join(folder).join("GOAL.md")).ok());
        let may = May { folder: is_on(&folder_yes, true)?, fetch: is_on(&fetch, false)?, beyond: is_on(&beyond, false)? };
        let toolbox = chat::toolbox(Arc::new(Mutex::new(Themes::of(Vec::new()))), &chat::Desk::closed());
        let calls = run::may_call(&files, &toolbox);
        let begun = mission::begin(&files, &wants, folder.as_deref(), may, calls, goal_file.as_deref()).map_err(told)?;
        Ok(format!("{}: begun, in {}", begun.name, home.join(&begun.folder).display()))
    }
}

tool! {
    /// Say more to a mission, at any time: another direction, a new wish, what
    /// was wrong. Whoever it is for hears it before its next step.
    fn say_to_mission(
        store: &dyn Store,
        /// The mission's name.
        mission: String,
        /// What the person says.
        words: String,
        /// One of its agents, by name; left out, the super agent.
        agent: Option<String>,
    ) -> Result<String, String> {
        mission::say(&store.agents()?, &mission, agent.as_deref().filter(|agent| !agent.is_empty()), &words).map_err(told)?;
        Ok(format!("{mission}: said"))
    }
}

tool! {
    /// Answer what a mission asks the person. Whoever waits for it goes on.
    fn answer_mission(
        store: &dyn Store,
        /// The mission's name.
        mission: String,
        /// The number of the question, from 1, as the mission shows it.
        question: String,
        /// The answer: its number, or in the person's own words.
        answer: String,
    ) -> Result<String, String> {
        let n = question.trim().parse::<usize>().ok().and_then(|n| n.checked_sub(1)).ok_or("question: its number, from 1")?;
        mission::answer(&store.agents()?, &mission, n, &answer).map_err(told)?;
        Ok(format!("{mission}: answered"))
    }
}

tool! {
    /// Stop a mission: whoever works on it lets go at once, and every process
    /// they began ends. It goes on where it was with go_on_with_mission.
    fn stop_mission(
        store: &dyn Store,
        /// The mission's name; "every" stops all of them.
        mission: String,
    ) -> Result<String, String> {
        let files = store.agents()?;
        let names = if mission == "every" { mission::missions(&files).map_err(told)? } else { vec![mission.clone()] };
        for name in &names {
            // (One that rests has nothing to stop but the server of what it made.)
            mission::change(&files, name, |mission| Ok(mission.is_open = false)).map_err(told)?;
            if mission != "every" || mission::mission(&files, name).map_err(told)?.state == State::AtWork {
                mission::stop(&files, name, "").map_err(told)?;
            }
        }
        let is_ending = names.iter().any(|name| mission::mission(&files, name).is_ok_and(|mission| mission.is_ending));
        Ok(format!("{mission}: {}", if is_ending { "is being stopped" } else { "stopped" }))
    }
}

tool! {
    /// Let a mission that was stopped, or rests, go on where it was.
    fn go_on_with_mission(
        store: &dyn Store,
        /// The mission's name.
        mission: String,
        /// "on" or "off": whether it may fetch packages from now on.
        fetch: Option<String>,
        /// "on" or "off": whether it goes on beyond the plan.
        beyond: Option<String>,
    ) -> Result<String, String> {
        let files = store.agents()?;
        let may = mission::mission(&files, &mission).map_err(told)?.may;
        mission::allow(&files, &mission, May { fetch: is_on(&fetch, may.fetch)?, beyond: is_on(&beyond, may.beyond)?, ..may }).map_err(told)?;
        mission::go_on(&files, &mission).map_err(told)?;
        Ok(format!("{mission}: goes on"))
    }
}

tool! {
    /// Start what a mission made, to see it, or end it again.
    fn run_made(
        store: &dyn Store,
        /// The mission's name.
        mission: String,
        /// "off": its server ends.
        open: Option<String>,
    ) -> Result<String, String> {
        let is_open = is_on(&open, true)?;
        mission::show(&store.agents()?, &mission, is_open).map_err(told)?;
        Ok(format!("{mission}: {}", if is_open { "is started" } else { "is ended" }))
    }
}

tool! {
    /// End one program that a mission started, by its name, with all that it
    /// started itself. The mission goes on.
    fn stop_run(
        store: &dyn Store,
        /// The mission's name.
        mission: String,
        /// The program's name, as the mission has it.
        name: String,
        /// The folder it runs in, whole; left out, the mission's own.
        folder: Option<String>,
    ) -> Result<String, String> {
        let record = mission::mission(&store.agents()?, &mission).map_err(told)?;
        end_run(store, &record, &name, folder.filter(|folder| !folder.is_empty()))?;
        Ok(format!("{name}: ended"))
    }
}

#[cfg(all(unix, not(target_os = "ios")))]
fn end_run(store: &dyn Store, mission: &Mission, name: &str, folder: Option<String>) -> Result<(), String> {
    let home = crate::place::wish(store)?.home;
    let state = store.state_folder().ok_or("this state is in no folder, so nothing runs for it")?;
    let folder = folder.map_or_else(|| Ok::<_, String>(crate::host::computers_home(&home)?.join(&mission.folder).to_string_lossy().into_owned()), Ok)?;
    crate::hosting::missions::stop_run(state, &home, mission, name, &folder)?;
    crate::quests::here::runs_changed(&mission.name);
    Ok(())
}

#[cfg(not(all(unix, not(target_os = "ios"))))]
fn end_run(_: &dyn Store, _: &Mission, name: &str, _: Option<String>) -> Result<(), String> {
    Err(format!("{name}: a mission runs on a computer, and here there is none"))
}

tool! {
    /// Remove a mission that is not at work, or a quest of before, with all
    /// that was said by those who worked on it. What it made stays.
    fn forget_mission(
        store: &dyn Store,
        /// The mission's name.
        mission: String,
    ) -> Result<String, String> {
        let files = store.agents()?;
        if mission::missions(&files).map_err(told)?.contains(&mission) {
            let folder = mission::mission(&files, &mission).map_err(told)?.folder;
            mission::forget(&files, &mission).map_err(told)?;
            // (How the folder was before is of no use to anybody then. One that is not there is no loss either.)
            if let Ok(home) = crate::place::wish(store).and_then(|wish| crate::host::computers_home(&wish.home)) {
                let _ = std::fs::remove_dir_all(home.join(format!("{folder}.copies")).join(mission::before(&mission)));
            }
            Ok(())
        } else { chat::quest::forget(&files, &mission) }.map_err(told)?;
        Ok(format!("{mission}: forgotten; the files it made stay"))
    }
}

tool! {
    /// Every mission, a line each; or one of them whole: what is wanted, its
    /// ideas, who works, what they last said, what it asks. As JSON when asked.
    fn missions(
        store: &dyn Store,
        /// The name of one; left out, all of them.
        mission: Option<String>,
        /// One of its agents: what was said in its chat, and by whom.
        agent: Option<String>,
        /// "json": as data, for a program.
        form: Option<String>,
    ) -> Result<String, String> {
        let (files, is_data) = (store.agents()?, form.as_deref() == Some("json"));
        let Some(name) = mission.filter(|name| !name.is_empty()) else {
            let every: Vec<Mission> = mission::missions(&files).map_err(told)?.iter().filter_map(|name| mission::mission(&files, name).ok()).collect();
            return Ok(match is_data {
                true => serde_json::Value::Array(self::every(&files)).to_string(),
                false if every.is_empty() => "no mission yet".into(),
                false => every.iter().map(line).collect::<Vec<_>>().join("\n"),
            });
        };
        let mission = mission::mission(&files, &name).map_err(told)?;
        if let Some(agent) = agent.filter(|agent| !agent.is_empty()) {
            if is_data {
                return Ok(serde_json::Value::Array(log(&files, &name, &agent)?).to_string());
            }
            mission.agent(&agent)?;
            let said = files.messages(&mission.chat(&agent)).map_err(told)?;
            return Ok(said.iter().map(|message| format!("{} {:?}: {}", message.at, message.role, message.words)).collect::<Vec<_>>().join("\n"));
        }
        Ok(if is_data { data(&mission).to_string() } else { whole(&mission) })
    }
}

/// Every mission that reads, as data.
pub fn every(files: &Arc<dyn engine::Store>) -> Vec<serde_json::Value> {
    mission::missions(files).unwrap_or_default().iter().filter_map(|name| mission::mission(files, name).ok()).map(|mission| data(&mission)).collect()
}

/// What was said in the chat of one of a mission's agents, as data.
pub fn log(files: &Arc<dyn engine::Store>, mission: &str, agent: &str) -> Result<Vec<serde_json::Value>, String> {
    let mission = mission::mission(files, mission).map_err(told)?;
    mission.agent(agent)?;
    let said = files.messages(&mission.chat(agent)).map_err(told)?;
    Ok(said.iter().map(|message| json!({ "role": format!("{:?}", message.role).to_lowercase(), "at": message.at, "words": message.words })).collect())
}

/// All that a page shows of one, as data.
pub fn data(mission: &Mission) -> serde_json::Value {
    let mut whole = serde_json::to_value(mission).unwrap_or_default();
    let (calls, used) = mission.used();
    let items = |items: &[mission::list::Item]| items.iter().map(|item| json!({ "n": item.n, "what": item.what, "mark": item.mark.word(), "when": item.when, "size": item.size.map(|size| size.word()), "calls": item.calls, "took": item.took, "needs": item.needs, "next": item.next, "seen": item.seen, "who": item.who })).collect::<Vec<_>>();
    for (agent, known) in whole["crew"].as_array_mut().into_iter().flatten().zip(&mission.crew) {
        agent["is"] = json!(mission.stands(known));
        agent["pad"] = json!(items(&known.pad));
        agent["progress"] = json!(mission::list::progress(&known.pad));
    }
    whole["name"] = json!(mission.name);
    whole["stands"] = json!(stands(mission));
    whole["progress"] = json!(mission.progress());
    whole["goal"] = json!(mission.paper.goal);
    whole["mission"] = json!(mission.paper.mission);
    whole["direction"] = json!(mission.paper.direction);
    whole["way"] = json!(mission.paper.way);
    whole["seen"] = json!(mission.paper.seen);
    whole["next"] = json!(mission.paper.next);
    whole["ideas"] = json!(items(&mission.paper.ideas));
    whole["used"] = json!({ "calls": calls, "read": used.read, "cached": used.cached, "wrote": used.wrote, "seconds": used.seconds });
    // (The rights as they were given are the record's own, and long.)
    whole.as_object_mut().into_iter().for_each(|all| drop(all.remove("calls")));
    whole
}

fn whole(mission: &Mission) -> String {
    let crew: Vec<String> = mission.crew.iter().map(|agent| format!("- {} ({}, for {}): {}, {} calls{}", agent.name, agent.role, if agent.parent.is_empty() { "you" } else { &agent.parent }, mission.stands(agent), agent.calls, agent.status.as_ref().map_or(String::new(), |status| format!("; now: {}", status.now)))).collect();
    let asked: Vec<String> = mission.open_questions().map(|(n, question)| format!("{}. {} [{}]", n + 1, question.what, question.answers.join(" / "))).collect();
    let (calls, used) = mission.used();
    let mut parts = vec![line(mission), String::new(), mission.paper.write(), format!("\nWho works:\n{}", crew.join("\n"))];
    if !mission.cannot_hold.is_empty() && !mission.is_stopped() {
        parts.push(format!("\nThis computer cannot hold commands to the mission's folder, so each one waits for your yes. Why: {} How to mend it: docs/super-agent.md, section 10.", mission.cannot_hold));
    }
    if !mission.failed.is_empty() {
        let each: Vec<String> = mission.failed.iter().map(|failed| format!("- {}, {}: {}", failed.whose(), mission::short_time(&failed.at), failed.why)).collect();
        parts.push(format!("\nModels that gave no answer:\n{}", each.join("\n")));
    }
    if !asked.is_empty() {
        parts.push(format!("\nIt asks:\n{}", asked.join("\n")));
    }
    if !mission.proposes.is_empty() {
        parts.push(format!("\nCould come next:\n- {}", mission.proposes.join("\n- ")));
    }
    if let Some(port) = mission.port {
        parts.push(format!("\nOpen at http://127.0.0.1:{port}/"));
    }
    parts.push(format!("\n{calls} calls; {} tokens read ({} from the cache), {} written; {} s", used.read, used.cached, used.wrote, used.seconds));
    parts.join("\n")
}
