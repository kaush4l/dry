//! Who has the place in the chat's senses: the pointer in the preferences says who, and here that becomes a
//! listener or a speaker of this device's, of this app's own or of a server's. The chat holds a slot
//! (`dry_core::voice::Slot`) and never knows which one runs.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use dry_core::models::{Model, Role, Runs};
use dry_core::voice::{Away, Can, Hears, HearsBy, HearsLive, Listener, ListenerSlot, Live, LiveBy, Made, Say, Says, SaysBy, Sound, Sources, Speaker, SpeakerSlot, Voice, Why};

use super::run::{self, Stage, Thread, ThreadHears, ThreadHearsLive, ThreadSays};
use super::{Current, LOUDNESS, PAUSE, Stand};
use crate::host;

type Shared = Rc<RefCell<Current>>;

/// The listener of whoever is picked, now and after another is.
pub fn listener(current: Shared) -> Box<dyn Listener> {
    Box::new(ListenerSlot::new(Box::new(Of { current, role: Role::Listen }), host::listener()))
}

pub fn speaker(current: Shared) -> Box<dyn Speaker> {
    Box::new(SpeakerSlot::new(Box::new(Of { current, role: Role::Speak })))
}

/// The voices of a model, for the person to pick from; none: the source itself has to be asked (`voice.rs`
/// knows the device's), or takes any name.
pub fn voices(model: &Model) -> Vec<Voice> {
    let voice = |file: &dry_core::models::File| Voice { id: file.name.clone(), name: file.name.clone(), language: file.language.clone() };
    model.files.iter().filter(|file| file.part == "voice").map(voice).collect()
}

struct Of {
    current: Shared,
    role: Role,
}

impl Of {
    fn id(&self) -> String {
        self.current.borrow().picked(self.role).id.clone()
    }

    fn is_ready(&self, id: &str) -> bool {
        let current = self.current.borrow();
        let is_here = current.model(id).is_ok_and(|model| matches!(model.runs, Runs::Here | Runs::Plug));
        let stage = current.folder.as_ref().filter(|_| is_here).map(|folder| run::stage(folder, id));
        !matches!(stage, Some(Stage::Loading | Stage::Failed(_)))
    }

    fn is_of_device(&self, id: &str) -> bool {
        self.current.borrow().model(id).is_ok_and(|model| model.runs == Runs::System)
    }

    fn asked(&self, id: &str) -> Asked {
        Asked { current: self.current.clone(), id: id.to_string() }
    }
}

impl Sources<dyn Listener> for Of {
    fn picked(&self) -> String {
        self.id()
    }

    fn is_ready(&self, id: &str) -> bool {
        Of::is_ready(self, id)
    }

    fn make(&self, id: &str) -> Box<dyn Listener> {
        if self.is_of_device(id) {
            return host::listener();
        }
        if self.current.borrow().model(id).is_ok_and(|model| model.runs == Runs::Plug) {
            return Box::new(LiveBy::new(host::microphone(), hears_live(self.current.clone(), id)));
        }
        Box::new(HearsBy::new(host::microphone(), hears(self.current.clone(), id)))
    }
}

impl Sources<dyn Speaker> for Of {
    fn picked(&self) -> String {
        self.id()
    }

    fn is_ready(&self, id: &str) -> bool {
        Of::is_ready(self, id)
    }

    fn make(&self, id: &str) -> Box<dyn Speaker> {
        if self.is_of_device(id) {
            return host::speaker();
        }
        Box::new(SaysBy::new(Box::new(ModelSays { of: self.asked(id), asks: ThreadSays::new() }), host::loudspeaker()))
    }
}

/// One model, as the state has it at the time it is asked: what the person set of it since counts.
struct Asked {
    current: Shared,
    id: String,
}

impl Asked {
    fn with<R>(&self, what: impl FnOnce(&Current, &Model) -> R) -> Option<R> {
        let current = self.current.borrow();
        current.model(&self.id).ok().map(|model| what(&current, model))
    }

    fn can(&self, language: Option<&str>) -> Can {
        let can = self.with(|current, model| match current.stands(model) {
            Stand::Not(why) => Can::NotHere(why),
            Stand::NotFetched { .. } | Stand::Fetching { .. } => Can::NotHere(Why::NotFetched(model.name.clone())),
            _ if !current.may_run(model) => Can::NotHere(Why::Failed(ANOTHER_PROGRAM.into())),
            _ if language.is_some_and(|language| !model.knows(language)) => Can::NotHere(Why::NotThisLanguage(named(language.unwrap_or_default()))),
            _ => Can::Ready,
        });
        can.unwrap_or(Can::NotHere(Why::NotFetched(self.id.clone())))
    }

    /// All that is set of it, by its own keys.
    fn options(&self) -> Vec<(String, String)> {
        self.with(options).unwrap_or_default()
    }

    /// The thread it works on, which a server is given its parameters by; none: it may not run.
    fn thread(&self) -> Option<Thread> {
        self.with(|current, model| {
            if !current.may_run(model) {
                return None;
            }
            let values = options(current, model);
            // (A server needs no folder: it is only what tells one state's threads from another's.)
            let folder = current.folder.clone().unwrap_or(PathBuf::new());
            Some(run::thread(&folder, model, &values))
        })
        .flatten()
    }
}

/// The person said yes to one program, and the file names another now.
const ANOTHER_PROGRAM: &str = "its file names another program than the one you picked: pick it again";

pub fn options(current: &Current, model: &Model) -> Vec<(String, String)> {
    model.parameters.iter().map(|one| (one.key.clone(), current.values().of(model, one))).collect()
}

/// The same of one that hears while something is said.
pub fn hears_live(current: Shared, id: &str) -> Box<dyn HearsLive> {
    Box::new(ModelHearsLive { of: Asked { current, id: id.to_string() }, asks: ThreadHearsLive::new(), refused: None })
}

struct ModelHearsLive {
    of: Asked,
    asks: ThreadHearsLive,
    refused: Option<Why>,
}

impl ModelHearsLive {
    fn ask(&mut self, what: impl FnOnce(&mut ThreadHearsLive, &Thread)) {
        match self.of.thread() {
            Some(thread) => what(&mut self.asks, &thread),
            None => self.refused = Some(Why::Failed(ANOTHER_PROGRAM.into())),
        }
    }
}

impl HearsLive for ModelHearsLive {
    fn can(&self, language: &str) -> Can {
        self.of.can(Some(language))
    }

    fn goes_to(&self) -> Option<Away> {
        self.of.with(Current::goes_to).flatten()
    }

    fn begin(&mut self, language: &str) {
        let options = self.of.options();
        self.ask(|asks, thread| asks.begin(thread, language, options));
    }

    fn more(&mut self, sound: Sound) {
        self.ask(|asks, thread| asks.more(thread, sound));
    }

    fn end(&mut self) {
        self.ask(|asks, thread| asks.end(thread));
    }

    fn came(&mut self) -> Vec<Result<Live, Why>> {
        let came = self.asks.came();
        came.into_iter().chain(self.refused.take().map(Err)).collect()
    }

    fn forget(&mut self) {
        self.refused = None;
        self.asks.forget();
    }
}

/// What a model makes of the sound a microphone gives.
pub fn hears(current: Shared, id: &str) -> Box<dyn Hears> {
    Box::new(ModelHears { of: Asked { current, id: id.to_string() }, asks: ThreadHears::new(), refused: Vec::new() })
}

fn named(language: &str) -> String {
    dry_core::voice::LANGUAGES.iter().find(|(code, _)| *code == language).map_or(language, |(_, name)| name).to_string()
}

struct ModelHears {
    of: Asked,
    asks: ThreadHears,
    /// Phrases that were given to nobody, each with why.
    refused: Vec<Why>,
}

impl Hears for ModelHears {
    fn can(&self, language: &str) -> Can {
        self.of.can(Some(language))
    }

    fn goes_to(&self) -> Option<Away> {
        self.of.with(Current::goes_to).flatten()
    }

    fn cut(&self) -> (f32, f32) {
        self.of.with(|current, model| (current.number(model, "quiet", PAUSE), current.number(model, "loudness", LOUDNESS))).unwrap_or((PAUSE, LOUDNESS))
    }

    fn hear(&mut self, phrase: Sound, language: &str) {
        // The person is asked before a dictation begins. But its file may name another server since: the
        // rest of what they say does not go there.
        if let Some(server) = self.of.with(Current::not_agreed).flatten() {
            return self.refused.push(Why::NotAgreed(server));
        }
        if let Some(thread) = self.of.thread() {
            self.asks.hear(&thread, phrase, language);
        }
    }

    fn heard(&mut self) -> Vec<Result<String, Why>> {
        self.refused.drain(..).map(Err).chain(self.asks.heard()).collect()
    }

    fn forget(&mut self) {
        self.refused.clear();
        self.asks.forget();
    }
}

struct ModelSays {
    of: Asked,
    asks: ThreadSays,
}

impl Says for ModelSays {
    fn can(&self) -> Can {
        self.of.can(None)
    }

    fn voices(&self) -> Vec<Voice> {
        self.of.with(|_, model| voices(model)).unwrap_or_default()
    }

    fn say(&mut self, what: &Say) {
        if let Some(thread) = self.of.thread() {
            self.asks.say(&thread, &Say { options: self.of.options(), ..what.clone() });
        }
    }

    fn expect(&mut self, what: &Say) {
        if let Some(thread) = self.of.thread() {
            self.asks.expect(&thread, &Say { options: self.of.options(), ..what.clone() });
        }
    }

    fn made(&mut self) -> Option<Result<Made, Why>> {
        self.asks.made()
    }

    fn forget(&mut self) {
        self.asks.forget();
    }
}
