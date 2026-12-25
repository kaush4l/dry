//! Hearing and speaking: the two abstracts the app works with, and all that is decided over them.
//! No system's type is named here, and no clock is read: a test gives the words, the level and the
//! time, and drives everything a microphone would.
//!
//! ```text
//!   Listener ──► Heard ──► hearing.rs   off, dictating, waiting for the wake word, taking a command
//!   (a system's)              │ Do::Put      ──► draft.rs    the words in the box, and what may be mended
//!                             │ Do::Mend     ──► mend.rs     what the model is asked, and what of its answer counts
//!                             └ Do::Command  ──► sent
//!   the reply ──► spoken.rs   its sentences, without code ──► talker.rs ──► Speaker (a system's)
//!
//!   wake.rs      finds the wake word in loosely recognised text
//!   turns.rs     joins the results of recognition tasks that follow one another (a Mac's listener)
//!   settings.rs  what the person chose
//!   senses.rs    all of it together, for a page to draw
//!   slot.rs      whoever is picked to hear or speak, and how another takes its place
//!   by_model.rs  a listener and a speaker made of a model and a device; phrases.rs cuts what it hears,
//!                sound.rs is sound as numbers
//! ```

mod by_model;
mod draft;
mod hearing;
mod live;
mod mend;
mod phrases;
mod senses;
mod settings;
mod slot;
pub mod sound;
mod spoken;
mod talker;
mod turns;
mod wake;
mod word_list;
mod worker;

pub use by_model::{Hears, HearsBy, Loudspeaker, Made, Microphone, Says, SaysBy};
pub use draft::{Draft, Move, ToMend};
pub use hearing::{Do, Hearing, State};
pub use live::{HearsLive, Live, LiveBy};
pub use mend::{mended, request};
pub use senses::{LEVELS, Senses};
pub use settings::{BY_LANGUAGE, LANGUAGES, SILENCE, SPEED, Settings, VoicePicks};
pub use slot::{ListenerSlot, Slot, Sources, SpeakerSlot};
pub use sound::Sound;
pub use spoken::sentences;
pub use talker::Talker;
pub use turns::{GIVES_AGAIN, Turns, WAITS_FOR_THE_LAST};
pub use worker::{Hear, HearLive, Part, Speak, Worker};

use crate::ui::{Language, Word, word};

/// Whether something can be done here now. Asking asks nobody else: no question of the system's
/// comes up.
#[derive(Clone, Debug, PartialEq)]
pub enum Can {
    Ready,
    /// The system asks the person first, once.
    WillAsk,
    NotHere(Why),
}

/// Why something cannot be done, or stopped. Each has its sentence in `ui/words/`.
#[derive(Clone, Debug, PartialEq)]
pub enum Why {
    /// This system has no listener, or no speaker, in this app yet.
    NotBuilt,
    /// A Mac ends a program that asks for the microphone and is no app in a folder of its own.
    NotAnApp,
    /// The same for an app that does not say what it wants it for: the key it lacks.
    NotSaid(String),
    /// The browser has no recogniser, or no voice.
    NotInThisBrowser,
    /// The page is not on an address the browser trusts.
    NotTrusted,
    MicrophoneOff,
    RecognitionOff,
    NoMicrophone,
    /// The language is not recognised on this computer, and the sound is not sent elsewhere.
    NotThisLanguage(String),
    NoVoice,
    /// The recogniser is at the browser's maker, and was not reached.
    NotReached,
    /// The model picked is not on this device: its files were never fetched, or are gone.
    NotFetched(String),
    /// The variable of the environment that is to hold a server's key holds none.
    NoKey(String),
    /// The person did not say yes to the sound going to this server.
    NotAgreed(String),
    /// The model is not run inside a page, or not asked from one, for this reason of its file's: a sentence, or the
    /// key of one in the app's words.
    NotInAPage(String),
    /// What the system said.
    Failed(String),
}

impl Why {
    /// The person, or the system for them, said no: it is here, and could be allowed.
    pub fn is_a_refusal(&self) -> bool {
        matches!(self, Why::MicrophoneOff | Why::RecognitionOff)
    }

    /// The sentence for the person.
    pub fn said(&self, language: &Language) -> String {
        let (words, given): (Word, &str) = match self {
            Why::NotBuilt => (word::VOICE_NOT_BUILT, ""),
            Why::NotAnApp => (word::VOICE_NOT_AN_APP, ""),
            Why::NotSaid(key) => (word::VOICE_NOT_SAID, key),
            Why::NotInThisBrowser => (word::VOICE_NOT_IN_THIS_BROWSER, ""),
            Why::NotTrusted => (word::VOICE_NOT_TRUSTED, ""),
            Why::MicrophoneOff => (word::VOICE_MICROPHONE_OFF, ""),
            Why::RecognitionOff => (word::VOICE_RECOGNITION_OFF, ""),
            Why::NoMicrophone => (word::VOICE_NO_MICROPHONE, ""),
            Why::NotThisLanguage(name) => (word::VOICE_NOT_THIS_LANGUAGE, name),
            Why::NoVoice => (word::VOICE_NO_VOICE, ""),
            Why::NotReached => (word::VOICE_NOT_REACHED, ""),
            Why::NotFetched(name) => (word::VOICE_NOT_FETCHED, name),
            Why::NoKey(variable) => (word::VOICE_NO_KEY, variable),
            Why::NotAgreed(server) => (word::VOICE_NOT_AGREED, server),
            Why::NotInAPage(reason) => (word::VOICE_NOT_IN_A_PAGE, language.of(reason).unwrap_or(reason)),
            Why::Failed(problem) => (word::VOICE_FAILED, problem),
        };
        language.fill(words, &[("given", given)])
    }
}

/// What a listener is asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Listen {
    /// `en-US`.
    pub language: String,
    /// Words to expect, which no dictionary may have: the wake word.
    pub expects: Vec<String>,
    /// It listens for as long as the person leaves it on, for the wake word: not a dictation.
    pub is_long: bool,
    /// The dictation was stopped a moment ago and goes on: its last words may not have come, and are
    /// still wanted.
    pub goes_on: bool,
}

/// Who gets the sound, where it leaves this device to be recognised.
#[derive(Clone, Debug, PartialEq)]
pub enum Away {
    /// The maker of the browser.
    Maker,
    /// The server at this address.
    Server(String),
}

impl Away {
    /// What the person is asked before the first sound goes there.
    pub fn asked(&self, language: &Language) -> String {
        match self {
            Away::Maker => language.say(word::VOICE_SENDS_AWAY).to_string(),
            Away::Server(address) => language.fill(word::VOICE_SENDS_TO, &[("server", crate::models::host(address).unwrap_or(address))]),
        }
    }
}

/// What comes of listening.
#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    /// How loud it is now, 0 to 1.
    Level(f32),
    /// The words of the phrase being said, whole each time. Final: they change no more, and the next
    /// ones are another phrase's.
    Words { words: String, is_final: bool },
    /// More was said, and its words come once those before them are whole.
    HeldBack,
    /// Nothing more comes. None: it was asked to stop.
    Ended(Option<Why>),
}

/// Turns what is said into words. (A trait: a Mac's, a browser's, and a test's, which reads a script.)
pub trait Listener {
    fn can(&self, language: &str) -> Can;

    /// Where the sound goes to be recognised; none: it stays on this device. The person is asked before it
    /// goes.
    fn goes_to(&self, language: &str) -> Option<Away>;

    /// The same two of what listens for the wake word (`Listen::is_long`), where that is another.
    fn can_always(&self, language: &str) -> Can {
        self.can(language)
    }
    fn always_goes_to(&self, language: &str) -> Option<Away> {
        self.goes_to(language)
    }

    /// Listen from now on. While it listens already it begins anew: nothing said before comes any more,
    /// unless what is asked for goes on (`Listen::goes_on`).
    fn start(&mut self, ask: &Listen) -> Result<(), Why>;

    /// What came since this was last asked, in order.
    fn heard(&mut self) -> Vec<Heard>;

    /// Close the microphone. What was said until now may still come, then `Ended`.
    fn stop(&mut self);
}

/// A voice of this device.
#[derive(Clone, Debug, PartialEq)]
pub struct Voice {
    /// What the system knows it by.
    pub id: String,
    /// What the person knows it by, unlike any other's.
    pub name: String,
    /// `en-US`.
    pub language: String,
}

/// Words to say aloud.
#[derive(Clone, Debug, PartialEq)]
pub struct Say {
    pub words: String,
    pub language: String,
    /// A voice's name; none: the language's own.
    pub voice: Option<String>,
    /// 1 is the voice's own speed.
    pub speed: f32,
    /// All that is set of the model that says it, by the model's own keys: only the model knows what they mean.
    pub options: Vec<(String, String)>,
}

/// What comes of speaking.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    Began,
    /// The word at this byte of what was asked for is said now.
    At(usize),
    Ended,
    /// It could not be said: nothing more comes of it.
    Failed(Why),
}

/// Says words aloud, one `Say` at a time.
pub trait Speaker {
    fn can(&self) -> Can;

    fn voices(&self) -> Vec<Voice>;

    /// Say this now, in place of what it says.
    fn say(&mut self, what: &Say) -> Result<(), Why>;

    /// This is said next: one that takes a while to make its sound may begin now.
    fn expect(&mut self, _what: &Say) {}

    /// What came since this was last asked, of the last `say` only.
    fn said(&mut self) -> Vec<Said>;

    /// Be silent at once. Nothing more comes of what it said.
    fn stop(&mut self);
}

/// The byte where the letter at `units` of UTF-16 begins: how Apple and the browsers count.
pub fn byte_of(words: &str, units: usize) -> usize {
    let mut left = units;
    for (at, letter) in words.char_indices() {
        if left == 0 {
            return at;
        }
        left = left.saturating_sub(letter.len_utf16());
    }
    words.len()
}

/// Whether a voice or a recogniser of `one` serves someone who speaks `other`: `en-GB` for `en-US`.
pub fn same_tongue(one: &str, other: &str) -> bool {
    let tongue = |language: &str| language.split(['-', '_']).next().unwrap_or_default().to_lowercase();
    tongue(one) == tongue(other)
}

/// How loud these samples are, 0 to 1, as an ear takes it: a whisper shows, and a shout fits.
/// (The square root of the mean square, in decibels, from -50 to -5.)
pub fn level(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.;
    }
    let power = samples.iter().map(|sample| sample * sample).sum::<f32>() / samples.len() as f32;
    let decibels = 10. * power.max(1e-10).log10();
    ((decibels + 50.) / 45.).clamp(0., 1.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_counted_in_bytes_and_never_inside_a_letter() {
        let words = "Ñu 🙂 sí";
        assert_eq!(&words[byte_of(words, 3)..], "🙂 sí");
        assert_eq!(&words[byte_of(words, 6)..], "sí");
        assert_eq!(byte_of(words, 99), words.len());
    }

    #[test]
    fn the_level_shows_a_whisper_and_does_not_pass_one() {
        assert_eq!(level(&[]), 0.);
        assert_eq!(level(&[0.; 100]), 0.);
        let whisper = level(&[0.01, -0.01]);
        assert!(whisper > 0.15 && whisper < 0.4, "{whisper}");
        assert_eq!(level(&[1., -1.]), 1.);
    }

    #[test]
    fn a_voice_serves_its_tongue_in_any_country() {
        assert!(same_tongue("en-GB", "en_US"));
        assert!(!same_tongue("es-ES", "en-US"));
    }

    #[test]
    fn who_gets_the_sound_is_named_before_it_goes() {
        for language in crate::ui::LANGUAGES {
            let server = Away::Server("https://ears.example/v1".into()).asked(language);
            assert!(server.contains("ears.example") && !server.contains('{'), "{server}");
            assert_ne!(server, Away::Maker.asked(language));
        }
    }

    #[test]
    fn every_reason_is_a_sentence_in_every_language() {
        let all = [Why::NotBuilt, Why::NotAnApp, Why::NotSaid("Key".into()), Why::NotInThisBrowser, Why::NotTrusted, Why::MicrophoneOff, Why::RecognitionOff, Why::NoMicrophone, Why::NotThisLanguage("Deutsch".into()), Why::NoVoice, Why::NotReached, Why::NotFetched("Kokoro".into()), Why::NoKey("A_KEY".into()), Why::NotAgreed("ears.example".into()), Why::NotInAPage("One thread.".into()), Why::Failed("no".into())];
        for language in crate::ui::LANGUAGES {
            for why in &all {
                let said = why.said(language);
                assert!(said.ends_with('.') && !said.contains('{'), "{said}");
            }
        }
    }
}
