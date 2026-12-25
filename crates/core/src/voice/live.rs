//! A listener made of a microphone and a model that hears *while* something is said: it is given the sound as it
//! comes, finds the pauses itself, and tells the words of a phrase from its first one on. (`HearsBy`, beside it, is
//! made of a model that only takes a whole phrase.)
//!
//! ```text
//!   LiveBy (a Listener):  Microphone ─ sound, as it comes ─► HearsLive ─► words that may change ─► final words
//! ```

use super::{Away, Can, Heard, Listen, Listener, Microphone, Sound, Why, level};

/// What comes of a model that hears while something is said.
#[derive(Clone, Debug, PartialEq)]
pub enum Live {
    /// The words of the phrase being said, whole each time.
    Words { words: String, is_final: bool },
    /// All that was said until one `end` has come.
    Over,
}

/// Turns sound into words as it comes. It works beside whoever asks, who asks again and again what came.
pub trait HearsLive {
    fn can(&self, language: &str) -> Can;
    /// Where the sound goes to become words; none: it stays on this device.
    fn goes_to(&self) -> Option<Away>;
    fn begin(&mut self, language: &str);
    fn more(&mut self, sound: Sound);
    /// Nothing more is said for now: the last words are to come, then `Live::Over`.
    fn end(&mut self);
    fn came(&mut self) -> Vec<Result<Live, Why>>;
    /// What was given before is not wanted any more.
    fn forget(&mut self);
}

pub struct LiveBy {
    microphone: Box<dyn Microphone>,
    hears: Box<dyn HearsLive>,
    is_open: bool,
    /// Ends that were asked for, and whose last words have not all come.
    waits: usize,
}

impl LiveBy {
    pub fn new(microphone: Box<dyn Microphone>, hears: Box<dyn HearsLive>) -> LiveBy {
        LiveBy { microphone, hears, is_open: false, waits: 0 }
    }

    fn close(&mut self) {
        if std::mem::take(&mut self.is_open) {
            self.microphone.close();
        }
    }

    fn fail(&mut self, why: Why, mut heard: Vec<Heard>) -> Vec<Heard> {
        self.close();
        self.hears.forget();
        self.waits = 0;
        heard.push(Heard::Ended(Some(why)));
        heard
    }
}

impl Listener for LiveBy {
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
        self.microphone.open()?;
        self.is_open = true;
        self.hears.begin(&ask.language);
        Ok(())
    }

    fn heard(&mut self) -> Vec<Heard> {
        let mut heard = Vec::new();
        if self.is_open {
            match self.microphone.sound() {
                Ok(sound) if sound.samples.is_empty() => {}
                Ok(sound) => {
                    heard.push(Heard::Level(level(&sound.samples)));
                    self.hears.more(sound);
                }
                Err(why) => return self.fail(why, heard),
            }
        }
        for came in self.hears.came() {
            match came {
                // (A phrase of no words is none; but words that are taken back are said.)
                Ok(Live::Words { words, is_final: true }) if words.trim().is_empty() => {}
                Ok(Live::Words { words, is_final }) => heard.push(Heard::Words { words: words.trim().to_string(), is_final }),
                Ok(Live::Over) => {
                    self.waits = self.waits.saturating_sub(1);
                    if self.waits == 0 && !self.is_open {
                        heard.push(Heard::Ended(None));
                    }
                }
                Err(why) => return self.fail(why, heard),
            }
        }
        if self.waits > 0 {
            heard.push(Heard::HeldBack);
        }
        heard
    }

    fn stop(&mut self) {
        if !self.is_open {
            return;
        }
        // What came since it was last looked at was said too.
        if let Ok(sound) = self.microphone.sound() {
            self.hears.more(sound);
        }
        self.close();
        self.hears.end();
        self.waits += 1;
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    #[derive(Default)]
    struct Script {
        sound: Vec<f32>,
        is_open: bool,
        asked: Vec<String>,
        comes: Vec<Result<Live, Why>>,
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

    impl HearsLive for Fake {
        fn can(&self, _: &str) -> Can {
            Can::Ready
        }
        fn goes_to(&self) -> Option<Away> {
            None
        }
        fn begin(&mut self, language: &str) {
            self.0.borrow_mut().asked.push(format!("begin {language}"));
        }
        fn more(&mut self, sound: Sound) {
            self.0.borrow_mut().asked.push(format!("more {}", sound.samples.len()));
        }
        fn end(&mut self) {
            self.0.borrow_mut().asked.push("end".into());
        }
        fn came(&mut self) -> Vec<Result<Live, Why>> {
            std::mem::take(&mut self.0.borrow_mut().comes)
        }
        fn forget(&mut self) {
            self.0.borrow_mut().asked.push("forget".into());
        }
    }

    fn words(words: &str, is_final: bool) -> Live {
        Live::Words { words: words.into(), is_final }
    }

    fn started(fake: &Fake) -> LiveBy {
        let mut listener = LiveBy::new(Box::new(fake.clone()), Box::new(fake.clone()));
        listener.start(&Listen { language: "en-US".into(), expects: Vec::new(), is_long: false, goes_on: false }).unwrap();
        listener
    }

    #[test]
    fn words_come_while_they_are_said_and_the_last_ones_after_the_stop() {
        let fake = Fake::default();
        let mut listener = started(&fake);
        fake.0.borrow_mut().sound = vec![0.; 200];
        fake.0.borrow_mut().comes = vec![Ok(words("Buy the", false))];
        assert_eq!(listener.heard(), [Heard::Level(0.), Heard::Words { words: "Buy the".into(), is_final: false }]);
        fake.0.borrow_mut().sound = vec![0.; 50];
        listener.stop();
        assert!(!fake.0.borrow().is_open, "the microphone closes at once");
        assert_eq!(fake.0.borrow().asked, ["forget", "begin en-US", "more 200", "more 50", "end"]);
        assert_eq!(listener.heard(), [Heard::HeldBack]);
        fake.0.borrow_mut().comes = vec![Ok(words("Buy the milk.", true)), Ok(Live::Over)];
        assert_eq!(listener.heard(), [Heard::Words { words: "Buy the milk.".into(), is_final: true }, Heard::Ended(None)]);
        assert_eq!(listener.heard(), []);
    }

    #[test]
    fn one_that_goes_on_before_its_last_words_came_still_gets_them_and_does_not_end() {
        let fake = Fake::default();
        let mut listener = started(&fake);
        listener.stop();
        listener.start(&Listen { language: "en-US".into(), expects: Vec::new(), is_long: false, goes_on: true }).unwrap();
        fake.0.borrow_mut().comes = vec![Ok(words("Buy the milk.", true)), Ok(Live::Over)];
        assert_eq!(listener.heard(), [Heard::Words { words: "Buy the milk.".into(), is_final: true }]);
    }

    #[test]
    fn one_that_fails_closes_the_microphone_and_says_why() {
        let fake = Fake::default();
        let mut listener = started(&fake);
        fake.0.borrow_mut().comes = vec![Err(Why::Failed("it ended".into()))];
        assert_eq!(listener.heard(), [Heard::Ended(Some(Why::Failed("it ended".into())))]);
        assert!(!fake.0.borrow().is_open);
    }
}
