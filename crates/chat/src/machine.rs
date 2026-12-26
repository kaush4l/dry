//! machine.rs: which machine an agent works in, and what it is told of it: a sandbox, a Linux
//! machine that reaches nothing of the person's, or this computer itself.
//!
//! ```text
//! place: computer in the agent's file? ─yes─► that one, or a sentence: there is none of it here
//!                    │ no
//!                    ▼
//! what the person chose for every agent, where this app has it ─► that one
//!                    │ the computer was chosen, and there is none here
//!                    ▼
//!                the sandbox, or a sentence; never the computer, which nobody chose
//! ```
//!
//! What an agent's file says is held to: one that is to work on the computer never works in the sandbox
//! because the app it runs in has no computer to give. A choice for every agent is of one device, and the
//! same state may be opened by another. The app says what there is (`Desk::works_in`).

use engine::EngineSpec;

/// A machine that agents work in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Machine {
    #[default]
    Sandbox,
    Computer,
}

impl Machine {
    pub const EVERY: [Machine; 2] = [Machine::Sandbox, Machine::Computer];

    /// As an agent's file and the settings name it.
    pub fn name(self) -> &'static str {
        match self {
            Machine::Sandbox => "sandbox",
            Machine::Computer => "computer",
        }
    }

    pub fn named(name: &str) -> Result<Machine, String> {
        let found = Machine::EVERY.into_iter().find(|machine| machine.name() == name.trim());
        found.ok_or_else(|| format!("place: {:?} is neither computer nor sandbox", name.trim()))
    }
}

/// What is known of a machine that is there.
#[derive(Debug, Clone, PartialEq)]
pub struct Known {
    /// The folder that every agent's own folder is in: `/home/user`.
    pub home: String,
    /// The folder a path that begins with `~` is from, as a shell there reads it.
    pub tilde: String,
    /// One line, read after "Runs commands": where, and with what.
    pub has: String,
}

/// The machines of this app.
#[derive(Debug, Clone, PartialEq)]
pub struct Machines {
    /// Where an agent works whose file does not say.
    pub chosen: Machine,
    /// Each, or the sentence that says why there is none.
    pub sandbox: Result<Known, String>,
    pub computer: Result<Known, String>,
    /// Whether a command on the computer waits for the person's yes.
    pub asks: bool,
}

/// The home folder of the person's terminal in the sandbox.
const SANDBOX_HOME: &str = "/home/user";
const SANDBOX_HAS: &str = "in a Linux machine: Alpine Linux, with a BusyBox sh and Python 3 with its standard library, without readline. It has Bun too, for JavaScript and TypeScript: node is Bun, npx is bunx, there is no npm, and the first bun fetches 52 MB, once. No other compiler, and no curl. Of the network it reaches only the package indexes, of Python and of npm: pip takes packages written in Python alone, and install scripts of npm's never run.";

impl Known {
    pub fn sandbox() -> Known {
        Known { home: SANDBOX_HOME.into(), tilde: SANDBOX_HOME.into(), has: SANDBOX_HAS.into() }
    }
}

impl Default for Machines {
    /// The sandbox alone: what an app has that says nothing.
    fn default() -> Machines {
        Machines { chosen: Machine::Sandbox, sandbox: Ok(Known::sandbox()), computer: Err("there is no computer here for an agent to work on".into()), asks: false }
    }
}

impl Machines {
    pub fn known(&self, machine: Machine) -> &Result<Known, String> {
        match machine {
            Machine::Sandbox => &self.sandbox,
            Machine::Computer => &self.computer,
        }
    }

    /// The machine an agent works in: what its file says, else what was chosen for all, else the sandbox.
    pub fn of(&self, spec: &EngineSpec) -> Result<Machine, String> {
        spec.place.as_deref().map_or_else(|| Ok(self.for_all()), Machine::named)
    }

    /// The one for an agent whose file names none.
    pub fn for_all(&self) -> Machine {
        if self.known(self.chosen).is_ok() { self.chosen } else { Machine::Sandbox }
    }
}

/// `path` from `folder`, when it is in it or is it; both are whole paths.
pub(crate) fn inside<'a>(path: &'a str, folder: &str) -> Option<&'a str> {
    let rest = path.strip_prefix(folder.trim_end_matches('/'))?;
    if rest.is_empty() || rest.starts_with('/') { Some(rest.trim_matches('/')) } else { None }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use engine::inference::scripted::Scripted;
    use engine::{Said, Store};

    use super::*;
    use crate::tests::store;
    use crate::{Desk, Request, Themes, Wish, Work, agents};

    const HOME: &str = "/Users/pat/dry";

    fn with_a_computer(chosen: Machine) -> Machines {
        let computer = Known { home: HOME.into(), tilde: "/Users/pat".into(), has: "on the person's own computer, with python3.".into() };
        Machines { chosen, computer: Ok(computer), ..Machines::default() }
    }

    /// A request of `agent` in an app with these machines, in each of which every folder holds one
    /// file, named after the machine: its prompts, what it was asked, and the reply.
    fn worked(files: &Arc<dyn Store>, desk: &(Desk, Arc<Mutex<Vec<(Machine, Work)>>>), agent: &str, answers: &[&str]) -> Vec<String> {
        let tools = crate::toolbox(Arc::new(Mutex::new(Themes::of(Vec::new()))), &desk.0);
        let sent = pollster::block_on(crate::send(files, &tools, Arc::new(Scripted::new(answers.iter().copied())), agent, "go", &crate::Stop::default()));
        sent.steps.into_iter().filter(|(what, _)| what == "prompt").map(|(_, text)| text).collect()
    }

    fn desk_with(machines: Machines) -> (Desk, Arc<Mutex<Vec<(Machine, Work)>>>) {
        let (desk, mut wishes) = crate::desk::desk();
        desk.works_in(machines);
        let asked: Arc<Mutex<Vec<(Machine, Work)>>> = Arc::default();
        let heard = asked.clone();
        // It ends when the desk and all made with it are gone.
        std::thread::spawn(move || {
            while let Ok(Request { wish: Wish::Work(machine, work), answer, .. }) = pollster::block_on(wishes.recv()) {
                let name = machine.name();
                answer.give(Ok(Said::from(match &work {
                    Work::Look { folder, .. } if folder.ends_with("dev/new") => "{}".to_string(),
                    Work::Look { .. } => format!(r#"{{"tree":[{{"path":"{name}.txt","size":3}}]}}"#),
                    Work::Runs { .. } => format!(r#"{{"runs":[{{"name":"{name}","command":"hum-{name}","folder":"{HOME}/dev/ada","state":"running"}}]}}"#),
                    _ => "done".to_string(),
                })));
                heard.lock().unwrap().push((machine, work));
            }
        });
        (desk, asked)
    }

    fn with(files: &Arc<dyn Store>, name: &str, values: &[(&str, &str)]) {
        agents::make(files, name, "", "").unwrap();
        agents::settled(files, name, None).unwrap();
        values.iter().for_each(|(key, value)| agents::set(files, name, key, value).unwrap());
    }

    const LISTS: [&str; 2] = ["think [x]\nact [terminal.run(ls)]", "think [x]\nact [reply(ok)]"];

    #[test]
    fn an_agent_is_told_the_true_folder_and_works_in_the_machine_its_file_names() {
        let (files, desk) = (store(), desk_with(with_a_computer(Machine::Sandbox)));
        with(&files, "ada", &[("place", "computer"), ("folder", "~/dry/dev/ada")]);
        let prompts = worked(&files, &desk, "ada", &LISTS);
        assert!(prompts[1].contains("Your folder is /Users/pat/dry/dev/ada.") && prompts[1].contains("Runs commands on the person's own computer, with python3."), "{}", prompts[0]);
        assert!(!prompts.concat().contains("/home/user") && !prompts.concat().contains("Linux machine"), "{}", prompts[1]);
        assert!(desk.1.lock().unwrap().iter().all(|(machine, _)| *machine == Machine::Computer));
        assert!(desk.1.lock().unwrap().contains(&(Machine::Computer, Work::Run { folder: format!("{HOME}/dev/ada"), command: "ls".into(), by: "ada".into() })));
    }

    #[test]
    fn an_agent_whose_file_names_no_place_works_where_the_person_chose_for_all() {
        for chosen in Machine::EVERY {
            let (files, desk) = (store(), desk_with(with_a_computer(chosen)));
            with(&files, "ada", &[]);
            worked(&files, &desk, "ada", &LISTS);
            assert!(desk.1.lock().unwrap().iter().all(|(machine, _)| *machine == chosen), "{chosen:?}");
        }
    }

    #[test]
    fn a_computer_chosen_for_all_that_is_not_here_gives_way_to_the_sandbox_and_a_sandbox_never_to_the_computer() {
        let no_computer = Machines { chosen: Machine::Computer, ..Machines::default() };
        let (files, desk) = (store(), desk_with(no_computer));
        with(&files, "ada", &[]);
        worked(&files, &desk, "ada", &LISTS);
        assert!(desk.1.lock().unwrap().iter().any(|(machine, work)| *machine == Machine::Sandbox && matches!(work, Work::Run { .. })));

        let desk = desk_with(Machines { sandbox: Err("no Linux machine starts here".into()), ..with_a_computer(Machine::Sandbox) });
        let prompts = worked(&files, &desk, "ada", &LISTS);
        assert!(prompts[0].contains("no Linux machine starts here"), "{}", prompts[0]);
        assert_eq!(*desk.1.lock().unwrap(), []);
    }

    #[test]
    fn an_agent_of_a_place_that_is_not_here_is_told_why_and_works_nowhere_else() {
        let (files, desk) = (store(), desk_with(Machines { computer: Err("a page in a browser cannot run programs".into()), ..Machines::default() }));
        with(&files, "ada", &[("place", "computer")]);
        let prompts = worked(&files, &desk, "ada", &LISTS);
        assert!(prompts[1].contains("there is no folder to work in: a page in a browser cannot run programs"), "{}", prompts[0]);
        assert!(prompts[1].contains("error: a page in a browser cannot run programs"), "{}", prompts[1]);
        assert_eq!(*desk.1.lock().unwrap(), []);
    }

    #[test]
    fn a_folder_that_is_not_in_the_home_folder_is_refused_and_nothing_is_asked() {
        for folder in ["/etc", "~/Documents", "/Users/pat/dry-2/x", "dev/../../../etc"] {
            let (files, desk) = (store(), desk_with(with_a_computer(Machine::Computer)));
            with(&files, "ada", &[("folder", folder)]);
            let prompts = worked(&files, &desk, "ada", &LISTS);
            assert!(prompts[1].contains(&format!("error: folder: {folder} is not")), "{}", prompts[1]);
            assert_eq!(*desk.1.lock().unwrap(), []);
        }
    }

    #[test]
    fn two_agents_with_one_folder_name_in_two_machines_know_nothing_of_each_others() {
        let (files, desk) = (store(), desk_with(with_a_computer(Machine::Sandbox)));
        with(&files, "ada", &[("place", "computer"), ("folder", "dev/ada")]);
        with(&files, "bo", &[("place", "sandbox"), ("folder", "dev/ada")]);
        let (ada, bo) = (worked(&files, &desk, "ada", &LISTS), worked(&files, &desk, "bo", &LISTS));
        assert!(ada[1].contains("computer.txt") && !ada[1].contains("sandbox.txt"), "{}", ada[1]);
        assert!(bo[1].contains("sandbox.txt") && !bo[1].contains("computer.txt"), "{}", bo[1]);
        assert!(ada[1].contains("hum-computer") && !ada[1].contains("hum-sandbox"), "what runs in one is not told in the other");
        assert!(bo[1].contains("hum-sandbox") && !bo[1].contains("hum-computer"), "what runs in one is not told in the other");
    }

    #[test]
    fn a_new_agents_folder_is_looked_for_in_its_own_machine_alone() {
        let (files, desk) = (store(), desk_with(with_a_computer(Machine::Sandbox)));
        with(&files, "bo", &[("folder", "dev/new")]);
        agents::make(&files, "new", "", "").unwrap();
        agents::set(&files, "new", "place", "computer").unwrap();
        worked(&files, &desk, "new", &LISTS);
        // In the sandbox `dev/new` is another's: on the computer it is free.
        assert!(desk.1.lock().unwrap().contains(&(Machine::Computer, Work::Run { folder: format!("{HOME}/dev/new"), command: "ls".into(), by: "new".into() })));
    }

    #[test]
    fn one_on_a_team_works_where_its_maker_does_whatever_its_own_file_says() {
        let (files, desk) = (store(), desk_with(with_a_computer(Machine::Computer)));
        with(&files, "ada", &[("place", "sandbox")]);
        with(&files, "helper", &[("place", "computer"), ("team", "ada")]);
        worked(&files, &desk, "helper", &LISTS);
        assert!(desk.1.lock().unwrap().iter().all(|(machine, _)| *machine == Machine::Sandbox));
    }

    #[test]
    fn a_place_nobody_knows_is_not_kept_in_an_agents_file() {
        let files = store();
        with(&files, "ada", &[("place", "computer")]);
        assert!(agents::set(&files, "ada", "place", "moon").unwrap_err().to_string().contains("neither computer nor sandbox"));
        assert_eq!(agents::agent(&files, "ada").unwrap().place.as_deref(), Some("computer"));
    }

    /// A skill is opened in either place, so what only one of them has is said by that one.
    #[test]
    fn what_is_installed_is_told_by_the_machine_and_by_no_skill() {
        let skills = crate::kept::SHIPPED.iter().filter(|(name, _)| name.starts_with("skills/"));
        for (name, text) in skills {
            for only_there in ["is here", "are here", "there is no `npm`", "`node` is Bun", "52 MB", "packages can be reached", "no curl", "readline", "BusyBox"] {
                assert!(!text.contains(only_there), "{name}: {only_there}");
            }
        }
        for told in ["node is Bun", "there is no npm", "without readline"] {
            assert!(Known::sandbox().has.contains(told), "{told}");
        }
    }

    #[test]
    fn a_place_that_is_neither_of_the_two_is_told_and_never_taken_for_another() {
        assert_eq!(Machine::named(" computer "), Ok(Machine::Computer));
        assert_eq!(Machine::named("Computer").unwrap_err(), "place: \"Computer\" is neither computer nor sandbox");
        assert!(Machine::named("").is_err());
    }

    #[test]
    fn a_path_is_inside_a_folder_only_when_whole_names_match() {
        assert_eq!(inside("/a/dry/dev/x", "/a/dry"), Some("dev/x"));
        assert_eq!(inside("/a/dry", "/a/dry/"), Some(""));
        assert_eq!(inside("/a/dry-2/x", "/a/dry"), None);
    }
}
