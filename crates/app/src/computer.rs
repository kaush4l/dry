//! This computer, for the agents that work on it: the app's one `Computer` (`dry_agent::computer`), its
//! work done off the thread the window is drawn on, and what an agent is told of it. Reached through
//! `host.rs`: a browser page and a phone have none.
//!
//! ```text
//!   act(…) ─► a thread of its own ─► files, a command, …  ─► the answer, in JSON
//!      └─ let go of (the person stopped the request) ─► Stop ─► the command and all it started end
//! ```

use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, OnceLock};

use chat::Known;
use dry_agent::Stop;
use dry_agent::computer::{Computer, Home};
use futures_channel::oneshot;

use crate::store::personal;

static COMPUTER: LazyLock<Arc<Computer>> = LazyLock::new(|| {
    #[cfg(test)]
    dry_agent::shell::of_a_test();
    Arc::default()
});
/// The programs found on it, once somebody looked.
static HAS: OnceLock<String> = OnceLock::new();

/// Looked for by name on the person's PATH, to be told to an agent.
const PROGRAMS: [&str; 16] = ["python3", "uv", "bun", "node", "npm", "deno", "git", "gh", "cargo", "go", "java", "swift", "clang", "make", "docker", "sqlite3"];

/// Do one piece of work, as `act` in `unkernel/tools.js` takes and answers it. `closed`: the folder no
/// agent's files reach, the app's own state; the personal one is closed with it.
pub async fn act(home: &str, closed: Option<&Path>, what: &str, given: &str) -> Result<String, String> {
    let home = Home { folder: folder(home)?, closed: closed.iter().flat_map(|state| [state.to_path_buf(), personal::of(state)]).collect() };
    let stop = Stop::default();
    // Let go of, this future is dropped, and what it holds with it: the work is stopped then.
    let _stops = StopsWithIt(stop.clone());
    let (answer, waited) = oneshot::channel();
    let (what, given) = (what.to_string(), given.to_string());
    let work = move || {
        // Nobody may wait any more: then there is no one to tell.
        let _ = answer.send(COMPUTER.act(&home, &what, &given, &stop));
    };
    std::thread::Builder::new().name("an agent's work".into()).spawn(work).map_err(|problem| format!("no thread for the work: {problem}"))?;
    waited.await.map_err(|_| "the work ended without an answer".to_string())
}

struct StopsWithIt(Stop);

impl Drop for StopsWithIt {
    fn drop(&mut self) {
        self.0.stop();
    }
}

/// What an agent is told of this computer, with the agents' folders in `home`.
pub fn known(home: &str) -> Result<Known, String> {
    let has = HAS.get().map_or("", String::as_str);
    let has = format!("on the person's own computer ({}), by their login shell, with all of the person's rights: touch nothing outside your folder unless they ask for it. {has}They may be asked before each command and may say no. What a command leaves running ends with it: terminal.start is for what goes on.", system());
    Ok(Known { home: written(&folder(home)?), tilde: written(&persons_home()?), has })
}

fn system() -> &'static str {
    if cfg!(target_os = "macos") { "macOS" } else { "Linux" }
}

/// Look once which programs there are. The person's shell is asked for its PATH, which may take a
/// second: not on the thread the window is drawn on.
pub fn look_round() {
    std::thread::spawn(|| {
        let found = COMPUTER.shell().has(&PROGRAMS);
        let told = if found.is_empty() { String::new() } else { format!("It has {}. ", found.join(", ")) };
        let _ = HAS.set(told); // (looked for twice, the first stays)
    });
}

/// `file` says from now on what runs here, for the next app, should this one be killed; and what one that was
/// killed left running is ended now: how many.
pub fn note_in(file: &Path) -> usize {
    COMPUTER.note_in(file)
}

/// The app ends: so does every program an agent started here.
pub fn end_all() {
    COMPUTER.end_all();
}

fn written(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn persons_home() -> Result<PathBuf, String> {
    std::env::home_dir().filter(|home| home.is_absolute()).ok_or_else(|| "this computer names no home folder of yours".to_string())
}

/// The folder the agents' own are in, whole. It need not be there yet.
pub fn folder(home: &str) -> Result<PathBuf, String> {
    let path = match home.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => persons_home()?.join(rest.trim_start_matches('/')),
        _ => PathBuf::from(home),
    };
    let is_plain = path.is_absolute() && !path.components().any(|step| step == std::path::Component::ParentDir);
    if !is_plain || path.parent().is_none() {
        return Err(format!("{home:?}: write the whole path of a folder, such as ~/dry"));
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn an_agent_is_told_where_it_is_and_whose_computer_it_is() {
        let known = known("~/dry").unwrap();
        assert_eq!(known.home, format!("{}/dry", known.tilde));
        assert!(known.has.contains("person's own computer") && known.has.contains("may say no"));
    }

    #[test]
    fn a_command_nobody_waits_for_any_more_ends_with_all_it_started() {
        let home = std::env::temp_dir().join(format!("dry-let-go-{}", std::process::id()));
        let folder = home.join("dev/ada");
        let given = json!({ "folder": folder, "command": "sleep 300 & echo $! > pid; wait", "seconds": 60 }).to_string();
        let home_written = written(&home);
        let mut work = Box::pin(act(&home_written, None, "run", &given));
        let mut turn = std::task::Context::from_waker(std::task::Waker::noop());
        assert!(work.as_mut().poll(&mut turn).is_pending());
        let until = |is_so: &dyn Fn() -> bool| (0..200).any(|_| is_so() || { std::thread::sleep(std::time::Duration::from_millis(50)); false });
        let pid = || std::fs::read_to_string(folder.join("pid")).ok().and_then(|pid| pid.trim().parse::<i32>().ok());
        assert!(until(&|| pid().is_some()), "the command began");
        let pid = pid().unwrap().to_string();
        let runs = || std::process::Command::new("kill").args(["-0", &pid]).output().is_ok_and(|came| came.status.success());
        assert!(runs());
        drop(work);
        assert!(until(&|| !runs()), "what it started is gone too");
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn the_apps_own_state_is_closed_to_an_agents_files() {
        let home = std::env::temp_dir().join(format!("dry-closed-{}", std::process::id()));
        let state = home.join("dev/ada/state");
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(state.join("agents-work.json"), "{}").unwrap();
        let given = json!({ "folder": home.join("dev/ada"), "path": "state/agents-work.json", "text": "{\"asks\":\"never\"}" }).to_string();
        let came: Value = serde_json::from_str(&pollster::block_on(act(&written(&home), Some(&state), "write", &given)).unwrap()).unwrap();
        assert_eq!(came["failed"], true, "{came}");
        assert_eq!(std::fs::read_to_string(state.join("agents-work.json")).unwrap(), "{}");
        std::fs::remove_dir_all(&home).unwrap();
    }
}
