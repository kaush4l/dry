//! A listener and a speaker made of a model and a device. A system's own listener *is* its microphone; a
//! model only turns sound into words, whichever microphone the sound came from. So the two abstracts of
//! this folder are each made of two smaller ones, and whoever uses them does not know.
//!
//! ```text
//!   HearsBy (a Listener):  Microphone ─ sound ─► Phrases ─ a phrase ─► Hears ─► words
//!   SaysBy  (a Speaker):   words ─► Says ─ sound, whole or in pieces ─► Loudspeaker
//! ```
//!
//! (live.rs has the listener of a model that hears while something is said.)
//!
//! `Hears` and `Says` do their work beside whoever asks: each is asked again and again what came.

use super::phrases::Phrases;
use super::sound::Sound;
use super::{Away, Can, Heard, Listen, Listener, Said, Say, Speaker, Voice, Why, level};

/// A device's microphone, as sound alone.
pub trait Microphone {
    fn can(&self) -> Can;
    /// Open it. The system may ask the person first: until they say yes no sound comes.
    fn open(&mut self) -> Result<(), Why>;
    /// What came since this was last asked; or why nothing comes any more.
    fn sound(&mut self) -> Result<Sound, Why>;
    fn close(&mut self);
}

/// A device's loudspeaker, one sound at a time.
pub trait Loudspeaker {
    fn can(&self) -> Can;
    /// Play this now, in place of what is played.
    fn play(&mut self, sound: &Sound) -> Result<(), Why>;
    /// Play this right after what is played; at once, when nothing is.
    fn add(&mut self, sound: &Sound) -> Result<(), Why>;
    fn is_playing(&self) -> bool;
    /// Silent at once.
    fn stop(&mut self);
}

/// Turns a phrase of sound into words: a model in this app, or a server.
pub trait Hears {
    fn can(&self, language: &str) -> Can;
    /// Where a phrase goes to become words; none: it stays on this device.
    fn goes_to(&self) -> Option<Away>;
    /// How long a pause ends a phrase, in seconds, and how loud speech is at least, as `level` counts.
    fn cut(&self) -> (f32, f32);
    /// One phrase more, after those before it.
    fn hear(&mut self, phrase: Sound, language: &str);
    /// The words of the phrases that are done, in their order, one for each.
    fn heard(&mut self) -> Vec<Result<String, Why>>;
    /// What was given before is not wanted any more.
    fn forget(&mut self);
}

/// What comes of making the sound of words.
#[derive(Clone, Debug, PartialEq)]
pub enum Made {
    /// The sound, or the next piece of it.
    Sound(Sound),
    /// That was all of it.
    All,
}

/// Turns words into sound: a model in this app, or a server.
pub trait Says {
    fn can(&self) -> Can;
    fn voices(&self) -> Vec<Voice>;
    /// Make the sound of this. What was asked for before is not wanted any more.
    fn say(&mut self, what: &Say);
    /// This will be asked for next: it may be made now.
    fn expect(&mut self, _what: &Say) {}
    /// The next piece of the sound, once it is made.
    fn made(&mut self) -> Option<Result<Made, Why>>;
    fn forget(&mut self);
}

pub struct HearsBy {
    microphone: Box<dyn Microphone>,
    hears: Box<dyn Hears>,
    phrases: Phrases,
    language: String,
    is_open: bool,
    /// Phrases whose words have not come yet.
    waits: usize,
    /// It is asked to stop, and the last words have not all come.
    stops: bool,
}

impl HearsBy {
    pub fn new(microphone: Box<dyn Microphone>, hears: Box<dyn Hears>) -> HearsBy {
        let (quiet, loudness) = hears.cut();
        HearsBy { microphone, hears, phrases: Phrases::new(quiet, loudness), language: String::new(), is_open: false, waits: 0, stops: false }
    }

    fn hand_over(&mut self, phrases: impl IntoIterator<Item = Sound>) {
        for phrase in phrases {
            self.waits += 1;
            self.hears.hear(phrase, &self.language);
        }
    }

    /// The microphone is closed, whatever came of it.
    fn close(&mut self) {
        if std::mem::take(&mut self.is_open) {
            self.microphone.close();
        }
    }

    fn fail(&mut self, why: Why, heard: &mut Vec<Heard>) {
        self.close();
        self.hears.forget();
        (self.waits, self.stops) = (0, false);
        heard.push(Heard::Ended(Some(why)));
    }
}

impl Listener for HearsBy {
    fn can(&self, language: &str) -> Can {
        match self.hears.can(language) {
            Can::NotHere(why) => Can::NotHere(why),
            _ => self.microphone.can(),
        }
    }

    fn goes_to(&self, _: &str) -> Option<Away> {
        self.hears.goes_to()
    }

    fn start(&mut self, ask: &Listen) -> Result<(), Why> {
        if let Can::NotHere(why) = self.can(&ask.language) {
            return Err(why);
        }
        if !ask.goes_on {
            self.hears.forget();
            self.waits = 0;
        }
        self.stops = false;
        let (quiet, loudness) = self.hears.cut();
        self.phrases = Phrases::new(quiet, loudness);
        self.language = ask.language.clone();
        self.microphone.open()?;
        self.is_open = true;
        Ok(())
    }

    fn heard(&mut self) -> Vec<Heard> {
        let mut heard = Vec::new();
        if self.is_open {
            match self.microphone.sound() {
                Ok(sound) if sound.samples.is_empty() => {}
                Ok(sound) => {
                    heard.push(Heard::Level(level(&sound.samples)));
                    let whole = self.phrases.take(&sound);
                    self.hand_over(whole);
                }
                Err(why) => {
                    self.fail(why, &mut heard);
                    return heard;
                }
            }
        }
        for words in self.hears.heard() {
            self.waits = self.waits.saturating_sub(1);
            match words {
                Ok(words) if words.trim().is_empty() => {}
                Ok(words) => heard.push(Heard::Words { words: words.trim().to_string(), is_final: true }),
                Err(why) => {
                    self.fail(why, &mut heard);
                    return heard;
                }
            }
        }
        if self.waits > 0 {
            heard.push(Heard::HeldBack);
        } else if std::mem::take(&mut self.stops) {
            heard.push(Heard::Ended(None));
        }
        heard
    }

    fn stop(&mut self) {
        if !self.is_open {
            return;
        }
        // What came since it was last looked at was said too.
        if let Ok(sound) = self.microphone.sound() {
            let whole = self.phrases.take(&sound);
            self.hand_over(whole);
        }
        self.close();
        let last = self.phrases.end();
        self.hand_over(last);
        self.stops = true;
    }
}

pub struct SaysBy {
    says: Box<dyn Says>,
    loudspeaker: Box<dyn Loudspeaker>,
    at: At,
}

#[derive(PartialEq)]
enum At {
    Silent,
    /// The sound is being made, and none of it came.
    Making,
    /// It is heard, while the rest of it may still be made.
    Playing { is_all: bool },
}

impl SaysBy {
    pub fn new(says: Box<dyn Says>, loudspeaker: Box<dyn Loudspeaker>) -> SaysBy {
        SaysBy { says, loudspeaker, at: At::Silent }
    }
}

impl Speaker for SaysBy {
    fn can(&self) -> Can {
        match self.says.can() {
            Can::NotHere(why) => Can::NotHere(why),
            _ => self.loudspeaker.can(),
        }
    }

    fn voices(&self) -> Vec<Voice> {
        self.says.voices()
    }

    fn say(&mut self, what: &Say) -> Result<(), Why> {
        self.loudspeaker.stop();
        if let Can::NotHere(why) = self.can() {
            self.stop();
            return Err(why);
        }
        self.says.say(what);
        self.at = At::Making;
        Ok(())
    }

    fn expect(&mut self, what: &Say) {
        self.says.expect(what);
    }

    fn said(&mut self) -> Vec<Said> {
        let mut said = Vec::new();
        while matches!(self.at, At::Making | At::Playing { is_all: false }) {
            let Some(made) = self.says.made() else { break };
            if self.at == At::Making {
                said.push(Said::Began);
            }
            let played = made.and_then(|made| match made {
                Made::Sound(sound) => self.loudspeaker.add(&sound).map(|()| false),
                Made::All => Ok(true),
            });
            match played {
                Ok(is_all) => self.at = At::Playing { is_all },
                Err(why) => {
                    self.stop();
                    return vec![Said::Failed(why)];
                }
            }
        }
        if self.at == (At::Playing { is_all: true }) && !self.loudspeaker.is_playing() {
            self.at = At::Silent;
            said.push(Said::Ended);
        }
        said
    }

    fn stop(&mut self) {
        self.says.forget();
        self.loudspeaker.stop();
        self.at = At::Silent;
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    /// What a test puts in, and what came of it: shared with the one inside the listener.
    #[derive(Default)]
    struct Script {
        sound: Vec<f32>,
        is_open: bool,
        given: Vec<f32>,
        /// Phrases whose words are still wanted.
        wanted: usize,
        comes: Vec<Result<String, Why>>,
        made: Vec<Result<Made, Why>>,
        played: usize,
        plays: bool,
        said: Vec<String>,
    }

    #[derive(Clone, Default)]
    struct Fake(Rc<RefCell<Script>>);

    impl Microphone for Fake {
        fn can(&self) -> Can {
            Can::Ready
        }
        fn open(&mut self) -> Result<(), Why> {
            self.0.borrow_mut().is_open = true;
            Ok(())
        }
        fn sound(&mut self) -> Result<Sound, Why> {
            Ok(Sound { samples: std::mem::take(&mut self.0.borrow_mut().sound), rate: 1_000 })
        }
        fn close(&mut self) {
            self.0.borrow_mut().is_open = false;
        }
    }

    impl Hears for Fake {
        fn can(&self, language: &str) -> Can {
            if language == "en-US" { Can::Ready } else { Can::NotHere(Why::NotThisLanguage(language.into())) }
        }
        fn goes_to(&self) -> Option<Away> {
            None
        }
        fn cut(&self) -> (f32, f32) {
            (0.6, 0.25)
        }
        fn hear(&mut self, phrase: Sound, _: &str) {
            let mut script = self.0.borrow_mut();
            script.given.push(phrase.lasts());
            script.wanted += 1;
        }
        fn heard(&mut self) -> Vec<Result<String, Why>> {
            std::mem::take(&mut self.0.borrow_mut().comes)
        }
        fn forget(&mut self) {
            let mut script = self.0.borrow_mut();
            script.comes.clear();
            script.wanted = 0;
        }
    }

    impl Says for Fake {
        fn can(&self) -> Can {
            Can::Ready
        }
        fn voices(&self) -> Vec<Voice> {
            Vec::new()
        }
        fn say(&mut self, what: &Say) {
            self.0.borrow_mut().said.push(what.words.clone());
        }
        fn made(&mut self) -> Option<Result<Made, Why>> {
            let made = &mut self.0.borrow_mut().made;
            (!made.is_empty()).then(|| made.remove(0))
        }
        fn forget(&mut self) {
            self.0.borrow_mut().made.clear();
        }
    }

    impl Loudspeaker for Fake {
        fn can(&self) -> Can {
            Can::Ready
        }
        fn play(&mut self, sound: &Sound) -> Result<(), Why> {
            self.add(sound)
        }
        fn add(&mut self, _: &Sound) -> Result<(), Why> {
            let mut script = self.0.borrow_mut();
            script.plays = true;
            script.played += 1;
            Ok(())
        }
        fn is_playing(&self) -> bool {
            self.0.borrow().plays
        }
        fn stop(&mut self) {
            self.0.borrow_mut().plays = false;
        }
    }

    fn speech(seconds: f32) -> Vec<f32> {
        (0..(seconds * 1_000.) as usize).map(|n| if n % 2 == 0 { 0.2 } else { -0.2 }).collect()
    }

    fn listening() -> (Fake, HearsBy) {
        let fake = Fake::default();
        let mut listener = HearsBy::new(Box::new(fake.clone()), Box::new(fake.clone()));
        listener.start(&Listen { language: "en-US".into(), expects: Vec::new(), is_long: false, goes_on: false }).unwrap();
        (fake, listener)
    }

    #[test]
    fn a_phrase_becomes_words_at_the_pause_and_what_comes_late_is_waited_for() {
        let (fake, mut listener) = listening();
        fake.0.borrow_mut().sound = [speech(1.), vec![0.; 1_000]].concat();
        assert!(matches!(listener.heard()[..], [Heard::Level(_), Heard::HeldBack]), "its words are still made");
        assert_eq!(fake.0.borrow().given.len(), 1);
        fake.0.borrow_mut().comes = vec![Ok(" Hello there. ".into())];
        assert_eq!(listener.heard(), [Heard::Words { words: "Hello there.".into(), is_final: true }]);
        // What is said when it is stopped still comes, and only then is it over.
        fake.0.borrow_mut().sound = speech(0.5);
        listener.stop();
        assert!(!fake.0.borrow().is_open, "the microphone closes at once");
        assert_eq!(listener.heard(), [Heard::HeldBack]);
        fake.0.borrow_mut().comes = vec![Ok("Bye.".into())];
        assert_eq!(listener.heard(), [Heard::Words { words: "Bye.".into(), is_final: true }, Heard::Ended(None)]);
        assert_eq!(listener.heard(), []);
    }

    #[test]
    fn silence_is_given_to_nobody_and_ends_with_no_words() {
        let (fake, mut listener) = listening();
        fake.0.borrow_mut().sound = vec![0.; 5_000];
        assert_eq!(listener.heard(), [Heard::Level(0.)]);
        listener.stop();
        assert_eq!(listener.heard(), [Heard::Ended(None)]);
        assert!(fake.0.borrow().given.is_empty());
    }

    #[test]
    fn a_model_that_fails_closes_the_microphone_and_says_why() {
        let (fake, mut listener) = listening();
        fake.0.borrow_mut().comes = vec![Err(Why::NotReached)];
        assert_eq!(listener.heard(), [Heard::Ended(Some(Why::NotReached))]);
        assert!(!fake.0.borrow().is_open);
        let other = Listen { language: "ja-JP".into(), expects: Vec::new(), is_long: false, goes_on: false };
        assert_eq!(listener.start(&other), Err(Why::NotThisLanguage("ja-JP".into())));
        assert!(!fake.0.borrow().is_open, "it is not opened for a language the model does not know");
    }

    #[test]
    fn a_sentence_is_made_then_played_and_stop_silences_both() {
        let fake = Fake::default();
        let mut speaker = SaysBy::new(Box::new(fake.clone()), Box::new(fake.clone()));
        let say = Say { words: "One.".into(), language: "en-US".into(), voice: None, speed: 1., options: Vec::new() };
        speaker.say(&say).unwrap();
        assert_eq!(speaker.said(), []);
        fake.0.borrow_mut().made = vec![Ok(Made::Sound(Sound::default())), Ok(Made::All)];
        assert_eq!(speaker.said(), [Said::Began]);
        assert_eq!(speaker.said(), []);
        fake.0.borrow_mut().plays = false;
        assert_eq!(speaker.said(), [Said::Ended]);
        speaker.say(&say).unwrap();
        fake.0.borrow_mut().made = vec![Ok(Made::Sound(Sound::default())), Ok(Made::All)];
        speaker.stop();
        assert_eq!((speaker.said(), fake.0.borrow().plays), (vec![], false), "what was made is not played after a stop");
        speaker.say(&say).unwrap();
        fake.0.borrow_mut().made = vec![Err(Why::NoVoice)];
        assert_eq!(speaker.said(), [Said::Failed(Why::NoVoice)]);
    }

    #[test]
    fn a_sentence_is_heard_from_its_first_piece_and_ends_with_its_last() {
        let fake = Fake::default();
        let mut speaker = SaysBy::new(Box::new(fake.clone()), Box::new(fake.clone()));
        speaker.say(&Say { words: "One.".into(), language: "en-US".into(), voice: None, speed: 1., options: Vec::new() }).unwrap();
        fake.0.borrow_mut().made = vec![Ok(Made::Sound(Sound::default()))];
        assert_eq!(speaker.said(), [Said::Began]);
        fake.0.borrow_mut().plays = false;
        assert_eq!(speaker.said(), [], "it is slower than its sound: more comes");
        fake.0.borrow_mut().made = vec![Ok(Made::Sound(Sound::default())), Ok(Made::All)];
        assert_eq!((speaker.said(), fake.0.borrow().played), (vec![], 2));
        fake.0.borrow_mut().plays = false;
        assert_eq!(speaker.said(), [Said::Ended]);
    }

    /// A dictation over a model that is slow: its words come only when a test gives them.
    fn dictating() -> (Fake, crate::voice::Senses) {
        let fake = Fake::default();
        let listener = HearsBy::new(Box::new(fake.clone()), Box::new(fake.clone()));
        let speaker = SaysBy::new(Box::new(fake.clone()), Box::new(fake.clone()));
        let mut senses = crate::voice::Senses::new(Box::new(listener), Box::new(speaker), crate::voice::Settings::default());
        senses.press("", at(0));
        fake.0.borrow_mut().sound = speech(1.);
        (fake, senses)
    }

    /// The slow model is done with one phrase; what nobody wants any more never comes.
    fn answers(fake: &Fake, words: &str) {
        let mut script = fake.0.borrow_mut();
        if script.wanted > 0 {
            script.wanted -= 1;
            script.comes.push(Ok(words.into()));
        }
    }

    fn at(milliseconds: u64) -> std::time::Duration {
        std::time::Duration::from_millis(milliseconds)
    }

    #[test]
    fn a_dictation_that_goes_on_before_its_last_words_came_still_gets_them() {
        let (fake, mut senses) = dictating();
        senses.press("", at(100));
        senses.step(at(200));
        senses.press("", at(300));
        senses.step(at(400));
        answers(&fake, "Buy the milk.");
        senses.step(at(500));
        assert_eq!(senses.draft().unwrap().text(), "Buy the milk.");
        fake.0.borrow_mut().sound = speech(1.);
        senses.press("Buy the milk.", at(600));
        answers(&fake, "Call Ada.");
        senses.step(at(700));
        assert_eq!((senses.draft().unwrap().text(), senses.state()), ("Buy the milk. Call Ada.", crate::voice::State::Off));
    }

    #[test]
    fn what_was_sent_already_gets_no_words_that_come_late() {
        let (fake, mut senses) = dictating();
        senses.press("", at(100));
        senses.sent(at(200));
        senses.press("", at(300));
        answers(&fake, "Buy the milk.");
        senses.step(at(400));
        assert_eq!(senses.draft().unwrap().text(), "");
    }
}
