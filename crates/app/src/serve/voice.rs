//! The models that listen and speak on this machine, for the devices paired with it: a browser page has a microphone
//! and a loudspeaker, and starts no program, so it asks here (`dry_server::Voices` has the routes and who may).
//!
//! ```text
//!   a page's microphone ─► POST /v1/voice/hear ─► the plug picked here to listen ─► words, as they come
//!   a reply's sentence  ─► POST /v1/voice/say  ─► the model picked here to speak ─► its sound, while it is made
//! ```
//!
//! They are the ones the person picked on this machine, asked by the same threads as when somebody talks to it here
//! (`models/run.rs`): a page picks none and names none.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use dry_core::Preferences;
use dry_core::models::{Kind, Model, Role, Runs};
use dry_core::remote::{Code, HEARD_RATE, HearAsk, HeardThere, Lent, LentModel, Problem, SayAsk, packed, unpacked};
use dry_core::ui::LANGUAGES;
use dry_core::voice::{Live, Made, Say, Sound, Why};
use dry_server::{Piece, Voices};

use super::Shelf;
use crate::models::run::{self, Thread, ThreadHearsLive, ThreadSays};
use crate::models::sources::options;
use crate::models::{Current, Stand};
use crate::state;

/// How often one that speaks is asked for the next piece.
const LOOK: Duration = Duration::from_millis(10);

/// A device that sent nothing for so long is not listened to any more, and another may be.
const SILENT: Duration = Duration::from_secs(4);

pub struct ForPages {
    shelf: Arc<dyn Shelf>,
    /// One at a time: a model hears one voice.
    listens: Mutex<Option<Listening>>,
}

struct Listening {
    device: String,
    id: String,
    thread: Thread,
    asks: ThreadHearsLive,
    last: Instant,
}

/// One that is ready to be asked.
struct Ready {
    model: Model,
    thread: Thread,
    options: Vec<(String, String)>,
}

impl ForPages {
    pub fn new(shelf: Arc<dyn Shelf>) -> ForPages {
        ForPages { shelf, listens: Mutex::default() }
    }

    fn current(&self) -> Result<Current, Problem> {
        let store = self.shelf.open().map_err(internal)?;
        let preferences: Preferences = state::read_or_new(store.as_ref(), state::PREFERENCES);
        Ok(Current::read(store.as_ref(), &preferences, "en-US", &mut Vec::new()))
    }

    fn ready_for(&self, role: Role) -> Result<Ready, Problem> {
        let current = self.current()?;
        let model = lent_by(&current, role).ok_or_else(|| Problem::new(Code::NotFound, format!("No model is picked on this computer to {}.", role.name())))?.clone();
        let options = options(&current, &model);
        Ok(Ready { thread: run::thread(&current.folder.clone().unwrap_or_default(), &model, &options), model, options })
    }
}

/// Who is picked for a role, where it works for a device too: a program that hears as it is said to, and whoever
/// makes sound on this machine. (This machine's own voices are heard here alone, and a server is another's.)
fn lent_by(current: &Current, role: Role) -> Option<&Model> {
    let model = current.picked(role);
    let can = match role {
        Role::Listen => model.runs == Runs::Plug,
        _ => matches!(model.runs, Runs::Plug | Runs::Here),
    };
    (can && matches!(current.stands(model), Stand::Ready | Stand::Loading | Stand::Loaded)).then_some(model)
}

fn internal(why: String) -> Problem {
    Problem::new(Code::Internal, why)
}

fn failed(why: &Why) -> Problem {
    internal(why.said(&LANGUAGES[0]))
}

impl Voices for ForPages {
    fn lent(&self) -> Result<Lent, Problem> {
        let current = self.current()?;
        let lent = |role| lent_by(&current, role).map(|model| LentModel { name: model.name.clone(), languages: model.languages.clone() });
        Ok(Lent { hears: lent(Role::Listen), speaks: lent(Role::Speak), ..Lent::default() })
    }

    fn ready(&self) -> Result<(), Problem> {
        let current = self.current()?;
        for model in [Role::Listen, Role::Speak].into_iter().filter_map(|role| lent_by(&current, role)) {
            run::prepare(&current.folder.clone().unwrap_or_default(), model);
        }
        Ok(())
    }

    fn hear(&self, device: &str, ask: HearAsk) -> Result<HeardThere, Problem> {
        let sound = STANDARD.decode(&ask.sound).map_err(|_| Problem::new(Code::BadRequest, "The sound is no base64."))?;
        let mut listens = self.listens.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(language) = &ask.begin {
            if listens.as_ref().is_some_and(|now| now.device != device && now.last.elapsed() < SILENT) {
                return Err(Problem::new(Code::NotNow, "This computer listens to another device right now."));
            }
            let Ready { thread, options, .. } = self.ready_for(Role::Listen)?;
            let mut asks = ThreadHearsLive::new();
            asks.begin(&thread, language, options);
            *listens = Some(Listening { device: device.to_string(), id: ask.listening.clone(), thread, asks, last: Instant::now() });
        }
        let Some(now) = listens.as_mut().filter(|now| now.device == device && now.id == ask.listening) else {
            return Err(Problem::new(Code::Stale, "This computer does not listen to this any more. Begin again."));
        };
        now.last = Instant::now();
        if !sound.is_empty() {
            now.asks.more(&now.thread, Sound { samples: unpacked(&sound), rate: HEARD_RATE });
        }
        if ask.end {
            now.asks.end(&now.thread);
        }
        let came: Result<Vec<Live>, Why> = now.asks.came().into_iter().collect();
        if came.as_ref().map_or(true, |came| came.contains(&Live::Over)) {
            *listens = None;
        }
        came.map(|came| HeardThere { came: came.into_iter().map(Into::into).collect() }).map_err(|why| failed(&why))
    }

    fn say(&self, ask: SayAsk, gone: Arc<AtomicBool>) -> Result<Receiver<Piece>, Problem> {
        if ask.words.trim().is_empty() {
            return Err(Problem::new(Code::BadRequest, "There is nothing to say in it."));
        }
        let Ready { model, thread, options } = self.ready_for(Role::Speak)?;
        let options = at_speed(&model, options, ask.speed);
        let (tell, told) = channel();
        std::thread::spawn(move || {
            let mut asks = ThreadSays::new();
            asks.say(&thread, &Say { words: ask.words, language: ask.language, voice: None, speed: ask.speed, options });
            let mut is_first = true;
            // (Let go of, what it still makes is wanted by nobody, and it stops.)
            while !gone.load(Ordering::Relaxed) {
                let piece = match asks.made() {
                    None => {
                        std::thread::sleep(LOOK);
                        continue;
                    }
                    Some(Ok(Made::All)) => return,
                    Some(Ok(Made::Sound(sound))) => {
                        let rate = std::mem::take(&mut is_first).then(|| (sound.rate as u32).to_le_bytes());
                        Ok(rate.into_iter().flatten().chain(packed(&sound.samples)).collect())
                    }
                    Some(Err(why)) => Err(failed(&why)),
                };
                if tell.send(piece).is_err() {
                    return;
                }
            }
        });
        Ok(told)
    }
}

/// The speed the device asks for, where the model has one and it is another than its own; else as it is set here.
fn at_speed(model: &Model, mut options: Vec<(String, String)>, speed: f32) -> Vec<(String, String)> {
    let kind = model.parameters.iter().find(|one| one.key == "speed").map(|one| &one.kind);
    if let (Some(Kind::Number { least, most, .. }), true) = (kind, speed != 1.)
        && let Some((_, value)) = options.iter_mut().find(|(key, _)| key == "speed")
    {
        *value = speed.clamp(*least as f32, *most as f32).to_string();
    }
    options
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::store::shelf::InMemory;
    use dry_core::remote::Came;

    fn ask(listening: &str, begin: bool) -> HearAsk {
        HearAsk { listening: listening.into(), begin: begin.then(|| "en-US".to_string()), sound: STANDARD.encode(packed(&[0.; 160])), end: false }
    }

    fn with(models: &[(&str, &str, &str)], agreed: bool) -> ForPages {
        let shelf = Arc::new(InMemory::new());
        let store = shelf.open().unwrap();
        let mut preferences = Preferences::default();
        for (name, role, program) in models {
            let file = format!("One.\n\n## model\n- name: {name}\n- role: {role}\n- runs: plug\n- program: {program}\n- languages: en\n");
            store.write_bytes(&format!("models/{name}.md"), file.as_bytes()).unwrap();
            preferences.models.point(if *role == "listen" { Role::Listen } else { Role::Speak }, name);
            if agreed {
                preferences.parameters.insert(dry_core::models::kept_as(name, crate::models::AGREED), program.to_string());
            }
        }
        state::write(store.as_ref(), state::PREFERENCES, None, &preferences).unwrap();
        ForPages::new(shelf.clone())
    }

    #[test]
    fn a_program_is_lent_only_after_the_yes_to_its_line() {
        assert_eq!(with(&[("ears", "listen", "/bin/false")], false).lent().unwrap(), Lent::default());
        let lent = with(&[("ears", "listen", "/bin/false")], true).lent().unwrap();
        assert_eq!(lent.hears, Some(LentModel { name: "ears".into(), languages: vec!["en".into()] }));
        assert_eq!(lent.speaks, None, "this machine's own voice is heard on this machine");
    }

    #[test]
    fn nobody_is_heard_where_no_model_listens() {
        let here = with(&[], true);
        assert_eq!(here.hear("phone", ask("1", true)).unwrap_err().code, Code::NotFound);
        assert_eq!(here.say(SayAsk { words: "Hi".into(), language: "en-US".into(), speed: 1. }, Arc::default()).unwrap_err().code, Code::NotFound);
    }

    #[test]
    fn one_device_is_heard_at_a_time_and_only_in_the_listening_it_began() {
        // (`sleep` never says hello, so its words do not come: only who is heard is looked at.)
        let here = with(&[("ears", "listen", "/bin/sleep 5")], true);
        assert_eq!(here.hear("phone", ask("1", false)).unwrap_err().code, Code::Stale, "none began");
        assert!(here.hear("phone", ask("1", true)).unwrap().came.is_empty());
        assert_eq!(here.hear("tablet", ask("1", true)).unwrap_err().code, Code::NotNow);
        assert_eq!(here.hear("tablet", ask("1", false)).unwrap_err().code, Code::Stale, "nor into another's");
        assert!(here.hear("phone", ask("2", true)).is_ok(), "the same one may begin again");
        assert_eq!(here.hear("phone", ask("1", false)).unwrap_err().code, Code::Stale);
    }

    #[test]
    fn a_program_that_fails_is_said_and_the_next_may_begin() {
        let here = with(&[("ears", "listen", "/bin/false")], true);
        let mut heard = here.hear("phone", ask("1", true));
        for _ in 0..500 {
            if heard.is_err() {
                break;
            }
            std::thread::sleep(LOOK);
            heard = here.hear("phone", ask("1", false));
        }
        assert_eq!(heard.unwrap_err().code, Code::Internal);
        assert!(here.hear("tablet", ask("1", true)).is_ok());
        assert_eq!(Came::from(Live::Over), Came::Over);
    }
}
