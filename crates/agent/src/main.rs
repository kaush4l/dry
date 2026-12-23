//! dry-agent: runs one engine in one folder, from a terminal.
//!
//! ```text
//!   dry-agent --model local.md --folder work --say "Fix the spelling in notes.txt."
//! ```
//!
//! Without `--model`, the endpoint file is the one the engine's `## model`
//! names, looked for as `state/models/<name>.md` from the folder the
//! program is started in.
//!
//! This file only reads the arguments and wires the parts together; each
//! part is in its own file (see `lib.rs`) and tested there. What the person
//! sees and types is in `front.rs`. Every failure is one sentence on the
//! error output, and the program ends with a non-zero code.

use dry_agent::approver::{Always, Approver, AskInTerminal};
use dry_agent::arguments::{self, Arguments};
use dry_agent::clock;
use dry_agent::disk::{DiskFolder, HOSTS_OWN};
use dry_agent::front;
use dry_agent::host::Host;
use dry_agent::machine::NativeMachine;
use dry_agent::stepper::{Direct, Stepper};
use dry_agent::saved::{self, InFile};
use dry_agent::sealed::Sealed;
use dry_agent::stop::Stop;
use dry_agent::toolbox::toolbox;
use dry_agent::transport::Http;
use dry_core::engine::{Agent, Endpoint, Engine, Toolbox};
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    match start() {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}

/// Read the arguments, build the host, and talk.
fn start() -> Result<(), String> {
    let arguments = arguments::read(&given_words())?;
    let folder = DiskFolder::open(&arguments.folder)?;
    let engine = engine(arguments.engine.as_deref())?;
    let model = arguments::model_file(arguments.model.as_deref(), engine.model.as_deref())?;
    keep_steering_files_out(&folder, &arguments, &model)?;
    // Nobody here sets the flag: Ctrl-C ends this program, and with it the
    // command or the model call under way. The flag is for an app's stop button.
    let stop = Stop::new();
    let toolbox = toolbox(folder.top(), stop.clone());
    let agent = agent(engine, &model, &arguments, &toolbox)?;
    let run = saved::open(&arguments.run, &agent.engine.name)?;
    let keeper = InFile { file: arguments.run.clone() };
    let stepper = stepper(&arguments)?;
    // The tools take effect on this machine, in the folder: its files, and
    // the commands the person allows.
    let machine = NativeMachine::new(folder, stop.clone());
    // The engine's artifacts are shown to the model from that folder, and a
    // clock among them reads this computer's time.
    let mut host = Host::new(agent, toolbox, stepper, Box::new(Http::new(stop)), Box::new(machine), Box::new(keeper), run).with_clock(clock::now);
    let mut approver: Box<dyn Approver> = if arguments.yes { Box::new(Always(true)) } else { Box::new(AskInTerminal) };

    // A run carried on may be in the middle of something: finish that first.
    front::carry_on(&mut host, approver.as_mut())?;
    match &arguments.say {
        Some(words) => front::talk(&mut host, approver.as_mut(), words),
        None => front::converse(&mut host, approver.as_mut()),
    }
}

/// The words the program was started with, after its own name. A word that
/// is not valid text is read as near as it can be, instead of stopping the
/// program.
fn given_words() -> Vec<String> {
    let mut given = Vec::new();
    for word in std::env::args_os().skip(1) {
        given.push(word.to_string_lossy().to_string());
    }
    given
}

/// Refuse to start when a file that steers the engine is inside its folder.
/// The engine's `write` does not ask the person, so it could change them:
/// the engine's file (its instructions), the model's file (where the key is
/// sent), the sealed instance file (the engine itself), or the run's file
/// outside the host's own `.dry` folder.
fn keep_steering_files_out(folder: &DiskFolder, arguments: &Arguments, model: &Path) -> Result<(), String> {
    let mut steering = vec![model];
    if let Some(engine) = &arguments.engine {
        steering.push(engine.as_path());
    }
    if let Some(sealed) = &arguments.sealed {
        steering.push(sealed.as_path());
    }
    for file in steering {
        if folder.holds(file) {
            return Err(format!("{}: keep this file outside the folder the engine works in; the engine could change it.", file.display()));
        }
    }
    let run_folder = arguments.run.parent().unwrap_or(Path::new("."));
    let in_hosts_own = run_folder.file_name().is_some_and(|name| name.eq_ignore_ascii_case(HOSTS_OWN));
    if folder.holds(run_folder) && !in_hosts_own {
        return Err(format!("{}: keep the run's file in {HOSTS_OWN}/ or outside the folder the engine works in.", arguments.run.display()));
    }
    Ok(())
}

/// Who runs the engine's steps: the sealed instance file given with
/// `--sealed`, opened and checked now; or, without it, the engine built
/// into this program.
fn stepper(arguments: &Arguments) -> Result<Box<dyn Stepper>, String> {
    match &arguments.sealed {
        Some(file) => Ok(Box::new(Sealed::open(file)?)),
        None => Ok(Box::new(Direct)),
    }
}

/// The engine: from the file given with `--engine`, else the helper
/// engine carried inside this program.
fn engine(given: Option<&Path>) -> Result<Engine, String> {
    let (name, text) = match given {
        Some(file) => (name_of(file), text_of(file)?),
        None => ("helper".to_string(), arguments::HELPER.to_string()),
    };
    Engine::read(&name, &text).map_err(|problems| problems.join("\n"))
}

/// The agent from the engine and the endpoint's file.
fn agent(engine: Engine, model: &Path, arguments: &Arguments, toolbox: &Toolbox) -> Result<Agent, String> {
    let model_text = text_of(model)?;
    let mut endpoint = Endpoint::read(&name_of(model), &model_text).map_err(|problems| problems.join("\n"))?;
    if let Some(api) = &arguments.api {
        endpoint = endpoint.speaking(api)?;
    }
    Agent::new(engine, &toolbox.cards(), endpoint)
}

/// A file's text, or a sentence saying why it cannot be read.
fn text_of(file: &Path) -> Result<String, String> {
    std::fs::read_to_string(file).map_err(|problem| format!("{}: cannot be read: {problem}.", file.display()))
}

/// A file's name without its folder and `.md`: the name an engine or an
/// endpoint is known by.
fn name_of(file: &Path) -> String {
    file.file_stem().map(|stem| stem.to_string_lossy().to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// The arguments for a run kept in `run`, everything else as given.
    fn with_run(folder: &Path, run: &Path) -> Arguments {
        let given = ["--folder", &folder.to_string_lossy(), "--run", &run.to_string_lossy()].map(String::from);
        arguments::read(&given).unwrap()
    }

    #[test]
    fn a_run_file_in_a_folder_not_yet_made_inside_the_work_folder_is_refused() {
        // A folder of this test's own under the system's temporary folder.
        let top = std::env::temp_dir().join(format!("dry-agent-{}-main-run-file", std::process::id()));
        let _ = fs::remove_dir_all(&top);
        fs::create_dir_all(top.join("work")).unwrap();
        let folder = DiskFolder::open(&top.join("work")).unwrap();
        let model = top.join("model.md");

        let not_yet_made = with_run(&top.join("work"), &top.join("work/sub/run.json"));
        let refused = keep_steering_files_out(&folder, &not_yet_made, &model).unwrap_err();
        assert!(refused.contains("keep the run's file in .dry/"), "{refused}");
        // The host's own folder, not made yet either, and a place outside, are fine.
        assert!(keep_steering_files_out(&folder, &with_run(&top.join("work"), &top.join("work/.dry/run.json")), &model).is_ok());
        assert!(keep_steering_files_out(&folder, &with_run(&top.join("work"), &top.join("run.json")), &model).is_ok());
        let _ = fs::remove_dir_all(&top);
    }

    /// Without `--engine`, the helper carried inside runs, from any folder;
    /// a file given still decides, and one that cannot be read is named.
    #[test]
    fn the_helper_carried_inside_runs_unless_an_engine_file_is_given() {
        assert_eq!(engine(None).map(|engine| engine.name), Ok("helper".to_string()));
        let missing = engine(Some(Path::new("/no/such/mine.md"))).unwrap_err();
        assert!(missing.starts_with("/no/such/mine.md: cannot be read"), "{missing}");
    }
}
