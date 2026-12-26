//! here.rs: what there is of a mission beside its record, on the computer that works on it: its folder, what it runs,
//! the pictures taken in it, and what whoever works on it does at this moment.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use chat::folder::Run;
use chat::mission::{Agent, Mission};
use chat::quest::moment::Moment;
use dry_core::ui::Language;

use super::files::{Folder, here};
use super::missions::Around;
use crate::hosting::missions as host;
use crate::instances::pictures;
use crate::store::Store;

/// How long an answer about what runs holds: to ask costs the system a look at every port.
const HOLDS: Duration = Duration::from_millis(1500);

/// What was found to run for each mission, and when; none while it is asked.
static RUNS: LazyLock<Mutex<BTreeMap<String, (Instant, Vec<Run>)>>> = LazyLock::new(Mutex::default);

pub struct Computer {
    /// The app's state, and the folder the missions' folders are in, as the settings have it; none where there is none.
    state: Option<PathBuf>,
    home: Option<(String, PathBuf)>,
    left_out: Vec<String>,
    say: &'static Language,
}

impl Computer {
    pub fn of(store: &dyn Store, say: &'static Language) -> Computer {
        let home = crate::place::wish(store).ok().and_then(|wish| Some((wish.home.clone(), crate::host::computers_home(&wish.home).ok()?)));
        let left_out = store.agents().map(|files| chat::mission::cycle::managing(&files).left_out).unwrap_or_default();
        Computer { state: store.state_folder().map(PathBuf::from), home, left_out: left_out.split(',').map(|name| name.trim().to_string()).collect(), say }
    }

    /// Where one works, and how that was before: all, or the copy of one who works apart.
    fn sides(&self, mission: &Mission, agent: Option<&Agent>) -> Option<(PathBuf, PathBuf)> {
        let whole = self.home.as_ref()?.1.join(&mission.folder);
        let copies = PathBuf::from(format!("{}.copies", whole.display()));
        Some(match agent.filter(|agent| agent.has_copy) {
            Some(agent) => (copies.join(&agent.name).join("own"), copies.join(&agent.name).join("from")),
            None => (whole, copies.join(chat::mission::before(&mission.name))),
        })
    }
}

/// What runs for this one is asked anew at the next look.
pub fn runs_changed(mission: &str) {
    RUNS.lock().unwrap_or_else(PoisonError::into_inner).remove(mission);
}

impl Around for Computer {
    fn moment(&self, mission: &str, agent: &str) -> Option<Moment> {
        host::moment(mission, agent)
    }

    fn folder(&self, mission: &Mission, agent: Option<&Agent>) -> Folder {
        self.sides(mission, agent).map(|(now, before)| here::folder(&now, Some(&before), &self.left_out)).unwrap_or_default()
    }

    fn texts(&self, mission: &Mission, agent: Option<&Agent>, file: &str) -> (Option<String>, Option<String>) {
        self.sides(mission, agent).map(|(now, before)| (here::text(&before, file), here::text(&now, file))).unwrap_or_default()
    }

    fn runs(&self, mission: &Mission) -> Vec<Run> {
        if let Some((_, runs)) = RUNS.lock().unwrap_or_else(PoisonError::into_inner).get(&mission.name).filter(|(at, _)| at.elapsed() < HOLDS) {
            return runs.clone();
        }
        let (Some(state), Some((home, _))) = (&self.state, &self.home) else { return Vec::new() };
        let runs = host::runs(state, home, mission).unwrap_or_default();
        RUNS.lock().unwrap_or_else(PoisonError::into_inner).insert(mission.name.clone(), (Instant::now(), runs.clone()));
        runs
    }

    fn picture(&self, mission: &Mission) -> Option<(String, String)> {
        let folder = self.home.as_ref()?.1.join(&mission.folder);
        let place = pictures::Place { id: format!("mission:{}", mission.name), at: pictures::At::Here { folder, since: None } };
        place.look_here();
        let (newest, _) = pictures::records(&place.id, self.say);
        newest.first().map(|one| (one.words("source").to_string(), one.words("about").to_string()))
    }
}
