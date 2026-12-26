//! tools.rs: what those who work on a mission can call. Who calls, and in which mission, is the name of its engine
//! (`shop.lead-1`): so nobody can speak for another, and one sees and moves only those it made itself.
//!
//! ```text
//! agent.make look say stop     a super agent, a lead       its own children only
//! mission.read write wait      the super agent             never the person's words, never a tick
//! pad.write tick               a lead                      its steps, ticked by their proof
//! health.look                  both                        facts, by the code: no model is asked
//! status(…)                    leads and workers           its maker hears it; the work goes on
//! ask(…)                       super agent, leads          the person is asked
//! ```
//!
//! None of them does the work: each changes the record, and `run.rs` sees to what follows. So a call comes back at
//! once, and what was asked for is kept before anything of it is begun.

use std::collections::BTreeSet;
use std::sync::Arc;

use engine::format::block;
use engine::inference::Asked;
use engine::tool::Does;
use engine::{Artifact, EngineSpec, Error, Made, Part, Said, Store, Tool, Toolbox};

use super::letters::{About, CODE};
use super::list::{self, Mark, Size, one_line};
use super::paper::{self, PARTS, merged};
use super::shown::{is_proof, shown};
use super::{Agent, LEADS, Mission, Question, Stands, State, Status, change, cycle, mission, now};
use crate::desk::{Desk, Work, copy_of};
use crate::folder::{Home, Runs};
use crate::quest::watch::{calls, short};
use crate::roles::{roles, worker};
use crate::Choices;

/// The groups of calls that only a mission has. Whoever has none answers them so.
pub const GROUPS: [&str; 6] = ["agent", "mission", "pad", "health", "status", "ask"];

/// What the tools need of the app beside the desk. None in a plain toolbox: there they are only listed.
#[derive(Clone)]
pub(super) struct Behind {
    pub files: Arc<dyn Store>,
    /// The toolbox the roles are given their calls of.
    pub toolbox: Toolbox,
    pub choices: Arc<dyn Fn() -> Choices + Send + Sync>,
}

/// One who calls.
#[derive(Clone)]
struct Me {
    behind: Option<Behind>,
    mission: String,
    name: String,
    home: Home,
}

/// For the toolbox: each of the groups, made for whoever has it.
pub(super) fn made(desk: &Desk, behind: Option<Behind>) -> Vec<Made> {
    let one = |name: &str, make: fn(&Me) -> Part| {
        let (desk, behind) = (desk.clone(), behind.clone());
        Made { name: name.into(), make: Arc::new(move |spec: &EngineSpec| make(&Me::of(&desk, &behind, spec))) }
    };
    vec![one("agent", agent), one("mission", papers), one("pad", pad), one("health", health), one("status", status), one("ask", ask)]
}

/// The same for an app that only shows who can call what.
pub(crate) fn listed(desk: &Desk) -> Vec<Made> {
    made(desk, None)
}

type Came = Result<String, String>;

impl Me {
    fn of(desk: &Desk, behind: &Option<Behind>, spec: &EngineSpec) -> Me {
        let (mission, name) = spec.name.split_once('.').unwrap_or(("", &spec.name));
        Me { behind: behind.clone(), mission: mission.into(), name: name.into(), home: Home::of(desk, spec) }
    }

    fn behind(&self) -> Result<&Behind, String> {
        self.behind.as_ref().filter(|_| !self.mission.is_empty()).ok_or_else(|| "this belongs to a mission, and you work on none".to_string())
    }

    fn record(&self) -> Result<Mission, String> {
        mission(&self.behind()?.files, &self.mission).map_err(told)
    }

    fn change<T>(&self, rule: impl FnOnce(&mut Mission) -> Result<T, String>) -> Result<T, String> {
        change(&self.behind()?.files, &self.mission, rule).map_err(told)
    }

    /// One it made itself, and no other.
    fn mine<'a>(&'a self, mission: &'a Mission, name: &str) -> Result<&'a Agent, String> {
        let there = || mission.made_by(&self.name).map(|agent| agent.name.as_str()).collect::<Vec<_>>().join(", ");
        mission.made_by(&self.name).find(|agent| agent.name == name).ok_or_else(|| format!("{name}: you made nobody of that name. You made: {}", if there().is_empty() { "nobody yet".to_string() } else { there() }))
    }

    /// A tool whose work is done in the record.
    fn tool(&self, name: &str, about: &str, args: &[&str], does: Does, work: impl Fn(&Me, Vec<String>) -> Came + Send + Sync + 'static) -> Part {
        let (me, most) = (self.clone(), args.len());
        Part::Tool(Tool::new(name, about, args, Arc::new(move |input| {
            let came = given(input, most).and_then(|given| work(&me, given)).map(Said::from);
            Box::pin(async move { came })
        })).that(does))
    }

    /// One that also asks the machine.
    fn tool_that_waits(&self, name: &str, about: &str, args: &[&str], does: Does, work: impl Fn(Me, Vec<String>) -> Asked<'static, Came> + Send + Sync + 'static) -> Part {
        let (me, most) = (self.clone(), args.len());
        Part::Tool(Tool::new(name, about, args, Arc::new(move |input| {
            let came = given(input, most).map(|given| work(me.clone(), given));
            Box::pin(async move { came?.await.map(Said::from) })
        })).that(does))
    }
}

fn told(problem: Error) -> String {
    match problem {
        Error::File { message, .. } => message,
        other => other.to_string(),
    }
}

/// The values of a call, as many as there are arguments; what was left out is empty.
fn given(input: &str, most: usize) -> Result<Vec<String>, String> {
    let mut given: Vec<String> = match most {
        0 | 1 => vec![block::parts(input, 1).ok().and_then(|parts| Some(parts.first()?.text.trim().to_string())).unwrap_or_default()],
        most => block::parts(input, most).map_err(|problem| problem.to_string())?.into_iter().map(|part| part.text.trim().to_string()).collect(),
    };
    given.resize(most.max(1), String::new());
    Ok(given)
}

fn artifact(name: &str, description: &str, parts: Vec<Part>) -> Part {
    Part::Artifact(Artifact { name: name.into(), description: description.into(), parts, context: None })
}

// ── agent.* ──────────────────────────────────────────────────────────────

const MAKE: &str = "Makes a sub agent and comes back at once: it works by itself and calls you back once, when it is done or stuck. `goal`: what is to be there, whole, for it knows nothing of what was said to you. `item`: the number of the idea or step it makes, whose \"seen when\" is then its proof. `role`: lead for a feature, worker for a step. `every`: it says how it stands after so many model calls (5 at least; else 15). A name that is there already goes on with the new goal.";

fn agent(me: &Me) -> Part {
    let parts = vec![
        me.tool_that_waits("make", MAKE, &["name", "goal", "role", "item?: number", "model?", "every?: number"], Does::Changes, |me, given| Box::pin(async move { me.make(&given).await })),
        me.tool("look", "Those you made, a line each; with a name, that one: what it does, its last status, its last calls, its use and the files it changed.", &["name?"], Does::Looks, |me, given| me.look(&given[0])),
        me.tool("say", "Tells one you made something, now: a suggestion, or another direction. It hears it at its next step. `now` as yes: the call it is in is ended first. One that has called back goes on with it. `model`: another one that it asks from its next turn on, in the same chat: for one whose model gives no answer.", &["name", "words", "now?: yes | no", "model?"], Does::Changes, |me, given| me.say(&given)),
        me.tool("stop", "Ends one you made, with all it made and all they run. Its copy of the folder stays.", &["name", "why"], Does::Changes, |me, given| me.stop(&given)),
    ];
    artifact("agent", "Sub agents of your own: make them, look at them, direct them, end them.", parts)
}

impl Me {
    async fn make(&self, given: &[String]) -> Came {
        let [name, goal, role, item, model, every] = given else { return Err("make(name, goal, role)".into()) };
        let behind = self.behind()?;
        let record = self.record()?;
        crate::checked(name).map_err(|_| format!("{name:?}: a name has letters, digits and - only"))?;
        if name.len() > 15 || [LEADS, "code"].contains(&name.as_str()) {
            return Err(format!("{name}: take another name, of at most 15 letters"));
        }
        if goal.trim().is_empty() {
            return Err("say in its goal what is to be there".into());
        }
        if let Some(known) = record.crew.iter().find(|agent| agent.name == *name) {
            if known.parent != self.name {
                return Err(format!("{name}: somebody else here has this name; take another"));
            }
            if !known.stands.is_over() {
                return Err(format!("{name} is {}: direct it with agent.say, or end it first", known.stands.word()));
            }
        }
        if let Some(path) = outside(goal, &self.home.folder()) {
            return Err(format!("{path}: a goal names no place on the disk. Whoever works is in the folder already: name files by their path in it"));
        }
        let role = if role.is_empty() { "worker" } else { role };
        self.is_in_vain(&record)?;
        self.may_be(behind, &record, role, model)?;
        self.has_room(behind).await?;
        let item: Option<usize> = number(item, "item")?;
        let every: Option<u32> = number(every, "every")?.map(|every: usize| (every as u32).max(5));
        let is_apart = self.is_apart(behind, role)?;
        let choices = (behind.choices)();
        let asks = if model.is_empty() { choices.choose(worker(&behind.files, name, role, &[]).map_err(told)?.model.as_deref(), None).name } else { model.clone() };
        self.change(|mission| {
            if mission.is_stopped() {
                return Err("the person has stopped the mission".into());
            }
            let who = name.clone();
            if let Some(n) = item {
                let list = mission.list_of_mut(&self.name).ok_or("you have no list")?;
                let found = list.iter().find(|known| known.n == n).ok_or_else(|| format!("{n}: no item of your list has this number"))?;
                is_proof(&found.when).map_err(|why| format!("{n}: its \"seen when\": {why}"))?;
                if let Some(need) = found.needs.iter().find(|need| !list.iter().any(|item| item.n == **need && item.mark == Mark::Made)) {
                    return Err(format!("{n} needs {need}, which is not made yet"));
                }
                let found = list.iter_mut().find(|known| known.n == n).expect("it was found just now");
                (found.mark, found.who) = (Mark::AtWork, who.clone());
            }
            // (Its chat goes on under its name: what was done in it on this computer stays there.)
            if let Ok(known) = mission.agent_mut(&who) {
                known.knows_who_worked(&behind.files, &choices)?;
            }
            if mission.agent(&who).is_ok_and(|known| known.was_here) && !choices.is_here(&asks) {
                return Err(format!("what {who} did was done on this computer, and {asks} is not on it: take another name for this one"));
            }
            let before = mission.crew.iter().position(|agent| agent.name == who).map(|at| mission.crew.remove(at));
            let kept = before.unwrap_or_default();
            // (Its chat, its calls and what it took go on; the goal, the status and the steps are of now.)
            mission.crew.push(Agent { name: who, role: role.into(), model: model.clone(), parent: self.name.clone(), goal: goal.trim().into(), item, every, began: now(), calls: kept.calls, used: kept.used, asks: kept.asks, was_here: kept.was_here, had: kept.had, is_apart, ..Agent::default() });
            mission.told = None;
            Ok(())
        })?;
        Ok(format!("{name} is made and begins. It calls you back once; go on with something else, or end your turn: you are woken then."))
    }

    /// So many came back and nothing was shown: no other is made until something is, or the person said something.
    fn is_in_vain(&self, record: &Mission) -> Result<(), String> {
        let (count, by) = (record.agent(&self.name)?.in_vain, cycle::managing(&self.behind()?.files));
        if count as usize >= 2 * by.same { Err(engine::cycle::fill(&by.in_vain, &[("{count}", &count.to_string())])) } else { Ok(()) }
    }

    /// A child has at most what its maker may hand on: the calls the person began the mission with, without those the
    /// maker's own file takes away; and a model that its file lets it use.
    fn may_be(&self, behind: &Behind, record: &Mission, role: &str, model: &str) -> Result<(), String> {
        let every = roles(&behind.files, &behind.toolbox);
        let names = || every.iter().map(|role| role.name.as_str()).filter(|name| *name != LEADS).collect::<Vec<_>>().join(", ");
        let found = every.iter().find(|known| known.name == role && role != LEADS).ok_or_else(|| format!("{role}: there is no such role. There are: {}", names()))?;
        if let Some(why) = &found.missing {
            return Err(format!("{role} cannot work here: {why}"));
        }
        let mine = self.role(behind, record)?;
        let may: BTreeSet<&String> = record.calls.iter().filter(|call| !mine.without.iter().any(|gone| engine::tool::means(gone, call))).collect();
        let more: Vec<&str> = found.calls.iter().filter(|call| !may.contains(call)).map(String::as_str).collect();
        if !more.is_empty() {
            return Err(format!("{role} would have more than you may give: {}", more.join(", ")));
        }
        self.may_give(behind, &mine, model)
    }

    /// What its own file says of whoever calls.
    fn role(&self, behind: &Behind, record: &Mission) -> Result<EngineSpec, String> {
        worker(&behind.files, &self.name, &record.agent(&self.name)?.role, &[]).map_err(told)
    }

    /// A model that the file of whoever calls lets it use, of those the person lets it; none named is its role's.
    fn may_give(&self, behind: &Behind, mine: &EngineSpec, model: &str) -> Result<(), String> {
        let choices = (behind.choices)().within(&mine.may_use);
        if model.is_empty() || choices.to_pick().contains(&model) {
            return Ok(());
        }
        let there = choices.to_pick();
        Err(format!("{model}: this is no model you may give. {}", if there.is_empty() { "Leave it out: its role has one".into() } else { format!("You may give: {}", there.join(", ")) }))
    }

    /// Whoever writes and makes nobody has a copy of its own; a lead works in the folder, where all is joined.
    fn is_apart(&self, behind: &Behind, role: &str) -> Result<bool, String> {
        let every = roles(&behind.files, &behind.toolbox);
        let has = |call: &str| every.iter().any(|known| known.name == role && known.calls.iter().any(|one| one == call));
        Ok((has("files.write") || has("terminal.run")) && !has("agent.make"))
    }

    async fn has_room(&self, behind: &Behind) -> Result<(), String> {
        let least = u64::from(cycle::managing(&behind.files).keep_free);
        match self.room().await {
            Some((_, free)) if free < least * 1024 * 1024 => Err(format!("the disk has {} GB left, and {least} are kept free: nobody new is made. End your turn with what there is, or ask the person", free / 1024 / 1024)),
            _ => Ok(()),
        }
    }

    /// How much is in the folder, and free on its disk, in KB; none where the machine does not say.
    async fn room(&self) -> Option<(u64, u64)> {
        let said = self.home.ask(Work::Room { folder: self.home.folder() }).await.ok()?.words;
        let mut numbers = said.split_whitespace().filter_map(|word| word.parse::<u64>().ok());
        Some((numbers.next()?, numbers.next()?))
    }

    fn look(&self, name: &str) -> Came {
        let record = self.record()?;
        if !name.is_empty() {
            return self.near(&record, self.mine(&record, name)?);
        }
        let lines: Vec<String> = record.made_by(&self.name).map(line_of).collect();
        Ok(if lines.is_empty() { "you made nobody yet".into() } else { lines.join("\n") })
    }

    fn near(&self, record: &Mission, agent: &Agent) -> Came {
        let messages = self.behind()?.files.messages(&record.chat(&agent.name)).map_err(told)?;
        let made = calls(&messages);
        let last: String = made[made.len().saturating_sub(5)..].iter().map(|call| format!("\n  {}", short(&call.brief(), 200))).collect();
        let status = agent.status.as_ref().map_or(String::new(), |status| format!("\nIts last status, {}:\n{}", super::short_time(&status.at), status.words()));
        let pad = if agent.pad.is_empty() { String::new() } else { format!("\nIts steps:\n{}", list::write(&agent.pad)) };
        let used = format!("\nUse: {} calls, {} tokens read ({} from the cache), {} written, {} s", agent.calls, agent.used.read, agent.used.cached, agent.used.wrote, agent.used.seconds);
        let changed = if agent.changed.is_empty() { String::new() } else { format!("\nChanged: {}", agent.changed.join(", ")) };
        Ok(format!("{}{status}{pad}\nLast calls:{}{used}{changed}", line_of(agent), if last.is_empty() { " none yet".into() } else { last }))
    }

    fn say(&self, given: &[String]) -> Came {
        let [name, words, at_once, model] = given else { return Err("say(name, words)".into()) };
        if words.is_empty() {
            return Err("say what it is to hear".into());
        }
        if let Some(path) = outside(words, &self.home.folder()) {
            return Err(format!("{path}: this is a place on the disk outside its folder"));
        }
        let is_now = at_once == "yes" || at_once == "true";
        let mine = self.role(self.behind()?, &self.record()?)?;
        self.may_give(self.behind()?, &mine, model)?;
        let (choices, files) = ((self.behind()?.choices)(), &self.behind()?.files);
        self.change(|mission| {
            if self.mine(mission, name)?.stands.is_over() {
                self.is_in_vain(mission)?;
            }
            mission.writes(name, &self.name, About::Says, words);
            goes_on_with(mission, name);
            if !model.is_empty() {
                mission.agent_mut(name)?.knows_who_worked(files, &choices)?;
                if mission.agent(name)?.was_here && !choices.is_here(model) {
                    return Err(format!("{model} is not on this computer, and what {name} did was done here: it goes to no other computer. Make another for it, by another name, and tell it only what it has to know"));
                }
                mission.agent_mut(name)?.model = model.clone();
            }
            if is_now {
                mission.agent_mut(name)?.first = AT_ONCE.into();
            }
            Ok(())
        })?;
        let asks = if model.is_empty() { String::new() } else { format!(", and asks {model} from its next turn on") };
        Ok(format!("{name} hears it {}{asks}", if is_now { "now: what it was doing is ended" } else { "at its next step" }))
    }

    fn stop(&self, given: &[String]) -> Came {
        let [name, why] = given else { return Err("stop(name, why)".into()) };
        self.change(|mission| {
            self.mine(mission, name)?;
            ends(mission, name, why);
            Ok(())
        })?;
        Ok(format!("{name} is ended, with all it made and all they run"))
    }
}

/// Words that say one is to be let go of at once, and go on with its letters.
pub(super) const AT_ONCE: &str = "\u{1}at once";

/// One that has called back, or rests, works again: something was said to it.
pub(super) fn goes_on_with(mission: &mut Mission, name: &str) {
    let Ok(agent) = mission.agent_mut(name) else { return };
    if agent.stands.is_over() {
        (agent.ended, agent.back, agent.silent) = (None, 0, 0);
    }
    agent.stands = Stands::AtWork;
    let (parent, item) = (agent.parent.clone(), agent.item);
    if let Some(item) = item.and_then(|n| mission.list_of_mut(&parent)?.iter_mut().find(|item| item.n == n)) {
        item.mark = Mark::AtWork;
    }
}

/// Ends one and all under it. Who made it asked for that, so it is called back by nobody.
pub(super) fn ends(mission: &mut Mission, name: &str, why: &str) {
    for name in mission.with_all_under(name) {
        let Ok(agent) = mission.agent_mut(&name) else { continue };
        if agent.stands.is_over() {
            continue;
        }
        // (Nor is a status awaited of it: who ended it knows how it stands.)
        (agent.stands, agent.ended, agent.came, agent.was_asked) = (Stands::Stopped, Some(now()), one_line(why), 0);
        let (parent, item) = (agent.parent.clone(), agent.item);
        mission.takes_back(&name);
        mission.asked.iter_mut().filter(|question| question.from == name && question.is_open()).for_each(|question| question.answer = Some(super::NO_LONGER.into()));
        if let Some(item) = item.and_then(|n| mission.list_of_mut(&parent)?.iter_mut().find(|item| item.n == n && item.mark == Mark::AtWork)) {
            item.mark = Mark::Open;
        }
    }
}

fn line_of(agent: &Agent) -> String {
    let item = agent.item.map_or(String::new(), |n| format!(", item {n}"));
    let pad = list::progress(&agent.pad).map_or(String::new(), |percent| format!(", {percent}% of its steps"));
    let came = if agent.came.is_empty() { String::new() } else { format!(": {}", short(&agent.came, 200)) };
    let asks = if agent.asks.is_empty() { String::new() } else { format!(", asks {}", agent.asks) };
    format!("- {} ({}{item}): {}{asks}, {} calls{pad}{came}", agent.name, agent.role, agent.stands.word(), agent.calls)
}

/// The first path of the disk in these words that is not in this folder. (An address on this machine is none, nor is `/` or `/menu`: what a server
/// answers under.)
fn outside<'a>(words: &'a str, folder: &str) -> Option<&'a str> {
    const ROOTS: [&str; 14] = ["/Users/", "/home/", "/tmp/", "/private/", "/var/", "/etc/", "/usr/", "/opt/", "/System/", "/Library/", "/Applications/", "/Volumes/", "/root/", "~/"];
    let is_end = |letter: char| letter.is_whitespace() || "\"'`(),;<>".contains(letter);
    words.split(is_end).find(|word| ROOTS.iter().any(|root| word.starts_with(root)) && !(word.starts_with(folder) && !word.contains("..")))
}

fn number<T: std::str::FromStr>(words: &str, what: &str) -> Result<Option<T>, String> {
    if words.is_empty() {
        return Ok(None);
    }
    // (`3.` and `3.0`: a model writes a number as it likes.)
    let digits = words.split('.').next().unwrap_or(words).trim();
    digits.parse().map(Some).map_err(|_| format!("{what}: {words:?} is no number"))
}

// ── mission.* ────────────────────────────────────────────────────────────

fn papers(me: &Me) -> Part {
    let ideas = "Writes one part of the mission: goal (what is there when it is reached), way (how you understand it), ideas (what is to be made, each by its number in the form of the list: `- [.] 1. what: from \"the person's words\"`, set in under it `- seen when: says(python3 test.py): OK`, `- size: small, about 12 calls`, `- needs: 2`), seen (a line on what a tool showed), next (what comes next, and why). Ideas you do not name stay. The person's words and the ticks are not yours to write.";
    let wait = "Says that nothing goes on without the person. question: what you need of them stands in ask already. nothing-left: all they asked for is made and seen; `words`: up to three proposals of what could come next, a line each.";
    let parts = vec![
        me.tool("read", "The mission as it is now: goal, the person's words, ideas with their state, what was seen, what waits; and who works.", &[], Does::Looks, |me, _| me.reads()),
        me.tool("write", ideas, &[&format!("part: {PARTS}"), "text"], Does::Changes, |me, given| {
            is_whole(&given[0], &given[1])?;
            me.change(|mission| mission.paper.writes(&given[0], &given[1]))?;
            Ok(format!("{} is written", given[0]))
        }),
        me.tool("wait", wait, &["why: question | nothing-left", "words?"], Does::Changes, |me, given| me.waits(&given)),
        me.tool("opens", "Says by which command what is made is started, for the person's button: a server listens on $PORT.", &["command"], Does::Changes, |me, given| {
            me.change(|mission| Ok(mission.opens = given[0].clone()))?;
            Ok("kept".into())
        }),
    ];
    artifact("mission", "What you work for, kept over every session.", parts)
}

/// A "seen when" that is meant for the code and written wrong is said now, not once the work is done.
fn is_whole(part: &str, text: &str) -> Result<(), String> {
    if part != "ideas" {
        return Ok(());
    }
    list::read(text).iter().try_for_each(|item| is_proof(&item.when).map(|_| ()).map_err(|why| format!("{}: its \"seen when\": {why}", item.n)))
}

impl Me {
    fn reads(&self) -> Came {
        let record = self.record()?;
        let crew: Vec<String> = record.made_by(&self.name).map(line_of).collect();
        let progress = record.progress().map_or(String::new(), |percent| format!("\n\n{percent}% of the ideas is made and seen, weighed by size."));
        Ok(format!("{}{progress}\n\nThose you made:\n{}", record.paper.write(), if crew.is_empty() { "nobody yet".into() } else { crew.join("\n") }))
    }

    fn waits(&self, given: &[String]) -> Came {
        let is_left = given[0] == "nothing-left";
        // (What is told once is kept, so it is no refusal of the change.)
        let ready = self.change(|mission| {
            if mission.awaits(&self.name) {
                return Err("somebody you made is still at work: end your turn, and you are woken when they call back".into());
            }
            if !is_left {
                if mission.open_questions().next().is_none() {
                    return Err("nothing is asked of the person yet: call ask(question, answers) first".into());
                }
                if let Some(ready) = mission.paper.ideas.iter().find(|idea| idea.is_ready(&mission.paper.ideas)).filter(|_| mission.told.is_none()) {
                    let n = ready.n;
                    mission.told = Some("waits".into());
                    return Ok(Some(n));
                }
                mission.state = State::Waits("a question".into());
                return Ok(None);
            }
            if let Some(open) = mission.paper.ideas.iter().find(|idea| matches!(idea.mark, Mark::Open | Mark::AtWork)) {
                return Err(format!("{}. {} is not made yet. Begin it, or, where it is of no use any more, say why under way and mark it [!]", open.n, open.what));
            }
            mission.proposes = given[1].lines().map(|line| line.trim().trim_start_matches(['-', '*', ' ']).to_string()).filter(|line| !line.is_empty()).take(3).collect();
            mission.state = State::Waits("nothing left".into());
            Ok(None)
        })?;
        if let Some(n) = ready {
            return Err(format!("{n} is open and needs nothing of the others: begin it, if it does not need the answer. If it does, call this again"));
        }
        Ok("The mission rests now, until the person says something. End your turn: say in a few words what is there and how they see it.".into())
    }
}

// ── pad.* ────────────────────────────────────────────────────────────────

fn pad(me: &Me) -> Part {
    let write = "Writes your steps, or changes some by their number: `- [.] 1. what`, set in under it `- seen when: says(python3 test.py): OK`, `- size: small, about 8 calls`, `- needs: 2`. Those you do not name stay; a step you leave out of the plan you mark [!] and say why in `next:`.";
    let parts = vec![
        me.tool("write", write, &["steps"], Does::Tidies, |me, given| {
            // (Between quotes, a model writes a new line as it stands in code.)
            let steps = if given[0].contains('\n') { given[0].clone() } else { given[0].replace("\\n", "\n") };
            is_whole("ideas", &steps)?;
            me.change(|mission| merged(&mut mission.agent_mut(&me.name)?.pad, &steps))?;
            me.reads_pad()
        }),
        me.tool_that_waits("tick", "Says that you made this step yourself: its \"seen when\" is looked at by the code, and ticks it.", &["step: number"], Does::Changes, |me, given| Box::pin(async move { me.ticks(&given[0]).await })),
    ];
    let here = me.clone();
    let context = Arc::new(move || here.reads_pad().unwrap_or_default());
    Part::Artifact(Artifact { name: "pad".into(), description: "Your steps, each with what shows it.".into(), parts, context: Some(context) })
}

impl Me {
    fn reads_pad(&self) -> Came {
        let record = self.record()?;
        let pad = &record.agent(&self.name)?.pad;
        let progress = list::progress(pad).map_or(String::new(), |percent| format!("\n{percent}% is made and seen, weighed by size."));
        Ok(if pad.is_empty() { "No step yet.".into() } else { format!("{}{progress}", list::write(pad)) })
    }

    async fn ticks(&self, step: &str) -> Came {
        let n = number(step, "step")?.ok_or("say which step, by its number")?;
        let record = self.record()?;
        let agent = record.agent(&self.name)?;
        let item = agent.pad.iter().find(|item| item.n == n).ok_or_else(|| format!("{n}: you have no such step"))?;
        if record.crew.iter().any(|child| child.parent == self.name && child.item == Some(n) && !child.stands.is_over()) {
            return Err(format!("{n}: {} is at work on it, and is ticked when it calls back", item.who));
        }
        let chat = record.chat(&self.name);
        let made = calls(&self.behind()?.files.messages(&chat).map_err(told)?);
        let verdict = shown(&item.when, &self.home, &chat, &made, "its lead made it").await;
        self.change(|mission| {
            let agent = mission.agent_mut(&self.name)?;
            // (What it took is what was called since the last tick of its own.)
            let before: u32 = agent.pad.iter().filter(|item| item.who == self.name).filter_map(|item| item.took).sum();
            let took = agent.of_goal.saturating_sub(before);
            if let Some(item) = agent.pad.iter_mut().find(|item| item.n == n) {
                item.who = self.name.clone();
            }
            paper::ticks(&mut agent.pad, n, &verdict, took);
            Ok(())
        })?;
        match verdict {
            super::shown::Verdict::Shown(seen) => Ok(format!("{n} is made: {seen}")),
            super::shown::Verdict::OnlySaid(words) => Ok(format!("{n} is ticked, and marked as only said, for the code did not see it: {words}")),
            super::shown::Verdict::Fails(why) => Err(format!("{n} is not so yet: {why}")),
        }
    }
}

// ── status, ask, health ──────────────────────────────────────────────────

impl Status {
    pub fn words(&self) -> String {
        let parts = [("done", &self.done), ("now", &self.now), ("next", &self.next), ("stuck", &self.stuck), ("proof", &self.proof), ("seen by the code", &self.facts)];
        let by = match (self.is_last_word, self.is_by_code) {
            (true, _) => "(Its turn ended before it gave one: this is what it said then.)\n",
            (_, true) => "(It gave none, so the code wrote this from its log.)\n",
            _ => "",
        };
        format!("{by}{}", parts.iter().filter(|(_, words)| !words.is_empty()).map(|(name, words)| format!("{name}: {words}")).collect::<Vec<_>>().join("\n"))
    }
}

fn status(me: &Me) -> Part {
    let about = "Says how it stands, for who made you: what is done, what you do now, what comes next, what you are stuck at, and the proof a tool gave. You go on at once: nobody answers this, and a direction would reach you by itself.";
    me.tool("status", about, &["done", "now", "next", "stuck?", "proof?"], Does::Tidies, |me, given| {
        let [done, now_at, next, stuck, proof] = &given[..] else { return Err("status(done, now, next)".into()) };
        let status = Status { done: done.clone(), now: now_at.clone(), next: next.clone(), stuck: stuck.clone(), proof: proof.clone(), ..Status::default() };
        let messages = me.behind()?.files.messages(&me.record()?.chat(&me.name)).map_err(told)?;
        me.change(|mission| gives_status(mission, &me.name, status, &messages))?;
        Ok("heard. Go on.".into())
    })
}

/// Keeps a status with what the code knows beside it, tells its maker, and counts anew from here.
pub(super) fn gives_status(mission: &mut Mission, name: &str, status: Status, messages: &[engine::Message]) -> Result<(), String> {
    keeps_status(mission, name, status, messages)?;
    let agent = mission.agent(name)?;
    let (parent, words) = (agent.parent.clone(), agent.status.as_ref().map(Status::words).unwrap_or_default());
    if !parent.is_empty() {
        mission.writes(&parent, name, About::Status, &words);
    }
    Ok(())
}

/// The same for one whose callback tells its maker: the record alone says it.
pub(super) fn keeps_status(mission: &mut Mission, name: &str, status: Status, messages: &[engine::Message]) -> Result<(), String> {
    let agent = mission.agent_mut(name)?;
    let made = calls(messages);
    let written: BTreeSet<String> = made.iter().filter(|call| !call.has_failed()).filter_map(crate::quest::watch::what_it_changes).collect();
    let ran = made.iter().rev().find(|call| call.name == engine::command::RUN);
    let ran = ran.map(|call| format!("last command: {} → {}", short(&call.input, 80), super::shown::end_of(&call.result)));
    let steps = (!agent.pad.is_empty()).then(|| format!("{} of {} steps made", agent.pad.iter().filter(|item| item.mark == Mark::Made).count(), agent.pad.len()));
    let files = (!written.is_empty()).then(|| format!("{} files changed", written.len()));
    let facts = [Some(format!("{} calls", agent.of_goal)), steps, files, ran].into_iter().flatten().collect::<Vec<_>>().join("; ");
    (agent.since, agent.was_asked, agent.status) = (0, 0, Some(Status { facts, at: now(), ..status }));
    Ok(())
}

fn ask(me: &Me) -> Part {
    let about = "Asks the person something only they can answer: what you advise stands first among the answers, a line each. Everything that does not need the answer goes on. It comes to you by itself.";
    me.tool("ask", about, &["question", "answers"], Does::Changes, |me, given| {
        let answers: Vec<String> = given[1].lines().map(|line| line.trim().trim_start_matches(['-', '*', ' ']).to_string()).filter(|line| !line.is_empty()).take(4).collect();
        if given[0].is_empty() || answers.len() < 2 {
            return Err("give the question, and two to four answers, a line each".into());
        }
        me.change(|mission| {
            if mission.is_stopped() {
                return Err("the mission is stopped".into());
            }
            if mission.open_questions().any(|(_, question)| question.what == given[0]) {
                return Err("this is asked already, and not answered yet".into());
            }
            if mission.open_questions().count() >= 3 {
                return Err("three questions wait for the person already: go on with what needs none of them".into());
            }
            Ok(mission.asked.push(Question { from: me.name.clone(), what: given[0].clone(), answers: answers.clone(), at: now(), ..Question::default() }))
        })?;
        Ok("asked. Go on with what does not need the answer.".into())
    })
}

fn health(me: &Me) -> Part {
    let look = me.tool_that_waits("look", "What is wrong now, by facts alone: who is silent or stuck, who waits for whom, the last command of each and how it ended, what runs, the room on the disk, how full the plan is.", &[], Does::Looks, |me, _| Box::pin(async move { me.health().await }));
    artifact("health", "How the work, the machine and the plan stand.", vec![look])
}

impl Me {
    async fn health(&self) -> Came {
        let record = self.record()?;
        let files = &self.behind()?.files;
        let mut lines = Vec::new();
        for name in record.with_all_under(&self.name).into_iter().skip(1) {
            let agent = record.agent(&name)?;
            let messages = files.messages(&record.chat(&name)).map_err(told)?;
            let last = messages.last().map_or(&agent.began, |message| &message.at);
            let quiet = engine::message::seconds_since(last).unwrap_or(0) / 60;
            let waits: Vec<&str> = record.made_by(&name).filter(|child| !child.stands.is_over()).map(|child| child.name.as_str()).collect();
            let ran = calls(&messages).into_iter().rev().find(|call| call.name == engine::command::RUN);
            let ran = ran.map_or(String::new(), |call| format!("; last command {}: {}", short(&call.input, 60), super::shown::end_of(&call.result)));
            let circle = if messages.is_empty() { None } else { in_a_circle(files, &messages) };
            let silent = if agent.stands == Stands::AtWork && quiet >= 5 { format!("; nothing from it for {quiet} minutes") } else { String::new() };
            let waits = if waits.is_empty() { String::new() } else { format!("; waits for {}", waits.join(", ")) };
            lines.push(format!("- {name}: {}{waits}{silent}{}{ran}", agent.stands.word(), circle.map_or(String::new(), |fact| format!("; goes in a circle: {fact}"))));
        }
        if let Some((has, free)) = self.room().await {
            lines.push(format!("- disk: {} GB free; the folder has {} MB", free / 1024 / 1024, has / 1024));
        }
        lines.extend(self.runs(&record).await);
        lines.extend(record.open_questions().map(|(_, question)| format!("- waits for the person: {}", short(&question.what, 160))));
        lines.extend(record.failed.iter().map(|failed| format!("- model {}: gave no answer at {}: {}", failed.whose(), super::short_time(&failed.at), short(&failed.why, 160))));
        lines.extend(plan_of(files, &record));
        Ok(lines.join("\n"))
    }

    async fn runs(&self, record: &Mission) -> Vec<String> {
        let mut lines = Vec::new();
        for folder in folders(record, &self.home.folder()) {
            let came = self.home.ask(Work::Runs { folder: folder.clone() }).await.ok().and_then(|said| serde_json::from_str::<Runs>(&said.words).ok());
            let runs = came.map(|came| came.runs).unwrap_or_default();
            lines.extend(runs.iter().filter(|run| run.folder == folder).map(|run| format!("- run {}: {} ({}){}", run.name, run.state, short(&run.command, 60), if run.ports.is_empty() { String::new() } else { format!(", port {:?}", run.ports) })));
        }
        lines
    }
}

/// The mission's folder, whole, and the copies its workers have.
pub(super) fn folders(record: &Mission, whole: &str) -> Vec<String> {
    let main = crate::desk::main_of(whole).to_string();
    let copies = record.crew.iter().filter(|agent| agent.is_apart).map(|agent| copy_of(&main, &super::join::own(&agent.name)));
    std::iter::once(main.clone()).chain(copies).collect()
}

/// What its last calls show: the same thing done over and over.
fn in_a_circle(files: &Arc<dyn Store>, messages: &[engine::Message]) -> Option<String> {
    let made = calls(messages);
    let last = made.last()?;
    let same = made.iter().rev().take_while(|call| (&call.name, &call.input, &call.result) == (&last.name, &last.input, &last.result)).count();
    (same >= cycle::managing(files).same).then(|| format!("{} came the same {same} times", short(&last.brief(), 100)))
}

/// How full the plan is that the last answer was paid by.
fn plan_of(files: &Arc<dyn Store>, record: &Mission) -> Option<String> {
    let last = |agent: &Agent| crate::quest::trace::trace(files, &record.chat(&agent.name)).ok()??.prompts.into_iter().rev().find_map(|prompt| Some((prompt.at, prompt.took?.plan)));
    let (_, plan) = record.crew.iter().filter_map(last).filter(|(_, plan)| !plan.is_empty()).max_by(|one, other| one.0.cmp(&other.0))?;
    let one = |limit: &engine::inference::took::Plan| format!("{}{}", limit.kind.replace('_', " "), if limit.is_reached { ", used up".into() } else { limit.full.map_or(String::new(), |full| format!(", {full}% used")) });
    Some(format!("- plan: {}", plan.iter().map(one).collect::<Vec<_>>().join("; ")))
}

/// A size and calls that nobody gave: said once the item is made, beside what it took.
pub(super) fn estimate(item: &list::Item) -> String {
    let size = item.size.unwrap_or(Size::Middle).word();
    match (item.calls, item.took) {
        (Some(thought), Some(took)) => format!("{size}: thought {thought} calls, took {took}"),
        (None, Some(took)) => format!("{size}: took {took} calls, and nobody had said how many"),
        _ => size.to_string(),
    }
}

/// Said to whoever made one that is told of by the code.
pub(super) fn tells(mission: &mut Mission, to: &str, words: &str) {
    mission.writes(to, CODE, About::Tells, words);
}
