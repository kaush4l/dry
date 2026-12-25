//! now.rs: what each quest does at this moment, seen by every window. The window that does the work has it
//! at hand (`chat::quest::moment`), and writes it down for the others: in one small file that no reload
//! listens to, seldom, and with its time.
//!
//! ```text
//!   Moments ─► Now::here ─► the page of this window, each second
//!                  └─► Writes::keep ─► at most every 3 s, and every 20 s while it stays the same ─► now.json
//!                                                                                                     │
//!   another window: Now::read ◄───────────────────────────────────────────────────────────────────────┘
//!       older than a minute? ─► what goes on is not known
//! ```

use std::collections::BTreeMap;

use chat::job::InTurn;
use chat::quest::moment::{AtOnce, Does, Moment, Moments};
use serde::{Deserialize, Serialize};

/// How soon it is written again, in seconds: once it changed, and while it stays as it was.
const AGAIN: i64 = 3;
const STILL: i64 = 20;
/// How old it may be, in seconds, before it says nothing of this moment.
const OLD: i64 = 60;

/// One who works on a quest at this moment.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Doing {
    pub moment: Moment,
    /// Whom it waits for before it may change the app, in words for the person.
    pub waits: Option<String>,
}

impl Doing {
    /// Its model answers it, or a command of its runs.
    pub fn is_at_work(&self) -> bool {
        self.waits.is_none() && self.moment.does != Does::WaitsForModel
    }
}

/// One quest at this moment: who works on it, by the item, and why another waits for its turn.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Goes {
    pub at: BTreeMap<String, Doing>,
    pub in_turn: Option<InTurn>,
}

impl Goes {
    /// What the one with this chat does.
    pub fn of(&self, chat: &str) -> Option<&Doing> {
        self.at.values().find(|doing| doing.moment.chat == chat)
    }
}

/// What goes on, as it was at a moment.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Now {
    /// When, in seconds as computers count them.
    at: i64,
    quests: BTreeMap<String, Goes>,
    /// It is from the file, so it is a few seconds old.
    #[serde(skip)]
    is_read: bool,
}

impl Now {
    /// As this window, which does the work, has it.
    pub fn here(moments: &Moments, waits: impl Fn(&str, &str) -> Option<String>) -> Now {
        let goes = |(name, all): (String, AtOnce)| {
            let at = all.at.into_iter().map(|(item, moment)| (item.clone(), Doing { moment, waits: waits(&name, &item) })).collect();
            (name, Goes { at, in_turn: all.in_turn })
        };
        Now { at: clock(), quests: moments.all().into_iter().map(goes).collect(), is_read: false }
    }

    /// As the window that does the work wrote it last.
    pub fn read(place: &Place) -> Now {
        let read = place.read().and_then(|text| serde_json::from_str::<Now>(&text).ok()).unwrap_or_default();
        Now { is_read: true, ..read }
    }

    /// What this quest does; none where nobody works on it, or that is not known any more.
    pub fn of(&self, quest: &str) -> Option<&Goes> {
        self.quests.get(quest).filter(|_| self.is_known())
    }

    pub fn is_known(&self) -> bool {
        !self.is_read || clock() - self.at <= OLD
    }

    /// The time of what another window wrote: `14:21`.
    pub fn as_of(&self) -> Option<String> {
        let at = chrono::DateTime::from_timestamp(self.at, 0).filter(|_| self.is_read && self.at > 0)?;
        Some(at.with_timezone(&chrono::Local).format("%H:%M").to_string())
    }

    /// Known for an hour, for the pictures: they take longer than it is known.
    #[cfg(all(test, not(target_family = "wasm")))]
    pub fn for_long(self) -> Now {
        Now { at: self.at + 3600, ..self }
    }

    /// Everybody in it does this since so many seconds ago, and something was heard of their models then.
    #[cfg(all(test, not(target_family = "wasm")))]
    pub fn all_do(&mut self, does: Does, words: Option<&str>, seconds: i64) {
        let since = (super::sample::now() - chrono::Duration::seconds(seconds)).to_rfc3339();
        for doing in self.quests.values_mut().flat_map(|goes| goes.at.values_mut()) {
            doing.moment = Moment { does: does.clone(), since: since.clone(), heard: words.map(|_| since.clone()), words: words.map(str::to_string), ..doing.moment.clone() };
        }
    }

    /// Everybody in it waits for another.
    #[cfg(all(test, not(target_family = "wasm")))]
    pub fn waits(&mut self, whom: &str) {
        self.quests.values_mut().flat_map(|goes| goes.at.values_mut()).for_each(|doing| doing.waits = Some(whom.to_string()));
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn of_a_sample(quests: BTreeMap<String, Goes>, is_read: bool) -> Now {
        Now { at: clock(), quests, is_read }
    }
}

fn clock() -> i64 {
    chrono::Local::now().timestamp()
}

/// What was written last.
#[derive(Default)]
pub struct Writes(Now);

impl Writes {
    /// Writes it down, where it is time to.
    pub fn keep(&mut self, now: &Now, place: &Place) {
        let since = now.at - self.0.at;
        let is_due = if now.quests == self.0.quests { since >= STILL && !now.quests.is_empty() } else { since >= AGAIN || now.quests.is_empty() };
        if is_due {
            // (Another window then says that it is not known, which is so.)
            let _ = place.write(&serde_json::to_string(now).expect("words and numbers are JSON"));
            self.0 = now.clone();
        }
    }
}

/// Where it is written: beside the state and not in it, so that no reload hears of it.
#[cfg(not(target_family = "wasm"))]
pub struct Place(Option<std::path::PathBuf>);

#[cfg(not(target_family = "wasm"))]
impl Place {
    pub fn of(store: &dyn crate::store::Store) -> Place {
        Place(crate::host::state_folder(store).map(|folder| folder.join("now.json")))
    }

    fn read(&self) -> Option<String> {
        std::fs::read_to_string(self.0.as_ref()?).ok()
    }

    /// Whole or not at all: another window may read it at this moment.
    fn write(&self, text: &str) -> std::io::Result<()> {
        let Some(file) = &self.0 else { return Ok(()) };
        let new = file.with_extension("json.new");
        std::fs::write(&new, text)?;
        std::fs::rename(new, file)
    }
}

/// In a browser every tab has the same small storage.
#[cfg(target_family = "wasm")]
pub struct Place;

#[cfg(target_family = "wasm")]
impl Place {
    const KEY: &str = "dry-now";

    pub fn of(_: &dyn crate::store::Store) -> Place {
        Place
    }

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }

    fn read(&self) -> Option<String> {
        Place::storage()?.get_item(Place::KEY).ok().flatten()
    }

    fn write(&self, text: &str) -> Result<(), wasm_bindgen::JsValue> {
        Place::storage().map_or(Ok(()), |storage| storage.set_item(Place::KEY, text))
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;

    fn doing(does: Does) -> BTreeMap<String, Goes> {
        let moment = Moment { chat: "tea.1".into(), does, since: String::new(), heard: None, words: None, last: None };
        [("tea".to_string(), Goes { at: [("tea-1.1".to_string(), Doing { moment, waits: None })].into(), in_turn: None })].into()
    }

    #[test]
    fn it_is_written_seldom_and_read_with_its_time_until_it_is_old() {
        let folder = std::env::temp_dir().join(format!("dry-now-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let place = Place(Some(folder.join("now.json")));
        let mut writes = Writes::default();
        let mut keep = |at: i64, does: Option<Does>| {
            let now = Now { at, quests: does.map(doing).unwrap_or_default(), is_read: false };
            writes.keep(&now, &place);
            Now::read(&place).at == at
        };
        let began = clock();
        assert!(keep(began, Some(Does::IsAnswered)));
        assert!(!keep(began + 1, Some(Does::WaitsForModel)), "it changed, a second later");
        assert!(keep(began + AGAIN, Some(Does::WaitsForModel)));
        assert!(!keep(began + AGAIN + 10, Some(Does::WaitsForModel)), "it is as it was");
        assert!(keep(began + AGAIN + STILL, Some(Does::WaitsForModel)));
        assert!(Now::read(&place).of("tea").is_some_and(|goes| goes.of("tea.1").is_some_and(|doing| !doing.is_at_work())));
        assert!(Now::read(&place).as_of().is_some());
        assert!(keep(began + AGAIN + STILL + 1, None), "nothing goes on: said at once");
        assert!(Now::read(&place).of("tea").is_none());
        let old = Now { at: began - OLD - 1, quests: doing(Does::IsAnswered), is_read: true };
        assert!(!old.is_known() && old.of("tea").is_none() && old.as_of().is_some());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
