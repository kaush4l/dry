//! check.rs: what `dry --check-senses` says: whether this app can listen and speak here, or why not.

use dry_core::Preferences;
use dry_core::ui::{Language, word};
use dry_core::voice::{Can, Listener, Say, Settings, Speaker, same_tongue};

use crate::host;
use crate::state;
use crate::store::Store;

/// `dry --check-senses`: what each can do here, as the kept preferences have it, and how long a voice
/// takes for the same words at three speeds, into sound that nobody hears.
pub fn from_terminal(store: &dyn Store) -> String {
    let preferences: Preferences = state::read_or_new(store, state::PREFERENCES);
    let language = crate::words::spoken(store);
    let (settings, problems) = Settings::read(&preferences.voice, language.code);
    let mut said = checked(host::listener().as_ref(), host::speaker().as_ref(), &settings, language);
    for speed in [0.75, 1., 2.] {
        let what = Say { words: "One, two, three, four, five, six, seven, eight.".into(), language: settings.language.clone(), voice: settings.voice.clone(), speed, options: Vec::new() };
        match host::lasts_when_said(&what) {
            Some(Ok(lasts)) => said += &format!("\n  at {speed}: {:.2} s of sound", lasts.as_secs_f32()),
            Some(Err(why)) => said += &format!("\n  at {speed}: {}", why.said(language)),
            None => {}
        }
    }
    problems.into_iter().fold(said, |said, problem| format!("{said}\nsettings: {problem}"))
}

/// What `--check-senses` prints: what each can do here now. It asks the person nothing.
fn checked(listener: &dyn Listener, speaker: &dyn Speaker, settings: &Settings, language: &Language) -> String {
    let said = |can: Can| match can {
        Can::Ready => "ready".to_string(),
        Can::WillAsk => format!("ready, but {}", language.say(word::VOICE_WILL_ASK)),
        Can::NotHere(why) => format!("not here: {}", why.said(language)),
    };
    let voices = speaker.voices().iter().filter(|voice| same_tongue(&voice.language, &settings.language)).count();
    let leaves = if listener.goes_to(&settings.language).is_some() { "leaves this device" } else { "stays on this device" };
    format!("listener ({}): {}\n  the sound {leaves}\nspeaker: {}\n  {voices} voices for {}", settings.language, said(listener.can(&settings.language)), said(speaker.can()), settings.language_name())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::NotBuilt;

    #[test]
    fn what_is_not_built_says_so_in_a_sentence() {
        let said = checked(&NotBuilt, &NotBuilt, &Settings::default(), &dry_core::ui::LANGUAGES[0]);
        assert_eq!(said, "listener (en-US): not here: This system cannot do it in this app yet.\n  the sound stays on this device\nspeaker: not here: This system cannot do it in this app yet.\n  0 voices for English, United States");
    }
}
