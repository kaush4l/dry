//! Phases: the stages of an engine's work, written in its file.
//!
//! ```markdown
//! ## phase: plan
//! - tools: read, artifact
//! Read what is there. Write the plan as the `plan` artifact.
//!
//! ## phase: build
//! - response: call
//! Do the plan one step at a time.
//! ```
//!
//! ```text
//!   the person speaks ──► plan ── goto-phase ──► build ── goto-phase ──► prove ──► reply
//!                           ▲                      │
//!                           └───── goto-phase ─────┘      (forward or back, any phase)
//! ```
//!
//! A phase has a name, a goal (its text, word for word), and two settings
//! it may leave out:
//!
//! | setting    | says | left out |
//! |------------|------|----------|
//! | `tools`    | which of the engine's tools the model is offered in this phase; a tool of one of its MCP servers as `server.tool`, or `server.*` for all of that server's (`served.rs`) | all of them |
//! | `response` | `call`: every answer in this phase must call a tool. `reply`: it may also just answer | `reply` |
//!
//! Why phases: the model always reads which stage it is in and what that
//! stage is for, and is offered only that stage's tools, so a long piece
//! of work goes the same way each time. An engine with no phase section
//! has none of this, and asks exactly as it did before there were phases.
//!
//! Where a run is in its phases is not kept anywhere: `now` works it out
//! from the run's turns each time. So a kept run needs no new field, and a
//! run can never say one phase while its turns say another.
//!
//! | what happened in the run | the phase after it |
//! |--------------------------|--------------------|
//! | nothing yet | the first |
//! | a `goto-phase` step that worked | the phase it named |
//! | the person speaks after a reply | the first: new work starts at the start |
//! | the person speaks in the middle of work | the same: they are steering |
//!
//! `goto-phase` is the one tool no host does. The engine answers it at
//! once (`Agent::step` in `mod.rs`), because moving changes nothing
//! outside the run. It is offered while there is another phase to go to.
//!
//! Pure: reading, working out the place, and the words the model is told.

use super::Agent;
use super::app;
use super::card::{Card, Takes};
use super::declaration::{APP_CALL, APP_TOOLS};
use super::run::{Call, Run, Step, Turn};
use super::served;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// The tool that moves a run to another phase.
pub const GOTO: &str = "goto-phase";

/// What a phase has, for the reader's messages.
const SETTINGS: &str = "tools, response";

/// How the model may answer in a phase.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Response {
    /// With words alone (the reply, which ends the turn) or with a tool.
    #[default]
    Reply,
    /// Only with a tool: the API is asked to take nothing else.
    Call,
}

/// One stage of an engine's work.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Phase {
    pub name: String,
    /// The tools the model is offered in this phase, of those the engine
    /// has. `None`: all of them.
    #[serde(default)]
    pub tools: Option<Vec<String>>,
    #[serde(default)]
    pub response: Response,
    /// What the phase is for: its text, word for word.
    pub goal: String,
}

impl Phase {
    /// Whether a tool is one the model is offered in this phase.
    /// `goto-phase` always is: it is how a phase is left. A line that
    /// names `calc.*` has every tool of the server `calc`.
    pub fn has(&self, tool: &str) -> bool {
        // A line that names `app` has the two tools that reach the app's own (`app.rs`).
        let generic = |name: &String| name == app::APP && (tool == APP_TOOLS.name || tool == APP_CALL.name);
        let named = |name: &String| name == tool || generic(name) || name.strip_suffix(served::ALL).is_some_and(|server| !server.is_empty() && tool.starts_with(server));
        tool == GOTO || self.tools.as_ref().is_none_or(|tools| tools.iter().any(named))
    }
}

impl Agent {
    /// The phase a run is in. `None`: the engine has no phases.
    pub fn phase(&self, run: &Run) -> Option<&Phase> {
        self.engine.phases.get(now(&self.engine.phases, &run.turns))
    }

    /// The tools the model is offered in phase `at`: the agent's own that
    /// the phase has, in the agent's order. All of them when the engine
    /// has no phases. A card of a server's tool (a host adds those for one
    /// request, `with_served`) is offered where the file names it, which a
    /// phase without a `tools` line also narrows (`served.rs`).
    // (`Cow`: the agent's own list, borrowed, or a shorter one made here.)
    pub(super) fn offered(&self, at: usize) -> Cow<'_, [Card]> {
        let phase = self.engine.phases.get(at);
        let narrowed = phase.is_some_and(|phase| phase.tools.is_some());
        let serves = self.cards.iter().any(|card| self.engine.served(&card.name).is_some());
        // A tool of the app's named directly (`app.rs`) that `## tools`
        // does not name: only a phase's line does, so only there is it offered.
        let of_a_phase_only = |card: &Card| app::direct(&card.name).is_some() && !self.engine.tools.contains(&card.name);
        if !narrowed && !serves && !self.cards.iter().any(of_a_phase_only) {
            return Cow::Borrowed(&self.cards);
        }
        let offered = |card: &&Card| match self.engine.served(&card.name) {
            Some(_) => self.engine.offers_served(at, &card.name),
            None if of_a_phase_only(card) => phase.is_some_and(|phase| phase.tools.is_some() && phase.has(&card.name)),
            None => phase.is_none_or(|phase| phase.has(&card.name)),
        };
        Cow::Owned(self.cards.iter().filter(offered).cloned().collect())
    }

    /// The step of a `goto-phase` call made in phase `at`, already
    /// answered, with `at` moved when it worked. `None`: the call is not
    /// one, or the engine has no other phase to go to.
    pub(super) fn gone(&self, call: &Call, at: &mut usize) -> Option<Step> {
        let phases = &self.engine.phases;
        if call.name != GOTO || phases.len() < 2 {
            return None;
        }
        let name = call.with["name"].as_str().unwrap_or_default();
        // Its values are checked as any call's are, then the move itself.
        let came = match self.card(GOTO).and_then(|card| card.refuses(&call.with)) {
            Some(why) => Err(why),
            None => go(phases, *at, name),
        };
        if came.is_ok()
            && let Some(to) = place(phases, name)
        {
            *at = to;
        }
        let failed = came.is_err();
        // (`unwrap_or_else(|why| why)`: the words, whichever side they are on.)
        Some(Step { call: call.clone(), allowed: None, failed, came_back: Some(came.unwrap_or_else(|why| why)) })
    }
}

/// Which phase a run is in, counted from 0, worked out from all its turns
/// (the ones before the newest notes too: shortening a run does not move
/// it). 0 for an engine with no phases.
pub fn now(phases: &[Phase], turns: &[Turn]) -> usize {
    let mut at = 0;
    // Whether the newest turn so far is the model's reply. Notes change
    // nothing about that: they only stand in for the turns before them.
    let mut replied = false;
    for turn in turns {
        match turn {
            Turn::Person { .. } => {
                if replied {
                    at = 0;
                }
                replied = false;
            }
            Turn::Model(answer) => replied = answer.calls.is_empty(),
            Turn::Tool(step) => {
                replied = false;
                if step.call.name == GOTO
                    && !step.failed
                    && let Some(to) = place(phases, step.call.with["name"].as_str().unwrap_or_default())
                {
                    at = to;
                }
            }
            Turn::Notes(_) => {}
        }
    }
    at
}

/// The place of the phase with this name, however its capitals are written.
pub fn place(phases: &[Phase], name: &str) -> Option<usize> {
    phases.iter().position(|phase| phase.name.eq_ignore_ascii_case(name.trim()))
}

/// What the model reads about its phases and the one it is in: every
/// phase on one line (the direction), the current one with its whole goal
/// (what to do now). Empty for an engine with no phases.
pub fn section(phases: &[Phase], at: usize) -> String {
    let Some(now) = phases.get(at) else { return String::new() };
    let mut lines = vec!["## Phases".to_string(), String::new(), "The plan:".to_string()];
    for (index, phase) in phases.iter().enumerate() {
        let first = phase.goal.lines().next().unwrap_or_default();
        lines.push(if index == at { format!("{}. **{}** ← now", index + 1, phase.name) } else { format!("{}. {} — {first}", index + 1, phase.name) });
    }
    lines.push(String::new());
    lines.push(format!("Now, {}:", now.name));
    lines.push(now.goal.clone());
    lines.push(String::new());
    let can_move = phases.len() > 1;
    if let Some(tools) = &now.tools {
        let mut names: Vec<&str> = tools.iter().map(String::as_str).collect();
        if can_move {
            names.push(GOTO);
        }
        lines.push(format!("Only these tools are yours in this phase: {}.", names.join(", ")));
    }
    let moving = format!("When it is done (or the work needs another phase), call {GOTO}: {{\"name\": \"...\"}}. What was done so far is in the history.");
    lines.push(match (can_move, now.response) {
        (true, Response::Call) => format!("In this phase every answer must call a tool. {moving}"),
        (true, Response::Reply) => format!("{moving} Reply when the whole work is done."),
        (false, _) => "Reply when the work is done.".to_string(),
    });
    lines.join("\n")
}

/// The card of `goto-phase`, while there is another phase to go to.
pub fn card(phases: &[Phase]) -> Option<Card> {
    if phases.len() < 2 {
        return None;
    }
    let about = format!("Moves the work to another of its phases, forward or back. The phases are: {}.", names(phases));
    Some(Card::of_text(GOTO, &about, &[Takes { name: "name", about: "The phase to go to", required: true }]))
}

/// What a call to `goto-phase` comes to, from phase `at`: the words the
/// model is told when it moved, or why it did not.
pub fn go(phases: &[Phase], at: usize, name: &str) -> Result<String, String> {
    let Some(to) = place(phases, name) else {
        return Err(format!("There is no phase named {}. The phases are: {}.", name.trim(), names(phases)));
    };
    if to == at {
        return Err(format!("You are already in {}.", phases[to].name));
    }
    let from = phases.get(at).map_or("", |phase| phase.name.as_str());
    Ok(format!("Left {from}. You are now in {}.", phases[to].name))
}

/// Every phase's name, in the file's order: `plan, build, prove`.
fn names(phases: &[Phase]) -> String {
    let names: Vec<&str> = phases.iter().map(|phase| phase.name.as_str()).collect();
    names.join(", ")
}

/// One `## phase: <name>` section as it is written in the file: the line
/// of its heading, what follows `## `, and each line under it with its
/// number.
pub(super) struct Written<'a> {
    line: usize,
    title: &'a str,
    under: Vec<(usize, &'a str)>,
}

/// Whether a line is a phase's heading: `## phase: plan`. A heading with
/// the name left out (`## phase:`, `## phase`) is one too, so the reader
/// can say what it lacks.
pub(super) fn heading(line: &str) -> Option<&str> {
    let title = line.strip_prefix("## ")?.trim();
    let word = title.get(..5)?;
    let rest = &title[5..];
    (word.eq_ignore_ascii_case("phase") && (rest.is_empty() || rest.starts_with(':'))).then_some(title)
}

/// Take the phase sections out of an engine file's settings (everything
/// above `## instructions`). Gives the settings with each line of a phase
/// section emptied, and the sections. A phase section runs from its
/// heading to the next `## ` heading.
///
/// The lines are emptied, not removed, so every line left keeps its number
/// and the outline's problems still name the right one. They are taken out
/// at all because a goal is prose, which an outline refuses inside a
/// section.
pub(super) fn cut(settings: &str) -> (String, Vec<Written<'_>>) {
    let mut left = String::new();
    let mut written: Vec<Written> = Vec::new();
    let mut inside = false;
    for (index, line) in settings.lines().enumerate() {
        if let Some(title) = heading(line) {
            written.push(Written { line: index + 1, title, under: Vec::new() });
            inside = true;
        } else if line.starts_with("## ") {
            inside = false;
        }
        // (`last_mut`: the section this line is under, the newest one.)
        match written.last_mut() {
            Some(section) if inside => {
                if section.line != index + 1 {
                    section.under.push((index + 1, line));
                }
            }
            _ => left.push_str(line),
        }
        left.push('\n');
    }
    (left, written)
}

/// The phases the sections say, in the file's order. Every mistake is
/// added to `problems`, naming `file` and its line. `tools` are the
/// engine's own (`## tools`), and `servers` the names of its MCP servers
/// (`## mcp`): a phase may offer only those tools, and tools of those servers.
pub(super) fn read(file: &str, written: &[Written], tools: &[String], servers: &[&str], problems: &mut Vec<String>) -> Vec<Phase> {
    let mut phases: Vec<Phase> = Vec::new();
    for section in written {
        let at = format!("{file}, line {}", section.line);
        // (`split_once(':')`: `phase: plan` is `phase` and ` plan`.)
        let name = section.title.split_once(':').map_or("", |(_, name)| name.trim());
        if name.is_empty() {
            problems.push(format!("{at}: a phase needs a name: `## phase: plan`"));
            continue;
        }
        if place(&phases, name).is_some() {
            problems.push(format!("{at}: `## phase: {name}` is here twice"));
            continue;
        }
        let mut phase = Phase { name: name.to_string(), tools: None, response: Response::Reply, goal: String::new() };
        let settings = settings_of(&section.under);
        let mut given: Vec<&str> = Vec::new();
        for (line, key, value) in &settings {
            let at = format!("{file}, line {line}");
            if given.contains(key) {
                problems.push(format!("{at}: `{key}` is here twice in `## phase: {name}`"));
                continue;
            }
            given.push(key);
            match *key {
                "tools" => phase.tools = Some(tools_of(value, tools, servers, &at, problems)),
                "response" => match *value {
                    "reply" => phase.response = Response::Reply,
                    "call" => phase.response = Response::Call,
                    other => problems.push(format!("{at}: `response` is `reply` or `call`, not `{other}`")),
                },
                other => problems.push(format!("{at}: `{other}` is not something a phase has ({SETTINGS})")),
            }
        }
        let goal: Vec<&str> = section.under[settings.len()..].iter().map(|(_, line)| *line).collect();
        phase.goal = goal.join("\n").trim().to_string();
        if phase.goal.is_empty() {
            problems.push(format!("{at}: `## phase: {name}` has no goal; say under it what the phase is for"));
        }
        phases.push(phase);
    }
    // A run ends with a reply, so some phase must allow one.
    if !phases.is_empty()
        && phases.iter().all(|phase| phase.response == Response::Call)
        && let Some(first) = written.first()
    {
        problems.push(format!("{file}, line {}: every phase has `response: call`, so the engine could never reply; leave it out of one phase", first.line));
    }
    phases
}

/// The settings a phase section starts with: its leading lines of the
/// shape `- key: value`, each with its number. The first line of any other
/// shape, a blank one too, ends them and starts the goal.
fn settings_of<'a>(under: &[(usize, &'a str)]) -> Vec<(usize, &'a str, &'a str)> {
    let mut settings = Vec::new();
    for (number, line) in under {
        let Some((key, value)) = line.strip_prefix("- ").and_then(|item| item.split_once(':')) else { break };
        // A key is one word; `- Do this: carefully` is a line of the goal.
        let key = key.trim();
        if key.is_empty() || !key.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '-' || letter == '_') {
            break;
        }
        settings.push((*number, key, value.trim()));
    }
    settings
}

/// The tools a `- tools:` line names, each of which must be one of the
/// engine's own, or a tool of one of its servers: `calc.add`, or `calc.*`
/// for all of them. Which tools a server has is not known when the file
/// is read (the server does not run yet), so only its name is checked.
fn tools_of(value: &str, engines: &[String], servers: &[&str], at: &str, problems: &mut Vec<String>) -> Vec<String> {
    let mut named = Vec::new();
    for tool in value.split(',').map(str::trim).filter(|tool| !tool.is_empty()) {
        if let Some((server, of_it)) = tool.split_once('.') {
            // One of the app's own tools, named directly (`app.rs`): which
            // tools the app has is the host's to know, as with a server's.
            if server == app::APP {
                if of_it.is_empty() {
                    problems.push(format!("{at}: `{tool}` names no tool; write `app.save-theme`"));
                } else if !named.iter().any(|have| have == tool) {
                    named.push(tool.to_string());
                }
                continue;
            }
            if !servers.contains(&server) {
                problems.push(format!("{at}: `{tool}` names no server of `## mcp`; a server's tool is written `server.tool`, or `server.*` for all of them"));
                continue;
            }
            if of_it.is_empty() {
                problems.push(format!("{at}: `{tool}` names no tool; write `{server}.add`, or `{server}.*` for all of them"));
                continue;
            }
            if !named.iter().any(|have| have == tool) {
                named.push(tool.to_string());
            }
        } else if !engines.iter().any(|own| own == tool) {
            problems.push(format!("{at}: `{tool}` is not in `## tools`; a phase offers only the engine's own tools"));
        } else if !named.iter().any(|have| have == tool) {
            named.push(tool.to_string());
        }
    }
    named
}

#[cfg(test)]
mod tests {
    use super::super::run::{Answer, Call, Step};
    use super::*;
    use serde_json::json;

    fn phases() -> Vec<Phase> {
        vec![
            Phase { name: "plan".into(), tools: Some(vec!["read".into(), "artifact".into()]), response: Response::Reply, goal: "Read what is there.\nWrite the plan.".into() },
            Phase { name: "build".into(), tools: None, response: Response::Call, goal: "Do the plan.".into() },
            Phase { name: "prove".into(), tools: Some(vec!["read".into()]), response: Response::Reply, goal: "Run the proof.".into() },
        ]
    }

    fn said(words: &str) -> Turn {
        Turn::Person { words: words.into() }
    }

    /// The model's answer with one call, and that call's step.
    fn called(name: &str, with: serde_json::Value, failed: bool) -> [Turn; 2] {
        let call = Call { id: "a".into(), name: name.into(), with };
        [Turn::Model(Answer { calls: vec![call.clone()], ..Answer::default() }), Turn::Tool(Step { call, allowed: None, came_back: Some("ok".into()), failed })]
    }

    fn went(to: &str) -> [Turn; 2] {
        called(GOTO, json!({ "name": to }), false)
    }

    fn replied() -> Turn {
        Turn::Model(Answer { words: "Done.".into(), ..Answer::default() })
    }

    #[test]
    fn a_run_starts_in_the_first_phase_and_goto_phase_moves_it_forward_or_back() {
        let phases = phases();
        assert_eq!(now(&phases, &[]), 0);
        let mut turns = vec![said("Go")];
        assert_eq!(now(&phases, &turns), 0);
        turns.extend(went("build"));
        assert_eq!(now(&phases, &turns), 1);
        turns.extend(went("Prove"));
        assert_eq!(now(&phases, &turns), 2, "a name is known whatever its capitals");
        turns.extend(went("plan"));
        assert_eq!(now(&phases, &turns), 0, "back is fine");
        // Another tool moves nothing, nor does a goto-phase that failed.
        turns.extend(called("read", json!({ "path": "a" }), false));
        turns.extend(called(GOTO, json!({ "name": "build" }), true));
        assert_eq!(now(&phases, &turns), 0);
    }

    #[test]
    fn the_person_speaking_after_a_reply_starts_at_the_first_phase_and_steering_does_not() {
        let phases = phases();
        let mut turns = vec![said("Go")];
        turns.extend(went("build"));
        // In the middle of work: the phase stays.
        turns.push(said("Use tabs"));
        assert_eq!(now(&phases, &turns), 1);
        turns.push(replied());
        assert_eq!(now(&phases, &turns), 1, "the reply itself moves nothing");
        turns.push(said("Now another thing"));
        assert_eq!(now(&phases, &turns), 0);
    }

    #[test]
    fn notes_between_a_reply_and_the_persons_words_change_nothing() {
        let phases = phases();
        let notes = || Turn::Notes(super::super::run::Notes { words: "n".into(), asked: String::new(), used: None });
        let mut turns = vec![said("Go")];
        turns.extend(went("build"));
        turns.push(notes());
        turns.push(said("Steer"));
        assert_eq!(now(&phases, &turns), 1, "shortened in the middle of work");
        turns.extend([replied(), notes(), said("New work")]);
        assert_eq!(now(&phases, &turns), 0, "shortened after the reply");
    }

    #[test]
    fn the_section_shows_the_plan_with_the_phase_the_run_is_in_written_out() {
        let phases = phases();
        let plan = section(&phases, 0);
        assert!(plan.starts_with("## Phases\n\nThe plan:\n1. **plan** ← now\n2. build — Do the plan.\n3. prove — Run the proof.\n\nNow, plan:\nRead what is there.\nWrite the plan.\n\n"), "{plan}");
        assert!(plan.contains("Only these tools are yours in this phase: read, artifact, goto-phase."), "{plan}");
        assert!(plan.ends_with("call goto-phase: {\"name\": \"...\"}. What was done so far is in the history. Reply when the whole work is done."), "{plan}");
        // A phase with all the tools names none; one that must call says so, and does not say to reply.
        let build = section(&phases, 1);
        assert!(!build.contains("Only these tools"), "{build}");
        assert!(build.contains("In this phase every answer must call a tool.") && !build.contains("Reply when"), "{build}");
        assert_eq!(section(&[], 0), "");
        let only = [Phase { name: "only".into(), tools: None, response: Response::Reply, goal: "Do it.".into() }];
        assert!(section(&only, 0).ends_with("Now, only:\nDo it.\n\nReply when the work is done."));
    }

    #[test]
    fn goto_phase_is_a_tool_only_while_there_is_another_phase() {
        let phases = phases();
        let card = card(&phases).unwrap();
        assert_eq!(card.name, "goto-phase");
        assert_eq!(card.about, "Moves the work to another of its phases, forward or back. The phases are: plan, build, prove.");
        assert_eq!(card.takes["required"], json!(["name"]));
        assert!(!card.asks);
        assert_eq!(super::card(&phases[..1]), None);
        assert_eq!(super::card(&[]), None);
    }

    #[test]
    fn going_says_where_the_run_is_now_or_why_it_did_not_move() {
        let phases = phases();
        assert_eq!(go(&phases, 0, "build"), Ok("Left plan. You are now in build.".to_string()));
        assert_eq!(go(&phases, 1, "build"), Err("You are already in build.".to_string()));
        assert_eq!(go(&phases, 0, "ship"), Err("There is no phase named ship. The phases are: plan, build, prove.".to_string()));
    }

    #[test]
    fn a_phase_offers_its_own_tools_and_always_goto_phase() {
        let phases = phases();
        assert!(phases[0].has("read") && phases[0].has(GOTO) && !phases[0].has("write"));
        assert!(phases[1].has("write"), "no tools named: all of them");
    }

    // The agent's part: what a run with phases asks of the model, and what
    // it makes of the model's calls.

    use super::super::{Engine, Heard, Request, Want, wire};

    const BUILDER: &str = "Plans a change, makes it, then proves it.\n\n## tools\n- read\n- write\n- shell\n\n\
        ## phase: plan\n- tools: read\nRead what is there.\n\n\
        ## phase: build\n- response: call\nDo the plan.\n\n\
        ## phase: prove\n- tools: read, shell\nRun the proof.\n\n\
        ## instructions\nYou are the builder.\n";

    /// The builder on an API. Its host offers the file tools and a shell
    /// that asks the person first.
    fn agent_on(api: &str) -> Agent {
        let mut cards = super::super::Toolbox::of_files().cards();
        cards.push(Card::of_text("shell", "Runs a command.", &[Takes { name: "command", about: "The command", required: true }]).asking());
        Agent::new(Engine::read("builder", BUILDER).unwrap(), &cards, wire::fixture::endpoint(api)).unwrap()
    }

    fn agent() -> Agent {
        agent_on("chat")
    }

    /// A chat reply's body: words, and calls as (name, values).
    fn reply(words: &str, calls: &[(&str, serde_json::Value)]) -> Heard {
        let calls: Vec<serde_json::Value> = calls.iter().map(|(name, with)| json!({ "id": "", "type": "function", "function": { "name": name, "arguments": with.to_string() } })).collect();
        let body = json!({ "choices": [{ "finish_reason": "stop", "message": { "content": words, "tool_calls": calls } }] });
        Heard::Replied { status: 200, body: body.to_string() }
    }

    fn goes(to: &str) -> Heard {
        reply("", &[(GOTO, json!({ "name": to }))])
    }

    fn heard(agent: &Agent, all: Vec<Heard>) -> Run {
        let mut run = Run::new("builder");
        for one in all {
            run = agent.hear(&run, one).unwrap();
        }
        run
    }

    fn asked(agent: &Agent, run: &Run) -> Request {
        match agent.want(run) {
            Want::Model(request) => request,
            other => panic!("the model is not asked: {other:?}"),
        }
    }

    /// The names of the tools a chat request offers.
    fn tools(request: &Request) -> Vec<&str> {
        request.body["tools"].as_array().unwrap().iter().map(|tool| tool["function"]["name"].as_str().unwrap()).collect()
    }

    fn system(request: &Request) -> &str {
        request.body["messages"][0]["content"].as_str().unwrap()
    }

    /// What came back for the newest step of a run, and whether it failed.
    fn last_step(run: &Run) -> (&str, bool) {
        let step = run.turns.iter().rev().find_map(|turn| if let Turn::Tool(step) = turn { Some(step) } else { None }).unwrap();
        (step.came_back.as_deref().unwrap_or("(not done yet)"), step.failed)
    }

    #[test]
    fn an_engine_with_phases_gets_goto_phase_and_one_with_a_single_phase_does_not() {
        let names: Vec<String> = agent().cards.into_iter().map(|card| card.name).collect();
        assert_eq!(names, ["read", "write", "shell", "goto-phase"]);
        let single = Engine::read("one", "Does it.\n\n## tools\n- read\n\n## phase: only\nDo it.\n\n## instructions\nYou do it.\n").unwrap();
        let agent = Agent::new(single, &super::super::Toolbox::of_files().cards(), wire::fixture::endpoint("chat")).unwrap();
        assert_eq!(agent.cards.len(), 1);
        let run = heard(&agent, vec![Heard::Said("Go".into()), goes("only")]);
        assert_eq!(last_step(&run), ("There is no tool named goto-phase. The tools are: read.", true));
    }

    #[test]
    fn a_run_starts_in_the_first_phase_with_that_phases_goal_and_tools() {
        let agent = agent();
        let run = heard(&agent, vec![Heard::Said("Add a file".into())]);
        let request = asked(&agent, &run);
        assert_eq!(agent.phase(&run).map(|phase| phase.name.as_str()), Some("plan"));
        assert_eq!(tools(&request), ["read", "goto-phase"]);
        assert!(system(&request).starts_with("You are the builder.\n\n## Phases\n\nThe plan:\n1. **plan** ← now\n"), "{}", system(&request));
        assert!(system(&request).contains("Now, plan:\nRead what is there."));
        assert!(request.body.get("tool_choice").is_none(), "plan may reply");
        assert_eq!(request.body["messages"][1]["content"], "Add a file");
    }

    #[test]
    fn goto_phase_is_answered_without_a_host_and_moves_the_run_forward_or_back() {
        let agent = agent();
        let run = heard(&agent, vec![Heard::Said("Add a file".into()), goes("build")]);
        assert_eq!(last_step(&run), ("Left plan. You are now in build.", false));
        // No host does it: the model is asked next, with the new phase.
        let request = asked(&agent, &run);
        assert_eq!(tools(&request), ["read", "write", "shell", "goto-phase"]);
        assert!(system(&request).contains("2. **build** ← now"));
        assert_eq!(request.body["messages"][3], json!({ "role": "tool", "tool_call_id": "call-1", "content": "Left plan. You are now in build." }));
        // And back.
        let run = agent.hear(&run, goes("plan")).unwrap();
        assert_eq!(last_step(&run), ("Left build. You are now in plan.", false));
        assert_eq!(tools(&asked(&agent, &run)), ["read", "goto-phase"]);
    }

    #[test]
    fn a_goto_phase_that_cannot_be_done_is_a_failed_step_and_the_run_stays() {
        let agent = agent();
        let run = heard(&agent, vec![Heard::Said("Go".into()), goes("ship")]);
        assert_eq!(last_step(&run), ("There is no phase named ship. The phases are: plan, build, prove.", true));
        let run = agent.hear(&run, goes("plan")).unwrap();
        assert_eq!(last_step(&run), ("You are already in plan.", true));
        let run = agent.hear(&run, reply("", &[(GOTO, json!({}))])).unwrap();
        assert_eq!(last_step(&run), ("goto-phase: it needs name.", true));
        assert_eq!(agent.phase(&run).unwrap().name, "plan");
        assert_eq!(asked(&agent, &run).body["messages"][3]["content"], "Failed: There is no phase named ship. The phases are: plan, build, prove.");
    }

    #[test]
    fn a_tool_outside_the_phase_is_refused_naming_the_phases_tools() {
        let agent = agent();
        let run = heard(&agent, vec![Heard::Said("Go".into()), reply("", &[("write", json!({ "path": "a.txt", "text": "a" }))])]);
        assert_eq!(last_step(&run), ("write is not a tool of the plan phase. Its tools are: read, goto-phase.", true));
        // The model reads why, and is asked again: nothing waits for a host.
        assert!(matches!(agent.want(&run), Want::Model(_)));
        // A tool there is none of at all is named among this phase's only.
        let run = agent.hear(&run, reply("", &[("fly", json!({}))])).unwrap();
        assert_eq!(last_step(&run), ("There is no tool named fly. The tools are: read, goto-phase.", true));
        // The same tool, in a phase that has it, waits to be done.
        let run = heard(&agent, vec![Heard::Said("Go".into()), goes("build"), reply("", &[("write", json!({ "path": "a.txt", "text": "a" }))])]);
        assert!(matches!(agent.want(&run), Want::Tool(call) if call.name == "write"));
    }

    #[test]
    fn a_call_after_goto_phase_in_the_same_answer_is_judged_in_the_phase_gone_to() {
        let agent = agent();
        let both = [(GOTO, json!({ "name": "build" })), ("write", json!({ "path": "a.txt", "text": "a" }))];
        let run = heard(&agent, vec![Heard::Said("Go".into()), reply("", &both)]);
        assert!(matches!(agent.want(&run), Want::Tool(call) if call.name == "write"), "{:?}", agent.want(&run));
        // The other way round, the write comes first and is still plan's.
        let both = [("write", json!({ "path": "a.txt", "text": "a" })), (GOTO, json!({ "name": "build" }))];
        let run = heard(&agent, vec![Heard::Said("Go".into()), reply("", &both)]);
        let Turn::Tool(first) = &run.turns[2] else { panic!() };
        assert!(first.failed && first.came_back.as_deref().unwrap().starts_with("write is not a tool of the plan phase."));
        assert_eq!(agent.phase(&run).unwrap().name, "build");
    }

    #[test]
    fn a_call_only_phase_asks_each_api_to_require_a_tool() {
        for (api, wanted) in [("chat", json!("required")), ("responses", json!("required")), ("messages", json!({ "type": "any" })), ("command", serde_json::Value::Null)] {
            let agent = agent_on(api);
            // (The run is made by hand: only chat's replies are scripted here.)
            let mut run = Run::new("builder");
            run.turns.push(said("Go"));
            run.turns.extend(went("build"));
            let request = asked(&agent, &run);
            assert_eq!(request.body["tool_choice"], wanted, "{api}");
            // In a phase that may reply, nothing is required.
            run.turns.extend(went("prove"));
            assert!(asked(&agent, &run).body.get("tool_choice").is_none(), "{api}");
        }
    }

    #[test]
    fn the_question_for_notes_requires_no_call_even_in_a_call_only_phase() {
        let agent = agent();
        let run = heard(&agent, vec![Heard::Said("Go".into()), goes("build"), Heard::Shorten]);
        let request = asked(&agent, &run);
        let last = request.body["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap();
        assert!(last.starts_with("This conversation has grown long"), "{last}");
        assert!(request.body.get("tool_choice").is_none());
        // The words before the question are the same as in every other
        // request of this phase, so a server that kept them reads only the question.
        assert!(system(&request).contains("2. **build** ← now"));
    }

    #[test]
    fn a_shortened_run_keeps_its_phase() {
        let agent = agent();
        let run = heard(&agent, vec![Heard::Said("Go".into()), goes("build"), Heard::Shorten, reply("I was building.", &[])]);
        assert!(matches!(run.turns.last(), Some(Turn::Notes(_))));
        // The model is sent its notes, not the goto-phase before them, and
        // is still in build.
        let run = agent.hear(&run, Heard::Said("Go on".into())).unwrap();
        let request = asked(&agent, &run);
        assert_eq!(request.body["messages"].as_array().unwrap().len(), 3);
        assert!(system(&request).contains("2. **build** ← now"));
        assert_eq!(request.body["tool_choice"], "required");
    }

    #[test]
    fn new_work_after_a_reply_starts_at_the_first_phase_again() {
        let agent = agent();
        let run = heard(&agent, vec![Heard::Said("Go".into()), goes("prove"), reply("It is proven.", &[]), Heard::Said("Now another".into())]);
        assert_eq!(agent.phase(&run).unwrap().name, "plan");
        assert_eq!(tools(&asked(&agent, &run)), ["read", "goto-phase"]);
    }
}
