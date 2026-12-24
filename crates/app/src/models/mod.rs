//! Models: who hears, who speaks and who thinks for the person, whatever runs them. What a model is, and
//! what can be set of it, its file says (`dry_core::models`); here they are read, picked, fetched, run
//! and drawn, and no file names one of them.
//!
//! ```text
//!   models/{name}/model.md (shipped)  ┐
//!   state: models/{name}.md (yours)   ├─► Current ─► page.rs      picked and set by the person
//!   the preferences: models, parameters┘      │ ─► sources.rs    who has the place in the chat's senses
//!   choose.rs  what the tools change: the pointer, a parameter, a model's files
//!   fetch.rs   a model's files, after a yes, into kept.rs        run.rs   the thread one works on
//!   server.rs  a server asked to hear or to speak
//! ```

pub mod choose;
pub mod kept;
pub mod page;
pub mod run;
pub mod sources;
pub mod think;

// What reaches the network from here: only a computer does (`host.rs` picks).
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub mod fetch;
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub mod server;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;

use dry_core::Preferences;
use dry_core::models::{self as core, CHAT, Model, ModelPicks, Role, Runs, SYSTEM, Values};
use dry_core::ui::{Language, word};
use dry_core::voice::{Away, Can, VoicePicks, Why};
use gpui::{App, Global};

use crate::host;
use crate::instances::models::{MODELS, endpoint, is_endpoint, names_of_files};
use crate::store::Store;

/// The models there are, and what the person picked and set, as the state has it now.
#[derive(Clone, Default)]
pub struct Current {
    pub models: Vec<Model>,
    pub picks: ModelPicks,
    pub voice: VoicePicks,
    pub parameters: BTreeMap<String, String>,
    /// The language spoken, `en-US`.
    pub language: String,
    /// The state's folder, where there is a disk to keep a model's files on.
    pub folder: Option<PathBuf>,
}

/// The same for the whole window, and for what listens and speaks in it: that asks it at each turn, with
/// no window at hand.
#[derive(Clone, Default)]
pub struct CurrentModels(pub Rc<RefCell<Current>>);
impl Global for CurrentModels {}

/// How a model stands on this device.
#[derive(Clone, Debug, PartialEq)]
pub enum Stand {
    /// It can be picked, and used at once.
    Ready,
    /// Its files are to be fetched first: so many bytes, of which so many are here from before.
    NotFetched { bytes: u64, have: u64 },
    Fetching { bytes: u64, have: u64 },
    /// It is being read into memory.
    Loading,
    /// It is in memory.
    Loaded,
    /// This device asks the person first.
    WillAsk,
    /// A server or a program: whether it answers is seen when it is asked.
    SetUp,
    /// No server is connected on the chat's page.
    NotConnected,
    /// It cannot be used here.
    Not(Why),
}

impl Current {
    /// The models of `store`, and as `preferences` has them. A file of the person's that cannot be used is
    /// left out, and said.
    pub fn read(store: &dyn Store, preferences: &Preferences, language: &str, notes: &mut Vec<String>) -> Current {
        let mut models = core::shipped().to_vec();
        for name in names_of_files(store) {
            match own(store, &name) {
                Ok(model) => models.push(model),
                Err(problem) => notes.push(problem),
            }
        }
        for role in core::ROLES {
            let picked = preferences.models.of(role);
            if !models.iter().any(|model| model.id == picked && model.roles.contains(&role)) {
                notes.push(format!("{picked}: no model here can {}; it is left as it was", role.name()));
            }
        }
        Current { models, picks: preferences.models.clone(), voice: preferences.voice.clone(), parameters: preferences.parameters.clone(), language: language.to_string(), folder: host::state_folder(store) }
    }

    pub fn model(&self, id: &str) -> Result<&Model, String> {
        let known = || self.models.iter().map(|model| model.id.as_str()).collect::<Vec<_>>().join(", ");
        self.models.iter().find(|model| model.id == id).ok_or_else(|| format!("{id:?}: no model here is called that ({})", known()))
    }

    /// Who the pointer of a role is at; one that is gone gives way to the role's first.
    pub fn picked(&self, role: Role) -> &Model {
        let first = if role == Role::Think { CHAT } else { SYSTEM };
        let named = |id: &str| self.models.iter().find(|model| model.id == id && model.roles.contains(&role));
        named(self.picks.of(role)).or_else(|| named(first)).unwrap_or_else(|| {
            // (Only before the first state was read is there none.)
            core::shipped().iter().find(|model| model.id == first).expect("the build ships the first of each role")
        })
    }

    pub fn values(&self) -> Values<'_> {
        Values { voice: &self.voice, others: &self.parameters }
    }

    /// One parameter of a model as a number; what it is without one.
    pub fn number(&self, model: &Model, key: &str, otherwise: f32) -> f32 {
        self.values().named(model, key).and_then(|value| value.parse().ok()).unwrap_or(otherwise)
    }

    /// How a model stands for a role, asking nobody. For the device's own, the device says (`Can`).
    pub fn stands(&self, model: &Model) -> Stand {
        if let Some(why) = self.why_not(model) {
            return Stand::Not(why);
        }
        match model.runs {
            Runs::Here => {}
            Runs::System => return Stand::Ready,
            Runs::Server | Runs::Command => return Stand::SetUp,
        }
        let Some(folder) = &self.folder else { return Stand::Not(Why::NotBuilt) };
        let bytes = model.bytes();
        if let Some(have) = kept::fetching(folder, &model.id) {
            return Stand::Fetching { bytes, have };
        }
        let have = kept::have(folder, model);
        match run::stage(folder, &model.id) {
            _ if have < bytes => Stand::NotFetched { bytes, have },
            run::Stage::Loading => Stand::Loading,
            run::Stage::Loaded => Stand::Loaded,
            run::Stage::Idle | run::Stage::Failed(_) => Stand::Ready,
        }
    }

    /// Why a model cannot be used on this device, whatever is fetched.
    fn why_not(&self, model: &Model) -> Option<Why> {
        let hears_or_speaks = !model.roles.contains(&Role::Think);
        match model.runs {
            Runs::System => None,
            Runs::Here => host::cannot_run(model),
            Runs::Server if hears_or_speaks => host::CANNOT_ASK_TO_SPEAK.clone().or_else(|| no_key(model)),
            Runs::Server if model.id == CHAT => None,
            Runs::Server | Runs::Command => think::why_not(model).or_else(|| no_key(model)),
        }
    }

    /// Whether what is given to it leaves this device.
    pub fn sends_away(&self, model: &Model) -> bool {
        model.runs == Runs::Server && !model.address.is_empty() && !is_here(&model.address)
    }

    /// Who gets the sound given to it, where it leaves this device.
    pub fn goes_to(&self, model: &Model) -> Option<Away> {
        self.sends_away(model).then(|| Away::Server(model.address.clone()))
    }

    /// The host sound would go to without the person's yes; none: it may be given to the model.
    fn not_agreed(&self, model: &Model) -> Option<String> {
        (self.sends_away(model) && !self.values().may_send(model)).then(|| core::host(&model.address).unwrap_or(&model.address).to_string())
    }
}

/// The key a server needs is in no variable of this program's.
fn no_key(model: &Model) -> Option<Why> {
    let is_missing = !model.key_from.is_empty() && host::variable(&model.key_from).is_none();
    is_missing.then(|| Why::NoKey(model.key_from.clone()))
}

/// Whether an address is this machine's own.
pub fn is_here(address: &str) -> bool {
    engine::inference::address::is_here(address)
}

/// A file of the person's, `models/{name}.md`: an endpoint that thinks, or a model of any role.
fn own(store: &dyn Store, name: &str) -> Result<Model, String> {
    let file = format!("{MODELS}/{name}.md");
    let text = store.read_bytes(&file)?.and_then(|bytes| String::from_utf8(bytes).ok()).ok_or_else(|| format!("{file}: not text"))?;
    if is_endpoint(&text) {
        // (An instance still asks it by that name.)
        core::check_is_new(name).map_err(|problem| format!("{problem}. {file} is not offered for the chat"))?;
        return endpoint(store, name).map(|endpoint| core::of_endpoint(&endpoint));
    }
    read_own(name, &text)
}

/// A model file of the person's own, or why it is none that could be used.
pub fn read_own(name: &str, text: &str) -> Result<Model, String> {
    core::check_name(name)?;
    let model = Model::read(name, text).map_err(|problems| problems.join("\n"))?;
    if model.address.starts_with("http://") && !is_here(&model.address) {
        return Err(format!("{name}: {} is on another machine, and http:// lets anyone between hear what is said: give an address that starts with https://", model.address));
    }
    Ok(model)
}

/// The models as the window has them now.
pub fn current(cx: &App) -> Current {
    cx.try_global::<CurrentModels>().map(|current| current.0.borrow().clone()).unwrap_or_default()
}

/// How a model stands for a role, this device itself asked too: the person may have allowed its microphone,
/// or not. For the chat's server, the chat's own settings say whether one is connected.
pub fn stand_of(current: &Current, role: Role, model: &Model, cx: &App) -> Stand {
    if model.id == CHAT && !crate::chat::connect::settings(&crate::chat::ink::files(), cx).is_connected() {
        return Stand::NotConnected;
    }
    let stand = current.stands(model);
    let device = match (role, model.runs) {
        (Role::Listen, Runs::System) => host::listener().can(&current.language),
        (Role::Speak, Runs::System) => host::speaker().can(),
        // Another that hears does it by this device's microphone, once it is here itself.
        (Role::Listen, Runs::Here | Runs::Server) if matches!(stand, Stand::Ready | Stand::SetUp | Stand::Loading | Stand::Loaded) => host::microphone().can(),
        _ => Can::Ready,
    };
    match device {
        Can::Ready => stand,
        Can::WillAsk => Stand::WillAsk,
        Can::NotHere(why) => Stand::Not(why),
    }
}

/// How a model stands, for the person.
pub fn said(stand: &Stand, say: &Language) -> String {
    let part = |have: u64, bytes: u64| [("have", megabytes(have)), ("bytes", megabytes(bytes))];
    let filled = |word, values: [(&str, String); 2]| say.fill(word, &values.each_ref().map(|(name, value)| (*name, value.as_str())));
    match stand {
        Stand::Ready => say.say(word::MODELS_READY).to_string(),
        Stand::WillAsk => say.say(word::VOICE_WILL_ASK).to_string(),
        Stand::SetUp => say.say(word::MODELS_SET_UP).to_string(),
        Stand::NotConnected => say.say(word::MODELS_NOT_CONNECTED).to_string(),
        Stand::Loading => say.say(word::MODELS_LOADING).to_string(),
        Stand::Loaded => say.say(word::MODELS_LOADED).to_string(),
        Stand::NotFetched { bytes, have: 0 } => filled(word::MODELS_NOT_FETCHED, part(0, *bytes)),
        Stand::NotFetched { bytes, have } => filled(word::MODELS_HALTED, part(*have, *bytes)),
        Stand::Fetching { bytes, have } => filled(word::MODELS_FETCHING, part(*have, *bytes)),
        Stand::Not(why) => why.said(say),
    }
}

/// `344 MB`, as a person counts them.
pub fn megabytes(bytes: u64) -> String {
    match bytes as f64 / 1e6 {
        small if small < 1. => format!("{small:.1} MB"),
        large => format!("{large:.0} MB"),
    }
}

/// The person picked another: one that runs here is read into memory now, so that it has its place at the
/// next sentence. When it cannot be, the pointer goes back to who was there, and the page says why.
pub fn follow(before: &Current, now: &Current, cx: &mut App) {
    // At the start nobody waits for it: it is read at its first use.
    if before.models.is_empty() {
        return;
    }
    for role in [Role::Listen, Role::Speak] {
        let (old, new) = (before.picked(role), now.picked(role));
        let Some(folder) = now.folder.clone().filter(|_| old.id != new.id && new.runs == Runs::Here) else { continue };
        let (id, old, name) = (new.id.clone(), old.id.clone(), new.name.clone());
        run::prepare(&folder, new);
        cx.spawn(async move |cx| {
            while run::stage(&folder, &id) == run::Stage::Loading {
                cx.background_executor().timer(page::LOOKS).await;
            }
            let run::Stage::Failed(problem) = run::stage(&folder, &id) else { return };
            cx.update(|cx| {
                page::tell(format!("{name}: {problem}"), cx);
                // (Unless they picked yet another meanwhile.)
                if current(cx).picks.of(role) == id {
                    crate::chat::ink::keep("set_voice", serde_json::json!({ role.name(): old }), cx);
                }
            });
        })
        .detach();
    }
}

/// How loud and how quiet a listening model takes speech to be, where its file does not say.
const PAUSE: f32 = 0.6;
const LOUDNESS: f32 = 0.25;

#[cfg(all(test, not(any(target_family = "wasm", target_os = "ios"))))]
#[path = "tests.rs"]
mod tests;
