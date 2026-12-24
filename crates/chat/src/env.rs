//! env.rs: the artifact `env`: the places an agent has to work in, and the kinds this app can give it.
//!
//! ```text
//!   env.create(two, sandbox) ─► Wish::Env ─► the app: is there one here? is it allowed? does the person say yes?
//!                                              └► the agent's file names it ─► every tool works there (`Home`)
//! ```
//!
//! An agent need not call it: its first command starts the place it has. It joins each agent that has a
//! terminal, but for one on a team, which works where its maker does.

use std::sync::Arc;

use engine::inference::Asked;
use engine::tool::{Artifact, Call, Made, Part, Tool};
use engine::{EngineSpec, Said, Store};
use serde::{Deserialize, Serialize};

use crate::agents;
use crate::desk::{Desk, Wish, parts};
use crate::folder::{Home, own_name};
use crate::machine::Machine;

/// The longest name of one: it is a folder's too.
const MOST_LETTERS: usize = 24;

/// What an agent asks of its environments. The app knows them, and answers in words; of a new one in
/// JSON, as `Moved` reads it.
#[derive(Debug, Clone, PartialEq)]
pub enum Env {
    List { at: At },
    /// Makes one, or goes back to the one of this name.
    Create { at: At, name: String, kind: Machine },
}

/// Where an agent works now, and what its file says of that.
#[derive(Debug, Clone, PartialEq)]
pub struct At {
    pub agent: String,
    pub machine: Machine,
    /// From that machine's home folder.
    pub folder: String,
    pub place: Option<String>,
    pub named: Option<String>,
    pub new_folder: bool,
}

/// Where it works from now on: the lines of its file, none where one is to go.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Moved {
    pub place: Option<String>,
    pub folder: Option<String>,
    #[serde(default)]
    pub new_folder: bool,
    pub words: String,
}

/// The folder of an agent whose file names none.
pub fn own_folder(agent: &str) -> String {
    own_name(agent)
}

/// Whether this agent has one of these.
pub(crate) fn has(spec: &EngineSpec) -> bool {
    spec.has_tool("terminal") && !spec.has_tool(ENV) && spec.maker().is_none()
}

/// Its name.
pub const ENV: &str = "env";

/// Made for the agent whose environments they are.
pub(crate) fn made(desk: &Desk) -> Made {
    let desk = desk.clone();
    Made { name: ENV.into(), make: Arc::new(move |spec| artifact(&desk, spec).into()) }
}

fn artifact(desk: &Desk, spec: &EngineSpec) -> Artifact {
    let ours = Ours { desk: desk.clone(), home: Home::of(desk, spec), agent: spec.name.clone() };
    let lists = ours.clone();
    let list: Call = Arc::new(move |_| match lists.at() {
        Ok(at) => lists.desk.ask(Wish::Env(Env::List { at })),
        Err(why) => failed(why),
    });
    let create: Call = Arc::new(move |input| match read(input).and_then(|(name, kind)| ours.home.refused().and_then(|()| Ok(Env::Create { at: ours.at()?, name, kind }))) {
        Ok(env) => ours.goes(env),
        Err(why) => failed(why),
    });
    let tool = |name: &str, args: &[&str], description: &str, call| Part::Tool(Tool { name: name.into(), description: description.into(), args: args.iter().map(|arg| arg.to_string()).collect(), call });
    let parts = vec![tool("list", &[], "Yours, and the kinds there are.", list), tool("create", &["name", "kind"], "Another: sandbox or computer.", create)];
    Artifact { name: ENV.into(), description: "Where your files and commands are. You have one; it starts by itself.".into(), parts, context: None }
}

#[derive(Clone)]
struct Ours {
    desk: Desk,
    home: Home,
    agent: String,
}

impl Ours {
    fn files(&self) -> Result<Arc<dyn Store>, String> {
        self.desk.files().ok_or_else(|| "it is not known where this agent is kept".to_string())
    }

    /// As its file has it now: it may have moved since this engine was made.
    fn at(&self) -> Result<At, String> {
        let spec = agents::agent(&self.files()?, &self.agent).map_err(|problem| problem.to_string())?;
        // (One that names a place that is not here is in no other: the list says why.)
        let machine = spec.place.as_deref().map_or(Ok(self.home.machine()), Machine::named)?;
        Ok(At { agent: self.agent.clone(), machine, folder: self.home.name(), place: spec.place, named: spec.folder, new_folder: spec.new_folder })
    }

    fn goes(&self, env: Env) -> Asked<'static, Result<Said, String>> {
        let (ours, asked) = (self.clone(), self.desk.ask(Wish::Env(env)));
        Box::pin(async move {
            let moved: Moved = serde_json::from_str(&asked.await?.words).map_err(|problem| format!("what the app said of it could not be read: {problem}"))?;
            agents::moved(&ours.files()?, &ours.agent, &moved).map_err(|problem| problem.to_string())?;
            ours.desk.has_moved();
            Ok(Said::from(moved.words))
        })
    }
}

fn read(input: &str) -> Result<(String, Machine), String> {
    let [name, kind] = parts(input, "create(two, sandbox)")?;
    let (name, kind) = (name.text.trim().to_lowercase(), kind.text.trim().to_lowercase());
    let is_name = !name.is_empty() && name.len() <= MOST_LETTERS && name.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '-') && !name.starts_with('-');
    if !is_name {
        return Err(format!("{name:?} is not a name: letters, digits and -, at most {MOST_LETTERS}"));
    }
    let kind = Machine::named(&kind).map_err(|_| format!("{kind:?} is no kind: sandbox or computer"))?;
    Ok((name, kind))
}

fn failed(why: String) -> Asked<'static, Result<Said, String>> {
    Box::pin(async move { Err(why) })
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use engine::inference::scripted::Scripted;

    use super::*;
    use crate::machine::{Known, Machines};
    use crate::tests::store;
    use crate::{Request, Themes, Work};

    /// An app that says yes to `env.create`, and in whose machines every folder is empty: what it was asked.
    fn desk() -> (Desk, Arc<Mutex<Vec<Wish>>>) {
        let (desk, mut wishes) = crate::desk::desk();
        let computer = Known { home: "/Users/pat/dry".into(), tilde: "/Users/pat".into(), has: "on the person's own computer.".into() };
        desk.works_in(Machines { computer: Ok(computer), ..Machines::default() });
        let asked: Arc<Mutex<Vec<Wish>>> = Arc::default();
        let heard = asked.clone();
        std::thread::spawn(move || {
            while let Ok(Request { wish, answer, .. }) = pollster::block_on(wishes.recv()) {
                answer.give(match &wish {
                    Wish::Env(Env::Create { name, .. }) if name == "no" => Err("The person said no".to_string()),
                    Wish::Env(Env::Create { at, name, kind }) => {
                        let moved = Moved { place: Some(kind.name().into()), folder: Some(format!("env/{}/{name}", at.agent)), new_folder: false, words: format!("made {name}") };
                        Ok(serde_json::to_string(&moved).unwrap().into())
                    }
                    Wish::Work(_, Work::Look { .. } | Work::Runs { .. }) => Ok("{}".to_string().into()),
                    _ => Ok("done".to_string().into()),
                });
                heard.lock().unwrap().push(wish);
            }
        });
        (desk, asked)
    }

    fn worked(files: &Arc<dyn Store>, desk: &Desk, agent: &str, answers: &[&str]) -> Vec<String> {
        let tools = crate::toolbox(Arc::new(Mutex::new(Themes::of(Vec::new()))), desk);
        let sent = pollster::block_on(crate::send(files, &tools, Arc::new(Scripted::new(answers.iter().copied())), agent, "go", &crate::Stop::default()));
        sent.steps.into_iter().filter(|(what, _)| what == "prompt").map(|(_, text)| text).collect()
    }

    const DONE: &str = "think [x]\nact [reply(ok)]";

    #[test]
    fn an_agent_that_goes_to_another_place_works_there_at_once_and_in_its_next_request() {
        let (files, (desk, asked)) = (store(), desk());
        agents::make(&files, "ada", "", "").unwrap();
        let answers = ["think [x]\nact [files.write(a.txt, one)]", "think [x]\nact [env.create(two, computer), terminal.run(ls), files.write(b.txt, two)]", DONE];
        let prompts = worked(&files, &desk, "ada", &answers);
        assert!(prompts[1].contains("Runs commands in a Linux machine") && prompts[1].contains("### a.txt"), "{}", prompts[1]);
        let last = &prompts[2];
        assert!(last.contains("env.create(two, computer) → made two") && last.contains("Your folder is /Users/pat/dry/env/ada/two.") && last.contains("### b.txt") && !last.contains("### a.txt"), "{last}");
        assert!(last.contains("Runs commands on the person's own computer") && !last.contains("Runs commands in a Linux machine"), "what is said of the tools is of the place too: {last}");
        let runs = Work::Run { folder: "/Users/pat/dry/env/ada/two".into(), command: "ls".into(), by: "ada".into() };
        assert!(asked.lock().unwrap().contains(&Wish::Work(Machine::Computer, runs)));
        // The next request reads its file, and from the history what is open.
        let next = worked(&files, &desk, "ada", &[DONE]);
        assert!(next[0].contains("Your folder is /Users/pat/dry/env/ada/two.") && next[0].contains("### b.txt") && !next[0].contains("### a.txt"), "{}", next[0]);
        // A copy has none of it: it asks for its own.
        agents::duplicate(&files, "ada", "bo").unwrap();
        let bo = agents::agent(&files, "bo").unwrap();
        assert_eq!((bo.place, bo.folder, bo.new_folder), (None, None, true));
    }

    #[test]
    fn one_that_is_refused_or_cannot_be_read_leaves_the_agent_where_it_is() {
        let (files, (desk, asked)) = (store(), desk());
        agents::make(&files, "ada", "", "").unwrap();
        let answers = ["think [x]\nact [env.create(no, computer), env.create(two, moon), env.create(../x, sandbox), env.create(two)]", DONE];
        let last = worked(&files, &desk, "ada", &answers).pop().unwrap();
        for why in ["error: The person said no", "is no kind: sandbox or computer", "is not a name", "error: write it with 2 parts"] {
            assert!(last.contains(why), "{why}: {last}");
        }
        let ada = agents::agent(&files, "ada").unwrap();
        assert_eq!((ada.place, ada.folder), (None, None));
        assert_eq!(asked.lock().unwrap().iter().filter(|wish| matches!(wish, Wish::Env(_))).count(), 1);
    }

    /// The person named the place, and it is not here: the agent cannot take itself to another.
    #[test]
    fn an_agent_whose_file_names_a_place_that_is_not_here_makes_no_other() {
        let (files, (desk, asked)) = (store(), desk());
        desk.works_in(Machines::default());
        agents::make(&files, "ada", "", "").unwrap();
        agents::set(&files, "ada", "place", "computer").unwrap();
        let last = worked(&files, &desk, "ada", &["think [x]\nact [env.create(two, sandbox), env.list()]", DONE]).pop().unwrap();
        assert!(last.contains("env.create(two, sandbox) → error: "), "{last}");
        assert_eq!(agents::agent(&files, "ada").unwrap().place.as_deref(), Some("computer"));
        assert!(matches!(&asked.lock().unwrap()[..], [.., Wish::Env(Env::List { at })] if at.machine == Machine::Computer));
    }

    /// It is said in one line, with a line for each of its two calls. What that costs every request is
    /// held to here.
    #[test]
    fn it_adds_little_to_the_prompt_and_only_to_an_agent_with_a_terminal() {
        let (files, (desk, _)) = (store(), desk());
        let prompt = |name: &str| crate::engine(&files, &crate::toolbox(Arc::new(Mutex::new(Themes::of(Vec::new()))), &desk), name, crate::inference(&crate::Settings::default())).unwrap().tools.parts;
        let said = |name: &str| {
            let tools = engine::element::tools::Tools { parts: prompt(name).into_iter().filter(|part| part.name() == ENV).collect() };
            engine::element::Element::write(&tools).lines().filter(|line| line.starts_with('\t')).map(|line| format!("{line}\n")).collect::<String>()
        };
        assert_eq!(said("chat"), "\tenv: Where your files and commands are. You have one; it starts by itself.\n\t\t.list(): Yours, and the kinds there are.\n\t\t.create(name, kind): Another: sandbox or computer.\n");
        assert_eq!(said("builder").len(), said("chat").len());
        crate::agents::make(&files, "ada", "", "").unwrap();
        crate::agents::set(&files, "ada", "team", "chat").unwrap();
        assert_eq!(said("ada"), "", "one on a team works where its maker does");
        crate::agents::set(&files, "ada", "team", "").unwrap();
        crate::agents::set(&files, "ada", "tools", "app").unwrap();
        assert_eq!(said("ada"), "");
    }

    /// Two at work by turns on one thread: each asks for its own item, and nobody for the other's.
    #[test]
    fn what_is_asked_of_the_app_says_which_item_it_is_for() {
        let (desk, mut wishes) = crate::desk::desk();
        let ask = |n: usize| {
            let desk = desk.clone();
            crate::desk::done_by(("shop-1".to_string(), n), async move {
                let mut is_new = true;
                std::future::poll_fn(|_| if std::mem::take(&mut is_new) { std::task::Poll::Pending } else { std::task::Poll::Ready(()) }).await;
                let _ = desk.ask(Wish::Delete { kind: "x".into(), name: n.to_string() }).await;
            })
        };
        let mut both = [Box::pin(ask(1)), Box::pin(ask(2))];
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        for _ in 0..2 {
            both.iter_mut().for_each(|one| assert!(one.as_mut().poll(&mut cx).is_pending()));
        }
        assert_eq!(crate::desk::by(), None);
        for n in [1, 2] {
            let Request { wish, by, .. } = pollster::block_on(wishes.recv()).unwrap();
            assert_eq!((wish, by), (Wish::Delete { kind: "x".into(), name: n.to_string() }, Some(("shop-1".to_string(), n))));
        }
    }
}
