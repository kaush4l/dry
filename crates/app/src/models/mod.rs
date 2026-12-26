//! Models: who hears, who speaks and who thinks for the person, whatever runs them. What a model is, and
//! what can be set of it, its file says (`dry_core::models`); here they are read, picked, fetched, run
//! and drawn, and no file names one of them.
//!
//! ```text
//!   models/{name}/model.md (shipped)  ┐
//!   state: models/{name}.md (yours)   ├─► Current ─► page.rs      the page Models: picked and set by the person
//!   the preferences: models, parameters┘      │ ─► chip.rs       who answers here, and another in two presses
//!                                             │ ─► sources.rs    who has the place in the chat's senses
//!   add.rs     one way to add: what is looked for, typed and found, and the file it becomes (look.rs, file.rs)
//!   swap.rs    what a swap does to work that goes on, asked or said
//!   keys.rs    the keys typed, each for its address        programs.rs   the programs on this computer
//!   carry.rs   the chat's one model of before, once, into a file
//!   choose.rs  what the tools change: the pointer, a parameter, a model's files
//!   fetch.rs   a model's files, after a yes, into kept.rs        run.rs   the thread one works on
//!   server.rs  a server asked to hear or to speak     plug.rs   a program of the person's that does (docs/plugs.md)
//! ```

pub mod add;
pub mod carry;
pub mod chip;
pub mod choose;
pub mod file;
pub mod kept;
pub mod keys;
pub mod look;
pub mod page;
pub mod paired;
pub mod programs;
pub mod run;
pub mod sources;
pub mod swap;
pub mod think;

// What reaches the network from here: only a computer does (`host.rs` picks).
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub mod fetch;
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub mod held;
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub mod plug;
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub mod server;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;

use dry_core::Preferences;
use dry_core::engine::Endpoint;
use dry_core::models::{self as core, Model, ModelPicks, Role, Runs, SYSTEM, Values};
use dry_core::ui::{Language, Word, word};
use dry_core::voice::{Away, Can, VoicePicks, Why};
use engine::inference::length::{self, Length, Told};
use gpui::{App, Global};

use crate::host;
use crate::instances::models::{MODELS, endpoint, names_of_files};
use crate::store::Store;

/// The models there are, and what the person picked and set, as the state has it now.
#[derive(Clone, Default)]
pub struct Current {
    pub models: Vec<Model>,
    /// Those of them that think, as their files say how each is asked.
    pub endpoints: BTreeMap<String, Endpoint>,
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
    /// The person types its key, and it is not at hand.
    WantsKey,
    /// It is a program, and the person has not said yes to its line, or it has another now.
    WantsYes,
    /// It thinks for no agent, or not here.
    ThinksNot(Word),
    /// It cannot be used here.
    Not(Why),
}

impl Current {
    /// The models of `store`, and as `preferences` has them. A file of the person's that cannot be used is
    /// left out, and said.
    pub fn read(store: &dyn Store, preferences: &Preferences, language: &str, notes: &mut Vec<String>) -> Current {
        let mut now = Current { models: core::shipped().iter().filter(|model| core::shipped_endpoint(&model.id).is_none()).cloned().collect(), picks: preferences.models.clone(), voice: preferences.voice.clone(), parameters: preferences.parameters.clone(), language: language.to_string(), folder: host::state_folder(store), ..Current::default() };
        let theirs = names_of_files(store);
        // A program the app knows is a model once the person uses it, unless a file of theirs has its name.
        let used = core::presets().iter().filter(|preset| programs::CAN_BE_RUN && !preset.only_steps && !theirs.contains(&preset.name) && now.agreed(preset));
        used.cloned().collect::<Vec<_>>().into_iter().for_each(|preset| now.add(preset));
        for name in theirs {
            match own(store, &name) {
                Ok(Own::Thinks(endpoint)) => now.add(endpoint),
                Ok(Own::Hears(model)) => now.models.push(model),
                Err(problem) => notes.push(problem),
            }
        }
        for role in core::ROLES {
            let picked = preferences.models.of(role);
            // (Until one was picked to think, nobody does, and nothing is wrong.)
            let is_picked = role != Role::Think || preferences.models.think.is_some();
            if is_picked && !now.models.iter().any(|model| model.id == picked && model.roles.contains(&role)) {
                notes.push(format!("{picked}: no model here can {}; it is left as it was", role.name()));
            }
        }
        now
    }

    /// One more that thinks.
    pub fn add(&mut self, endpoint: Endpoint) {
        self.models.push(core::of_endpoint(&endpoint));
        self.endpoints.insert(endpoint.name.clone(), endpoint);
    }

    /// How one that thinks is asked.
    pub fn endpoint(&self, id: &str) -> Option<&Endpoint> {
        self.endpoints.get(id)
    }

    /// It could think, and waits for the person's yes to its line.
    pub fn wants_yes(&self, id: &str) -> bool {
        self.endpoint(id).is_some_and(|endpoint| endpoint.program.is_some() && think::why_not(endpoint).is_none() && !self.agreed(endpoint))
    }

    /// Whether a program may be started: the person said yes to its whole line, and to no other.
    pub fn agreed(&self, endpoint: &Endpoint) -> bool {
        let yes = self.parameters.get(&core::kept_as(&endpoint.name, AGREED));
        endpoint.program.as_ref().is_some_and(|program| yes.is_some_and(|yes| *yes == program.line()))
    }

    /// The same of a plug: picking it was the yes, to the line its file had then. Every other model may.
    pub fn may_run(&self, model: &Model) -> bool {
        model.runs != Runs::Plug || self.parameters.get(&core::kept_as(&model.id, AGREED)) == Some(&model.program)
    }

    /// How much one that thinks holds, and who says so.
    pub fn length(&self, id: &str) -> Option<Length> {
        let endpoint = self.endpoint(id)?;
        let set = self.values().named(self.model(id).ok()?, "context").and_then(|tokens| tokens.parse().ok());
        let says = length::heard(&endpoint.address, &endpoint.model).into_iter().chain(endpoint.says_holds.map(|holds| holds as usize)).min();
        Some(Told { set, says, file: endpoint.holds.map(|holds| holds as usize) }.length())
    }

    pub fn model(&self, id: &str) -> Result<&Model, String> {
        let known = || self.models.iter().map(|model| model.id.as_str()).collect::<Vec<_>>().join(", ");
        self.models.iter().find(|model| model.id == id).ok_or_else(|| format!("{id:?}: no model here is called that ({})", known()))
    }

    /// Who the pointer of a role is at. To hear and to speak, one that is gone gives way to this device; to think
    /// it does not: then nobody does, as another would cost, or send what is said elsewhere, unasked.
    pub fn picked(&self, role: Role) -> &Model {
        let named = |id: &str| self.models.iter().find(|model| model.id == id && model.roles.contains(&role) && self.may_run(model));
        if role == Role::Think {
            return named(self.picks.of(role)).unwrap_or(core::nobody());
        }
        named(self.picks.of(role)).or_else(|| named(SYSTEM)).unwrap_or_else(|| {
            // (Only before the first state was read is there none.)
            core::shipped().iter().find(|model| model.id == SYSTEM).expect("the build ships the first of each role")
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
        if let Some(why) = self.endpoint(&model.id).and_then(think::why_not) {
            return Stand::ThinksNot(why);
        }
        if let Some(why) = self.why_not(model) {
            return Stand::Not(why);
        }
        match model.runs {
            Runs::Here => {}
            Runs::System => return Stand::Ready,
            Runs::Command if self.wants_yes(&model.id) => return Stand::WantsYes,
            Runs::Server | Runs::Command => return Stand::SetUp,
            Runs::Plug => {
                return match run::stage(&self.folder.clone().unwrap_or_default(), &model.id) {
                    run::Stage::Loading => Stand::Loading,
                    run::Stage::Loaded => Stand::Loaded,
                    run::Stage::Idle | run::Stage::Failed(_) => Stand::Ready,
                };
            }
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
            Runs::Plug if host::IS_A_PAGE => Some(Why::NotInAPage("It is a program, and a page starts none.".into())),
            Runs::Plug => host::CANNOT_START_A_PLUG.clone(),
            Runs::Server if hears_or_speaks => host::CANNOT_ASK_TO_SPEAK.clone().or_else(|| no_key(model)),
            Runs::Server | Runs::Command => no_key(model),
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

/// One thinks, by a server at this address, for a test of who asks it.
#[cfg(all(test, not(target_family = "wasm")))]
pub fn stands_in(address: &str, cx: &mut App) {
    let endpoint = Endpoint::read("local", &format!("Here.\n\n## endpoint\n- api: chat\n- address: {address}\n- model: m\n")).unwrap();
    let mut current = Current { models: core::shipped().to_vec(), ..Current::default() };
    current.add(endpoint);
    current.picks.think = Some("local".into());
    cx.set_global(CurrentModels(Rc::new(RefCell::new(current))));
}

/// No model was ever picked to think: someone new.
pub fn is_new_here(store: &dyn Store) -> bool {
    crate::state::read_or_new::<Preferences>(store, crate::state::PREFERENCES).models.think.is_none()
}

/// The setting that keeps the person's yes to a program: its whole line, as it was then.
pub const AGREED: &str = "agreed";

/// What a file of the person's, `models/{name}.md`, is.
enum Own {
    Thinks(Endpoint),
    Hears(Model),
}

fn own(store: &dyn Store, name: &str) -> Result<Own, String> {
    let file = format!("{MODELS}/{name}.md");
    let text = store.read_bytes(&file)?.and_then(|bytes| String::from_utf8(bytes).ok()).ok_or_else(|| format!("{file}: not text"))?;
    if core::is_endpoint(&text) {
        core::check_is_new(name).map_err(|problem| format!("{problem}. {file} is not offered"))?;
        return endpoint(store, name).map(Own::Thinks);
    }
    read_own(name, &text).map(Own::Hears)
}

/// What a model is called, for the person: its file may name a word of the app's.
pub fn called(model: &Model, say: &Language) -> String {
    shown(&model.name, say)
}

/// The same of what it is.
pub fn about(model: &Model, say: &Language) -> String {
    shown(&model.about, say)
}

/// Words of a model's file as they are shown: those of the language, where the file names them by their key.
pub fn shown(words: &str, say: &Language) -> String {
    say.of(words).unwrap_or(words).to_string()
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
/// or not. The key of one that thinks may have to be typed again.
pub fn stand_of(current: &Current, role: Role, model: &Model, cx: &App) -> Stand {
    if current.endpoint(&model.id).is_some_and(|endpoint| endpoint.asks_key && think::why_not(endpoint).is_none() && !keys::held(&endpoint.address, cx).is_set()) {
        return Stand::WantsKey;
    }
    let stand = current.stands(model);
    let device = match (role, model.runs) {
        (Role::Listen, Runs::System) => host::listener().can(&current.language),
        (Role::Speak, Runs::System) => host::speaker().can(),
        // Another that hears does it by this device's microphone, once it is here itself.
        (Role::Listen, Runs::Here | Runs::Server | Runs::Plug) if matches!(stand, Stand::Ready | Stand::SetUp | Stand::Loading | Stand::Loaded) => host::microphone().can(),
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
        Stand::WantsKey => say.say(word::MODELS_WANTS_KEY).to_string(),
        Stand::WantsYes => say.say(word::MODELS_WANTS_YES).to_string(),
        Stand::Loading => say.say(word::MODELS_LOADING).to_string(),
        Stand::Loaded => say.say(word::MODELS_LOADED).to_string(),
        Stand::NotFetched { bytes, have: 0 } => filled(word::MODELS_NOT_FETCHED, part(0, *bytes)),
        Stand::NotFetched { bytes, have } => filled(word::MODELS_HALTED, part(*have, *bytes)),
        Stand::Fetching { bytes, have } => filled(word::MODELS_FETCHING, part(*have, *bytes)),
        Stand::ThinksNot(why) => say.say(*why).to_string(),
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
        let Some(folder) = now.folder.clone().filter(|_| old.id != new.id && matches!(new.runs, Runs::Here | Runs::Plug)) else { continue };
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
