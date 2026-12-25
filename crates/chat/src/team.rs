//! team.rs: the artifact `team`: an agent that makes other agents and gives them work. They are
//! agents like any other, each with a chat of its own, that say who made them (`team: lead`).
//!
//! ```text
//! lead: team.make(tester, …) ─► agents/lead-tester/agent.md    team: lead, folder: lead's own
//! lead: team.ask(tester, …)  ─► lead-tester's own engine runs, in its own chat, to its reply
//!            waits           ◄─ the reply, and nothing else of what it did
//! ```
//!
//! They work one after the other, in the same machine and the same folder: there is one local model.
//! One stop ends them all. An agent that waits for another cannot be asked by it.

use std::sync::{Arc, Mutex};

use engine::format::block;
use engine::inference::Asked;
use engine::tool::{Artifact, Call, Part, Tool};
use engine::store::Written;
use engine::{EngineSpec, Error, Inference, Record, Role, Said, Stop, Store, Toolbox};

use crate::desk::parts;
use crate::quest::moment::Works;
use crate::{RequestState, agents, checked, folder, values};

/// What was done for a request, step by step: what, and its text.
pub(crate) type Steps = Arc<Mutex<Vec<(String, String)>>>;

/// What a request has at hand, shared by every agent that works for it.
#[derive(Clone)]
pub(crate) struct Shared {
    pub files: Arc<dyn Store>,
    pub toolbox: Toolbox,
    pub inference: Arc<dyn Inference>,
    pub stop: Stop,
    pub steps: Steps,
    /// The agents that wait for the one that works now, the first asked first.
    pub waiting: Vec<String>,
    /// Where what goes on at each moment is written; none where nobody looks.
    pub works: Option<Arc<Works>>,
}

/// One agent of a team, as its maker and a page see it.
#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    /// Its whole name, as a page opens it: `lead-tester`.
    pub name: String,
    pub role: String,
    /// The last thing it was asked; none before the first.
    pub task: Option<String>,
    /// How that ended; none while it works, or when it was cut off.
    pub state: Option<RequestState>,
}

/// The agents this one made.
pub fn team(files: &Arc<dyn Store>, maker: &str) -> Result<Vec<Member>, Error> {
    let mut members = Vec::new();
    for name in files.names(EngineSpec::KIND)? {
        // One that cannot be read says so on its own page: it takes nothing from the others.
        let Some(written) = agents::or_nothing(files.record(EngineSpec::KIND, &name)) else { continue };
        let value = |key: &str| value_of(&written, key);
        if value("team").as_deref() != Some(maker) {
            continue;
        }
        let messages = agents::or_nothing(files.messages(&name));
        let task = messages.iter().rev().find(|message| message.role == Role::Person).map(|message| message.words.clone());
        members.push(Member { role: value("description").unwrap_or_default(), task, state: RequestState::last(&messages), name });
    }
    Ok(members)
}

/// This agent and every one made for it: its team, their teams, and so on.
pub fn with_team(files: &Arc<dyn Store>, name: &str) -> Vec<String> {
    let maker_of = |name: &String| agents::or_nothing(files.record(EngineSpec::KIND, name)).and_then(|written| value_of(&written, "team"));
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

fn value_of(written: &Written, key: &str) -> Option<String> {
    written.keys.iter().find(|written| written.key == key).map(|written| written.value.clone())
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
    spec.tools.retain(|tool| maker.has_all(tool));
    spec.artifacts.retain(|artifact| gives(&maker, &artifact.name));
    Ok(spec)
}

/// Whether this maker has the whole of an artifact made from a file, and so may give it.
fn gives(maker: &EngineSpec, artifact: &str) -> bool {
    maker.artifacts.iter().any(|given| given.name == artifact && given.tools.iter().all(|tool| maker.has_all(tool)))
}

/// The tools of the agent of this spec.
pub(crate) fn artifact(shared: &Shared, maker: &EngineSpec) -> Artifact {
    let maker = Maker { shared: shared.clone(), spec: Arc::new(maker.clone()) };
    let parts = vec![
        maker.tool("make", &["name", "role", "tools", "instructions"], "Makes an agent for your team, who works in your folder: make(tester, tries the program, workspace, a block that says how it works). It can have only tools and artifacts that you have.", |maker, input| at_once(maker.make(input))),
        maker.tool("ask", &["name", "task"], "Gives one of them a task, waits until it is done, and gives you its reply. It knows only what you write here, what it did before, and what is in the folder.", Maker::ask),
        maker.tool("list", &[], "Your team, and what each did last.", |maker, _| at_once(maker.listed())),
        maker.tool("end", &["name"], "Removes one of them, or with no name the whole team. What they made in the folder stays.", |maker, input| at_once(maker.end(input))),
    ];
    let shown = maker.clone();
    let context = move || shown.listed().unwrap_or_else(|problem| problem);
    Artifact { name: "team".into(), description: "Agents that you make and give work to, one at a time.".into(), parts, context: Some(Arc::new(context)) }
}

fn at_once(came: Result<String, String>) -> Asked<'static, Result<Said, String>> {
    Box::pin(async move { came.map(Said::from) })
}

/// The agent that has the team.
#[derive(Clone)]
struct Maker {
    shared: Shared,
    spec: Arc<EngineSpec>,
}

impl Maker {
    fn tool(&self, name: &str, args: &[&str], description: &str, work: fn(&Maker, &str) -> Asked<'static, Result<Said, String>>) -> Part {
        let maker = self.clone();
        let call: Call = Arc::new(move |input| work(&maker, input));
        Part::Tool(Tool { name: name.into(), description: description.into(), args: args.iter().map(|arg| arg.to_string()).collect(), call })
    }

    /// `tester` is kept as `lead-tester`: two teams may each have one.
    fn whole_name(&self, name: &str) -> String {
        let (name, before) = (name.trim(), format!("{}-", self.spec.name));
        if name.starts_with(&before) { name.to_string() } else { before + name }
    }

    fn short_name<'a>(&self, name: &'a str) -> &'a str {
        name.strip_prefix(&format!("{}-", self.spec.name)).unwrap_or(name)
    }

    fn members(&self) -> Result<Vec<Member>, String> {
        team(&self.shared.files, &self.spec.name).map_err(|problem| problem.to_string())
    }

    fn member(&self, name: &str) -> Result<Member, String> {
        let whole = self.whole_name(name);
        let members = self.members()?;
        let there: Vec<&str> = members.iter().map(|member| self.short_name(&member.name)).collect();
        let there = if there.is_empty() { "nobody yet: team.make makes one".to_string() } else { there.join(", ") };
        members.iter().find(|member| member.name == whole).cloned().ok_or_else(|| format!("nobody on your team is named {} (there is: {there})", name.trim()))
    }

    fn make(&self, input: &str) -> Result<String, String> {
        let [name, role, tools, instructions] = made_of(input)?;
        let whole = self.whole_name(&name);
        checked(&whole).map_err(|problem| problem.to_string())?;
        let (tools, artifacts) = self.given(&tools)?;
        let instructions = format!("{instructions}\n\n{}", on_a_team(&role, &self.spec.name));
        // How code is written here holds for all who write it.
        let always = self.spec.always.iter().map(|skill| skill.name.as_str()).collect::<Vec<_>>().join(", ");
        let written = values(&[("description", &agents::one_line(&role)), ("always", &always), ("tools", &tools), ("artifacts", &artifacts), ("folder", &folder::name_of(&self.spec)), ("team", &self.spec.name), ("retries", RETRIES), ("instructions", &instructions)]);
        agents::make_of(&self.shared.files, &whole, &written).map_err(|problem| problem.to_string())?;
        Ok(format!("made {}: ask it with team.ask({}, the task)", self.short_name(&whole), self.short_name(&whole)))
    }

    /// The tools and the artifacts among these names. Only what the maker itself has: an agent cannot
    /// give another what the person did not give it.
    fn given(&self, names: &str) -> Result<(String, String), String> {
        let (mut tools, mut artifacts) = (Vec::new(), Vec::new());
        // A model may write them as a list: `["files", "terminal"]`.
        for name in names.split([',', ' ', '\n', '[', ']', '"', '\'']).map(str::trim).filter(|name| !name.is_empty()) {
            if gives(&self.spec, name) {
                artifacts.push(name);
            } else if self.spec.has_all(name) {
                tools.push(name);
            } else {
                let own = self.spec.artifacts.iter().map(|artifact| &artifact.name).chain(&self.spec.tools).chain(self.spec.artifacts.iter().flat_map(|artifact| &artifact.tools));
                return Err(format!("{name}: you have no tool or artifact of that name to give (you have: {})", own.cloned().collect::<Vec<_>>().join(", ")));
            }
        }
        Ok((tools.join(", "), artifacts.join(", ")))
    }

    fn ask(&self, input: &str) -> Asked<'static, Result<Said, String>> {
        let (maker, input) = (self.clone(), input.to_string());
        Box::pin(async move {
            let [name, task] = parts(&input, "ask(tester, the task as a block)")?;
            let member = maker.member(&name.text)?;
            let mut shared = maker.shared.clone();
            shared.waiting.push(maker.spec.name.clone());
            if shared.waiting.contains(&member.name) {
                return Err(format!("{} waits for you: it cannot be asked until you have replied", maker.short_name(&member.name)));
            }
            // One whose file names a model of its own is asked by that one.
            let spec = agents::agent(&shared.files, &member.name).map_err(|problem| problem.to_string())?;
            if let Some(own) = spec.model.and_then(|model| shared.inference.asked_as(&model, spec.reasoning.as_deref())) {
                shared.inference = own;
            }
            let reply = crate::work(shared, &member.name, &task.lines()).await;
            reply.map(Said::from).map_err(|problem| format!("{} did not finish: {problem}. What it wrote is in the folder, and it remembers what it did: ask it to go on, or do it yourself", maker.short_name(&member.name)))
        })
    }

    fn listed(&self) -> Result<String, String> {
        let about = |member: &Member| {
            let last = match &member.task {
                None => "not asked yet".to_string(),
                Some(task) if member.state == Some(RequestState::Replied) => format!("replied to: {}", first_words(task)),
                Some(task) => format!("did not finish: {}", first_words(task)),
            };
            format!("- {} ({}): {last}", self.short_name(&member.name), member.role)
        };
        let members = self.members()?;
        if members.is_empty() { Ok("nobody yet".to_string()) } else { Ok(members.iter().map(about).collect::<Vec<_>>().join("\n")) }
    }

    fn end(&self, input: &str) -> Result<String, String> {
        let going = if input.trim().is_empty() { self.members()? } else { vec![self.member(input)?] };
        for member in &going {
            // Its own team goes with it.
            if with_team(&self.shared.files, &member.name).iter().any(|name| self.shared.waiting.contains(name)) {
                return Err(format!("{} waits for you: it can only go once you have replied", self.short_name(&member.name)));
            }
            agents::delete(&self.shared.files, &member.name).map_err(|problem| problem.to_string())?;
        }
        Ok(format!("{} gone; what they made is still in the folder", going.len()))
    }
}

/// Unreadable answers of a member's that are sent back before it stops: as many as the builder's.
const RETRIES: &str = "5";

/// The four parts of `make`. The tools are a list with commas of its own, which a model may write
/// without quotes: when the instructions are a block, all between the role and them is the tools.
fn made_of(input: &str) -> Result<[String; 4], String> {
    let every = block::parts(input, usize::MAX).map_err(|problem| problem.to_string())?;
    let is_clear = every.len() > 4 && every.last().is_some_and(|last| last.exact);
    if is_clear {
        let tools = every[2..every.len() - 1].iter().map(|part| part.text.as_str()).collect::<Vec<_>>().join(", ");
        return Ok([every[0].text.clone(), every[1].text.clone(), tools, every[every.len() - 1].text.clone()]);
    }
    let four: [block::Part; 4] = parts(input, "make(tester, tries the program, \"files, terminal\", its instructions as a block)")?;
    Ok(four.map(|part| part.lines()))
}

/// What every member is told after its own instructions.
fn on_a_team(role: &str, maker: &str) -> String {
    format!(
        "You are on the team of {maker}, who gives you one task at a time. Your part: {role}.\nThe folder is the whole team's: look first at what is there, and change only what your task needs. Do the task yourself, to its end, and see with a tool that it is right. Then reply with what you did, in which files, and what the tool showed; or with what stands in the way."
    )
}

/// How a task begins, for a list.
fn first_words(task: &str) -> String {
    const MOST: usize = 100;
    let line = task.split_whitespace().collect::<Vec<_>>().join(" ");
    let first: String = line.chars().take(MOST).collect();
    if first.len() < line.len() { format!("{first}…") } else { first }
}

#[cfg(test)]
mod tests {
    use engine::Scripted;

    use super::*;
    use crate::building::{prompts, say, seen, told, tools};
    use crate::stand_in::StandIn;
    use crate::tests::{on_every_place, store};
    use crate::{self as chat};

    const MAKE: &str = "team.make(tester, tries the program, workspace, <<<\nTry it, twice.\n>>>)";

    #[test]
    fn a_member_works_in_its_makers_folder_and_only_its_reply_comes_back() {
        let (files, machine) = (store(), StandIn::new("team"));
        let answers = [
            &format!("think [x]\nact [{MAKE}, team.ask(tester, <<<\nWrite a.txt, with one.\n>>>)]"),
            "think [tester]\nact [files.write(a.txt, one)]",
            "think [tester]\nact [reply(a.txt is written.)]",
            "think [x]\nact [reply(It is there.)]",
            "think [x]\nact [reply(It is there.)]",
        ];
        let sent = say(&files, &machine, "lead", "a file", &answers);
        assert_eq!(sent.reply.as_deref(), Ok("It is there."));
        assert_eq!(std::fs::read_to_string(machine.folder("dev/lead/a.txt")).unwrap(), "one\n");
        let last = prompts(&sent)[1];
        assert!(last.contains("→ a.txt is written.") && !last.contains("files.write(a.txt"), "{last}");
        assert!(last.contains("- tester (tries the program): replied to: Write a.txt, with one."), "{last}");
        assert!(last.contains("a.txt (4 bytes)"), "the maker sees what is in the folder now: {last}");
        assert!(sent.steps.iter().any(|(what, text)| what == "lead-tester: prompt" && text.contains("# Quest\nWrite a.txt, with one.") && text.contains("Try it, twice.")));
        assert!(told(&files, &machine, "lead-tester").contains("files.write(a.txt, one)"));
        let team = seen(&files, &machine, "lead").team;
        assert_eq!((team.len(), team[0].name.as_str(), team[0].state.clone()), (1, "lead-tester", Some(RequestState::Replied)));
        machine.end();
    }

    #[test]
    fn a_maker_gives_only_what_it_has_and_ends_only_its_own() {
        let (files, machine) = (store(), StandIn::new("team-given"));
        let answers = [
            "think [x]\nact [team.make(a, helps, app, Help.), team.make(b, writes, [\"files\", \"terminal\"], <<<\nWrite.\n>>>), team.make(b, again, files, x), team.ask(cat, x), team.end(b), team.end(cat), team.list(), reply(ok)]",
            "think [x]\nact [reply(ok)]",
        ];
        say(&files, &machine, "lead", "go", &answers).reply.unwrap();
        let told = told(&files, &machine, "lead");
        assert!(told.contains("app: you have no tool or artifact of that name to give (you have: workspace, team, "), "{told}");
        assert!(told.contains("made b: ask it with team.ask(b, the task)") && told.contains("there is an agent by that name already"), "{told}");
        assert!(told.contains("nobody on your team is named cat (there is: b)") && told.contains("1 gone;") && told.contains("team.list() → nobody yet"), "{told}");
        assert_eq!(chat::agents(&files), ["builder", "chat", "lead"]);
        machine.end();
    }

    /// The lead with one on its team, who has one of its own.
    fn with_a_team_of_a_team(files: &Arc<dyn Store>) {
        for (name, maker) in [("lead-tester", "lead"), ("lead-tester-helper", "lead-tester")] {
            agents::make_of(files, name, &values(&[("tools", "canvas"), ("artifacts", "workspace, team"), ("folder", "dev/lead"), ("team", maker), ("instructions", "Help.")])).unwrap();
        }
    }

    #[test]
    fn an_agent_that_goes_takes_its_team_and_theirs_with_it() {
        on_every_place(|files| {
            with_a_team_of_a_team(files);
            assert_eq!(with_team(files, "lead"), ["lead", "lead-tester", "lead-tester-helper"]);
            agents::delete(files, "lead").unwrap();
            assert_eq!(chat::agents(files), ["builder", "chat", "lead"]);
        });
    }

    #[test]
    fn one_agent_that_cannot_be_read_stops_no_other_from_showing() {
        let kept = crate::tests::files();
        let files = crate::tests::store_over(&kept);
        with_a_team_of_a_team(&files);
        kept.write("agents/broken/agent.md", "---\ndescription: never closed\n").unwrap();
        kept.write("agents/lead-tester/history.jsonl", "not a message\n").unwrap();
        assert_eq!(team(&files, "lead").unwrap().iter().map(|member| (member.name.as_str(), member.task.clone())).collect::<Vec<_>>(), [("lead-tester", None)]);
        let machine = StandIn::new("team-broken");
        assert_eq!(seen(&files, &machine, "lead").team.len(), 1);
        machine.end();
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
            assert!(view.tools.iter().any(|(call, _)| call.starts_with("team.make")));
            assert_eq!(folder::name_of(&as_it_works(&files, name, &mut Vec::new()).unwrap()), "dev/shop");
        }
        // Two that each say the other made them, by hand: each is read once.
        agents::set(&files, "lead", "team", "lead-tester").unwrap();
        assert!(as_it_works(&files, "lead", &mut Vec::new()).is_ok());
        machine.end();
    }

    #[test]
    fn a_maker_with_some_calls_of_a_tool_gives_no_more_than_those() {
        let (files, machine) = (store(), StandIn::new("team-some"));
        agents::set(&files, "lead", "without", "files.write").unwrap();
        let answers = ["think [x]\nact [team.make(a, writes, workspace, Help.), team.make(b, writes, files, Help.), team.make(c, reads, files.open, Help.), team.make(d, runs, terminal, Help.), reply(ok)]", "think [x]\nact [reply(ok)]"];
        say(&files, &machine, "lead", "go", &answers).reply.unwrap();
        assert_eq!(team(&files, "lead").unwrap().into_iter().map(|member| member.name).collect::<Vec<_>>(), ["lead-c", "lead-d"]);
        // Nor does one keep what its maker had when it made it.
        agents::set(&files, "lead-c", "tools", "files, files.open").unwrap();
        agents::set(&files, "lead-c", "artifacts", "workspace").unwrap();
        let works = as_it_works(&files, "lead-c", &mut Vec::new()).unwrap();
        assert_eq!((works.tools, works.artifacts.len()), (vec!["files.open".to_string()], 0));
        machine.end();
    }

    /// The maker's server: asked as another model, it answers as that one.
    struct Server;

    impl Inference for Server {
        fn ask<'a>(&'a self, _prompt: &'a str, _picture: Option<&'a engine::inference::Picture>) -> Asked<'a, Result<String, Error>> {
            Box::pin(async { Ok("think [x]\nact [reply(asked as the maker's model)]".to_string()) })
        }

        fn about(&self) -> Vec<(String, String)> {
            Vec::new()
        }

        fn asked_as(&self, model: &str, reasoning: Option<&str>) -> Option<Arc<dyn Inference>> {
            Some(Arc::new(Scripted::new([format!("think [x]\nact [reply(asked as {model}, {})]", reasoning.unwrap_or_default())])))
        }
    }

    #[test]
    fn a_member_with_a_model_of_its_own_is_asked_by_its_makers_server_as_that_model() {
        let (files, machine) = (store(), StandIn::new("team-model"));
        with_a_team_of_a_team(&files);
        for (key, value) in [("model", "small"), ("reasoning", "high")] {
            agents::set(&files, "lead-tester", key, value).unwrap();
        }
        let shared = Shared { files: files.clone(), toolbox: tools(&machine), inference: Arc::new(Server), stop: Stop::default(), steps: Default::default(), waiting: Vec::new(), works: None };
        let maker = Maker { shared, spec: Arc::new(agents::agent(&files, "lead").unwrap()) };
        assert_eq!(pollster::block_on(maker.ask("tester, x")).unwrap(), Said::from("asked as small, high".to_string()));
        drop(maker); // it holds the desk, and the machine ends once nobody does
        machine.end();
    }

    #[test]
    fn an_agent_that_waits_for_another_cannot_be_asked_by_it() {
        let (files, machine) = (store(), StandIn::new("team-round"));
        // By hand: each on the other's team, so that one could ask the one that waits for it.
        for (name, maker) in [("lead-a", "lead"), ("lead-a-lead", "lead-a")] {
            agents::make_of(&files, name, &values(&[("artifacts", "team"), ("team", maker), ("instructions", "Help.")])).unwrap();
        }
        let shared = Shared { files: files.clone(), toolbox: tools(&machine), inference: Arc::new(Scripted::new([""; 0])), stop: Stop::default(), steps: Default::default(), waiting: vec!["lead-a-lead".into()], works: None };
        let maker = Maker { shared, spec: Arc::new(agents::agent(&files, "lead-a").unwrap()) };
        assert!(pollster::block_on(maker.ask("lead, x")).unwrap_err().contains("waits for you"));
        assert!(maker.end("").unwrap_err().contains("waits for you"));
        drop(maker);
        machine.end();
    }

    #[test]
    fn one_stop_ends_the_member_and_its_maker_and_each_keeps_that_it_was_stopped() {
        let (files, machine) = (store(), StandIn::new("team-stopped"));
        let stop = Stop::default();
        let person = stop.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(600));
            person.now();
        });
        let answers = [format!("think [x]\nact [{MAKE}, team.ask(tester, wait), team.ask(tester, wait again)]"), "think [x]\nact [terminal.run(sleep 60)]".to_string()];
        let sent = pollster::block_on(chat::send(&files, &tools(&machine), Arc::new(Scripted::new(answers)), "lead", "go", &stop));
        assert_eq!(sent.state(), RequestState::Stopped);
        let team = team(&files, "lead").unwrap();
        assert_eq!((team[0].task.as_deref(), team[0].state.clone()), (Some("wait"), Some(RequestState::Stopped)));
        machine.end();
    }

    #[test]
    fn a_team_is_kept_wherever_the_agents_are_and_a_copy_of_a_member_is_on_none() {
        on_every_place(|files| {
            agents::make_of(files, "lead-a", &values(&[("description", "Helps."), ("team", "lead"), ("folder", "dev/lead-a"), ("instructions", "Help.")])).unwrap();
            agents::duplicate(files, "lead-a", "bo").unwrap();
            let bo = agents::agent(files, "bo").unwrap();
            assert_eq!((bo.team, bo.folder, bo.new_folder), (None, None, true));
            assert_eq!(team(files, "lead").unwrap(), [Member { name: "lead-a".into(), role: "Helps.".into(), task: None, state: None }]);
        });
    }
}
