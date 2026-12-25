//! voice.rs: what the app knows of hearing and speaking beside the chat's box, which uses them
//! (`chat/voice.rs`): the settings in force, the voices this device has, and the mark that
//! it listens. The logic is the core's (`dry_core::voice`); which system does it, `host.rs` says.

use std::rc::Rc;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use dry_core::Record;
use dry_core::models::{Kind, Model, Runs};
use dry_core::ui::word;
use dry_core::voice::{BY_LANGUAGE, Settings, Voice, same_tongue};
use gpui::{AnyElement, App, Global, InteractiveElement as _, IntoElement as _, ParentElement as _, Role, StatefulInteractiveElement as _, Styled as _, Window};
use gpui_component::button::Button;
use gpui_component::{Sizable as _, h_flex};

use crate::chat::ink::Ink;
use crate::view::CurrentSource;

// What `dry --check-senses` says: a browser has no terminal to say it in.
#[cfg(not(target_family = "wasm"))]
pub mod check;

/// How the app hears and speaks now, as the preferences say it.
pub struct CurrentVoice(pub Settings);
impl Global for CurrentVoice {}

/// Set while a box listens for the wake word: how to stop it, and the page the box is on. Every other page
/// says so (`view.rs`).
pub struct Listening(pub Option<Rc<dyn Fn(&mut Window, &mut App)>>, pub &'static str);
impl Global for Listening {}

/// The mark that it listens, on every page but the one whose box listens, which says it there.
pub fn mark(cx: &App) -> Option<AnyElement> {
    let Listening(stop, page) = cx.try_global::<Listening>()?;
    let (stop, page) = (stop.clone()?, *page);
    if cx.try_global::<CurrentSource>().is_some_and(|source| &*source.0.name == page) {
        return None;
    }
    let ink = Ink::of(cx);
    let wake = cx.try_global::<CurrentVoice>().map(|current| current.0.wake.clone()).unwrap_or_default();
    let words = ink.say.fill(word::VOICE_WAITING, &[("wake", &wake)]);
    let button = Button::new("stop-listening").label(ink.say.say(word::VOICE_STOP_LISTENING)).xsmall().on_click(move |_, window, cx| stop(window, cx));
    let pill = h_flex().id("listening").role(Role::Status).aria_label(words.clone()).gap(ink.gap[1]).px(ink.inset[1]).py(ink.inset[0]).rounded(ink.round).border_1().border_color(ink.accent).bg(ink.surface).text_color(ink.ink);
    Some(pill.child(ink.note(words)).child(button).into_any_element())
}

/// When the voices are asked for, in seconds after the start: a browser has them a moment later.
const ASKS_AT: [u64; 3] = [0, 1, 4];

/// Find out which voices there are, beside the drawing, and show them once they are known.
pub fn begin(cx: &mut App) {
    cx.spawn(async move |cx| {
        for seconds in ASKS_AT {
            cx.background_executor().timer(Duration::from_secs(seconds)).await;
            // On a computer it takes a moment; a browser has one thread for all of it.
            #[cfg(not(target_family = "wasm"))]
            let voices = cx.background_executor().spawn(async { crate::host::speaker().voices() }).await;
            #[cfg(target_family = "wasm")]
            let voices = crate::host::speaker().voices();
            if know(voices) {
                cx.update(|cx| {
                    if let Err(problem) = crate::reload(cx) {
                        crate::report(&format!("the voices could not be shown: {problem}"));
                    }
                });
            }
        }
    })
    .detach();
}

/// The voices this device has, as they were last asked for. (A browser has none at first, and a Mac
/// takes a moment, so the pages show what is known.)
static KNOWN: Mutex<Vec<Voice>> = Mutex::new(Vec::new());

/// Keep the voices there are. True: they are others than before.
pub fn know(voices: Vec<Voice>) -> bool {
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let is_new = *known != voices;
    *known = voices;
    is_new
}

/// The names of a model's voices that are known, for the language spoken: the device's own are those last
/// asked for, another model's its file names.
pub fn known_of(model: &Model, language: &str) -> Vec<String> {
    let all = match model.runs {
        Runs::System => KNOWN.lock().unwrap_or_else(PoisonError::into_inner).clone(),
        _ => crate::models::sources::voices(model),
    };
    all.into_iter().filter(|voice| same_tongue(&voice.language, language)).map(|voice| voice.name).collect()
}

/// The names to pick from when `voice` is set of a model, the one picked always among them; none: it lets
/// nobody set its voice, or it takes a name that is known only to who runs it.
pub fn names_of(model: &Model, language: &str, picked: &str) -> Vec<String> {
    let known = match model.parameters.iter().find(|one| one.key == "voice").map(|one| &one.kind) {
        Some(Kind::Voice) => known_of(model, language),
        Some(Kind::OneOf(all)) => all.clone(),
        _ => return Vec::new(),
    };
    if known.is_empty() && model.runs != Runs::System {
        return Vec::new();
    }
    let mut names: Vec<String> = known.into_iter().chain(Some(picked.to_string()).filter(|picked| !picked.is_empty())).collect();
    names.sort();
    names.dedup();
    names
}

/// The record of the object `voice`, for the settings page.
pub fn record(settings: &Settings, speaks_as_the_app: bool) -> Record {
    let language = if speaks_as_the_app { BY_LANGUAGE } else { settings.language_name() };
    let values = [
        ("language", language.to_string()),
        ("voice", settings.voice.clone().unwrap_or(BY_LANGUAGE.to_string())),
        ("speed", settings.speed.to_string()),
        ("wake-word", settings.wake.clone()),
        ("silence", settings.silence.as_secs_f32().to_string()),
        ("mending", if settings.mends { "on" } else { "off" }.to_string()),
    ];
    Record { id: "voice".to_string(), values: values.map(|(name, value)| (name.to_string(), value)).to_vec() }
}

/// Neither is built for this system: each says so.
#[cfg_attr(any(target_os = "macos", target_family = "wasm"), allow(dead_code))]
pub struct NotBuilt;

mod not_built {
    use dry_core::voice::{Away, Can, Heard, Listen, Listener, Loudspeaker, Microphone, Said, Say, Sound, Speaker, Voice, Why};

    use super::NotBuilt;

    impl Microphone for NotBuilt {
        fn can(&self) -> Can {
            Can::NotHere(Why::NotBuilt)
        }
        fn open(&mut self) -> Result<(), Why> {
            Err(Why::NotBuilt)
        }
        fn sound(&mut self) -> Result<Sound, Why> {
            Err(Why::NotBuilt)
        }
        fn close(&mut self) {}
    }

    impl Loudspeaker for NotBuilt {
        fn can(&self) -> Can {
            Can::NotHere(Why::NotBuilt)
        }
        fn play(&mut self, _: &Sound) -> Result<(), Why> {
            Err(Why::NotBuilt)
        }
        fn add(&mut self, _: &Sound) -> Result<(), Why> {
            Err(Why::NotBuilt)
        }
        fn is_playing(&self) -> bool {
            false
        }
        fn stop(&mut self) {}
    }

    impl Listener for NotBuilt {
        fn can(&self, _: &str) -> Can {
            Can::NotHere(Why::NotBuilt)
        }
        fn goes_to(&self, _: &str) -> Option<Away> {
            None
        }
        fn start(&mut self, _: &Listen) -> Result<(), Why> {
            Err(Why::NotBuilt)
        }
        fn heard(&mut self) -> Vec<Heard> {
            Vec::new()
        }
        fn stop(&mut self) {}
    }

    impl Speaker for NotBuilt {
        fn can(&self) -> Can {
            Can::NotHere(Why::NotBuilt)
        }
        fn voices(&self) -> Vec<Voice> {
            Vec::new()
        }
        fn say(&mut self, _: &Say) -> Result<(), Why> {
            Err(Why::NotBuilt)
        }
        fn said(&mut self) -> Vec<Said> {
            Vec::new()
        }
        fn stop(&mut self) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_voice_picked_is_offered_even_when_the_device_does_not_name_it() {
        let settings = Settings { voice: Some("Ada".into()), ..Settings::default() };
        let of = |id: &str| dry_core::models::shipped().iter().find(|model| model.id == id).unwrap();
        assert!(names_of(of("system"), "en-US", "Ada").contains(&"Ada".to_string()));
        assert_eq!(names_of(of("kokoro"), "en-GB", ""), ["Heart"], "only those that know the language");
        let server = |more: &str| Model::read("mouth", &format!("S.\n\n## model\n- name: M\n- role: speak\n- runs: server\n- api: speech\n- address: http://127.0.0.1:9/v1\n- model: m\n{more}")).unwrap();
        let voice = |kind: &str| server(&format!("\n## parameter\n- key: voice\n- name: Voice\n- about: Who\n- kind: {kind}\n"));
        assert_eq!(names_of(&server(""), "en-US", ""), Vec::<String>::new(), "it lets nobody set one");
        assert_eq!(names_of(&voice("voice"), "en-US", "alloy"), Vec::<String>::new(), "only its server knows them: the name is typed");
        assert_eq!(names_of(&voice("one-of\n- choices: nova, alloy"), "en-US", ""), ["alloy", "nova"]);
        assert_eq!(record(&settings, true).values[1].1, "Ada");
    }
}
