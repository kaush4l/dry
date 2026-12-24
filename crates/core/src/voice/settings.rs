//! What the person chose of hearing and speaking: kept in the preferences as they write it (the
//! section `voice`), and read once into what the rest works with.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::wake;

/// The languages to speak in, each with its own name. Whether this device recognises one is asked
/// when it is used.
pub const LANGUAGES: &[(&str, &str)] = &[
    ("en-US", "English, United States"),
    ("en-GB", "English, United Kingdom"),
    ("en-AU", "English, Australia"),
    ("en-CA", "English, Canada"),
    ("en-IN", "English, India"),
    ("es-ES", "Español, España"),
    ("es-MX", "Español, México"),
    ("es-US", "Español, Estados Unidos"),
    ("fr-FR", "Français, France"),
    ("fr-CA", "Français, Canada"),
    ("de-DE", "Deutsch, Deutschland"),
    ("it-IT", "Italiano, Italia"),
    ("pt-BR", "Português, Brasil"),
    ("pt-PT", "Português, Portugal"),
    ("nl-NL", "Nederlands, Nederland"),
    ("hi-IN", "हिन्दी, भारत"),
    ("ja-JP", "日本語, 日本"),
    ("ko-KR", "한국어, 대한민국"),
    ("zh-CN", "普通话, 中国大陆"),
    ("yue-CN", "粤语, 中国大陆"),
    ("zh-TW", "國語, 台灣"),
];

/// What stands for a pick that was not made: the app's own language, the language's own voice.
pub const BY_LANGUAGE: &str = "By the language";

/// The slowest and the fastest, 1 being the voice's own.
pub const SPEED: (f32, f32) = (0.5, 2.);

/// The shortest and the longest silence that ends a command, in seconds.
pub const SILENCE: (f32, f32) = (0.5, 10.);

const WAKE_WORD: &str = "hey dry";

/// As kept: what is left out is as built in.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VoicePicks {
    /// One of `LANGUAGES`, by its name or code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// One of the device's voices, by its name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<String>,
    #[serde(rename = "wake-word", skip_serializing_if = "Option::is_none")]
    pub wake_word: Option<String>,
    /// In seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub silence: Option<String>,
    /// "on" or "off".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mending: Option<String>,
    /// "yes": the person knows that this browser sends the sound away, and wants it.
    #[serde(rename = "may-send-sound", skip_serializing_if = "Option::is_none")]
    pub may_send_sound: Option<String>,
}

impl VoicePicks {
    pub fn is_empty(&self) -> bool {
        *self == VoicePicks::default()
    }

    /// These, and of the others what these leave out. An empty one is no pick: it takes the other's away.
    pub fn over(self, others: VoicePicks) -> VoicePicks {
        let of = |one: Option<String>, other: Option<String>| one.or(other).filter(|words| !words.is_empty());
        VoicePicks {
            language: of(self.language, others.language),
            voice: of(self.voice, others.voice),
            speed: of(self.speed, others.speed),
            wake_word: of(self.wake_word, others.wake_word),
            silence: of(self.silence, others.silence),
            mending: of(self.mending, others.mending),
            may_send_sound: of(self.may_send_sound, others.may_send_sound),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub language: String,
    /// None: the language's own.
    pub voice: Option<String>,
    pub speed: f32,
    pub wake: String,
    pub silence: Duration,
    pub mends: bool,
    /// The yes to sound going away, given for whoever hears a dictation.
    pub may_send_sound: bool,
    /// The same for what hears the wake word: always this device's own.
    pub may_send_always: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { language: LANGUAGES[0].0.into(), voice: None, speed: 1., wake: WAKE_WORD.into(), silence: Duration::from_millis(1_500), mends: true, may_send_sound: false, may_send_always: false }
    }
}

impl Settings {
    /// What was picked, in an app that speaks `app_language` (`en`). What cannot be used is left as
    /// built in, and said, a line each.
    pub fn read(picks: &VoicePicks, app_language: &str) -> (Settings, Vec<String>) {
        let built_in = Settings { language: of_the_app(app_language).into(), ..Settings::default() };
        let mut notes = Vec::new();
        let may_send = picked(&picks.may_send_sound, |words| on_or_off(words, "may-send-sound"), &mut notes);
        let settings = Settings {
            language: picked(&picks.language, language, &mut notes).flatten().unwrap_or(built_in.language),
            voice: picks.voice.clone().filter(|voice| voice != BY_LANGUAGE && !voice.trim().is_empty()),
            speed: picked(&picks.speed, |words| number(words, "speed", SPEED), &mut notes).unwrap_or(built_in.speed),
            wake: picked(&picks.wake_word, wake::checked, &mut notes).unwrap_or(built_in.wake),
            silence: picked(&picks.silence, |words| number(words, "silence, in seconds,", SILENCE), &mut notes).map_or(built_in.silence, Duration::from_secs_f32),
            mends: picked(&picks.mending, |words| on_or_off(words, "mending"), &mut notes).unwrap_or(built_in.mends),
            may_send_sound: may_send.unwrap_or(built_in.may_send_sound),
            may_send_always: may_send.unwrap_or(built_in.may_send_always),
        };
        (settings, notes)
    }

    /// The name of the language, in itself.
    pub fn language_name(&self) -> &str {
        LANGUAGES.iter().find(|(code, _)| *code == self.language).map_or(&self.language, |(_, name)| name)
    }
}

/// One pick, when it was made and can be read. Why it cannot goes to the notes.
fn picked<T>(pick: &Option<String>, read: impl Fn(&str) -> Result<T, String>, notes: &mut Vec<String>) -> Option<T> {
    let words = pick.as_deref().map(str::trim).filter(|words| !words.is_empty())?;
    read(words).map_err(|problem| notes.push(problem)).ok()
}

/// The first of `LANGUAGES` in the app's language.
fn of_the_app(app_language: &str) -> &'static str {
    LANGUAGES.iter().find(|(code, _)| super::same_tongue(code, app_language)).unwrap_or(&LANGUAGES[0]).0
}

/// The language's code; none for the app's own.
fn language(words: &str) -> Result<Option<String>, String> {
    if words == BY_LANGUAGE {
        return Ok(None);
    }
    let same = |known: &str| known.eq_ignore_ascii_case(words);
    let found = LANGUAGES.iter().find(|(code, name)| same(code) || same(name));
    let known = || LANGUAGES.iter().map(|(code, _)| *code).collect::<Vec<_>>().join(", ");
    found.map(|(code, _)| Some(code.to_string())).ok_or_else(|| format!("{words}: not a language to speak in ({})", known()))
}

fn number(words: &str, what: &str, (least, most): (f32, f32)) -> Result<f32, String> {
    let read = words.replace(',', ".").parse::<f32>().ok().filter(|number| (least..=most).contains(number));
    read.ok_or_else(|| format!("{words}: the {what} is a number from {least} to {most}"))
}

fn on_or_off(words: &str, what: &str) -> Result<bool, String> {
    match words.to_lowercase().as_str() {
        "on" | "yes" => Ok(true),
        "off" | "no" => Ok(false),
        _ => Err(format!("{words}: {what} is on or off")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some(words: &str) -> Option<String> {
        Some(words.to_string())
    }

    #[test]
    fn nothing_picked_is_as_built_in_in_the_apps_language() {
        assert_eq!(Settings::read(&VoicePicks::default(), "en"), (Settings::default(), vec![]));
        let (spanish, _) = Settings::read(&VoicePicks::default(), "es");
        assert_eq!((spanish.language.as_str(), spanish.language_name()), ("es-ES", "Español, España"));
        assert_eq!(Settings::read(&VoicePicks { language: some(BY_LANGUAGE), voice: some(BY_LANGUAGE), ..VoicePicks::default() }, "es").0, spanish);
    }

    #[test]
    fn what_is_picked_is_read_as_a_person_writes_it() {
        let picks = VoicePicks { language: some("de-DE"), voice: some("Anna"), speed: some("1,5"), wake_word: some("Hallo Haus"), silence: some("2"), mending: some("Off"), may_send_sound: some("yes") };
        let (read, notes) = Settings::read(&picks, "en");
        assert_eq!(notes, [""; 0]);
        assert_eq!(read, Settings { language: "de-DE".into(), voice: some("Anna"), speed: 1.5, wake: "Hallo Haus".into(), silence: Duration::from_secs(2), mends: false, may_send_sound: true, may_send_always: true });
    }

    #[test]
    fn what_cannot_be_used_is_said_and_left_as_built_in() {
        let picks = VoicePicks { language: some("Klingon"), speed: some("9"), wake_word: some("hi"), silence: some("NaN"), mending: some("maybe"), ..VoicePicks::default() };
        let (read, notes) = Settings::read(&picks, "en");
        assert_eq!(read, Settings::default());
        assert_eq!(notes.len(), 5);
        assert_eq!(notes[1], "9: the speed is a number from 0.5 to 2");
        assert_eq!(notes[4], "maybe: mending is on or off");
    }
}
