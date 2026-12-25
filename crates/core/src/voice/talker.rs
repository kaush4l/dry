//! Says a reply, one sentence after another, by any `Speaker`. The voice and the speed can be changed
//! while it speaks: it goes on from the word it is at.

use std::collections::VecDeque;
use std::time::Duration;

use super::{Said, Say, Settings, Speaker, Why};

/// A sentence that never says it ended is given up after this, and so much more for each of its bytes.
const GIVES_UP: Duration = Duration::from_secs(8);
const FOR_EACH_BYTE: Duration = Duration::from_millis(200);

/// What is being said.
struct Now {
    words: String,
    /// The byte of the word it is at.
    at: usize,
    since: Duration,
}

impl Now {
    fn is_given_up(&self, now: Duration) -> bool {
        now.saturating_sub(self.since) > GIVES_UP + FOR_EACH_BYTE * self.words.len() as u32
    }
}

#[derive(Default)]
pub struct Talker {
    waiting: VecDeque<String>,
    now: Option<Now>,
}

impl Talker {
    pub fn is_talking(&self) -> bool {
        self.now.is_some() || !self.waiting.is_empty()
    }

    /// Say these, in place of what is being said.
    pub fn say(&mut self, sentences: Vec<String>, speaker: &mut dyn Speaker) {
        self.stop(speaker);
        self.waiting = sentences.into();
    }

    pub fn stop(&mut self, speaker: &mut dyn Speaker) {
        if self.is_talking() {
            speaker.stop();
        }
        self.waiting.clear();
        self.now = None;
    }

    /// The voice or the speed is another: what is being said goes on with it, from the word it is at.
    pub fn change(&mut self, speaker: &mut dyn Speaker) {
        let Some(now) = self.now.take() else { return };
        speaker.stop();
        self.waiting.push_front(now.words.get(now.at..).unwrap_or(&now.words).to_string());
    }

    /// Hear what came of it, and say the next sentence when it is time.
    pub fn follow(&mut self, settings: &Settings, speaker: &mut dyn Speaker, now: Duration) -> Result<(), Why> {
        for said in speaker.said() {
            match (said, &mut self.now) {
                (Said::At(place), Some(now)) => now.at = place,
                (Said::Ended, _) => self.now = None,
                (Said::Failed(why), _) => {
                    (self.now, self.waiting) = (None, VecDeque::new());
                    return Err(why);
                }
                _ => {}
            }
        }
        if self.now.as_ref().is_some_and(|said| said.is_given_up(now)) {
            speaker.stop();
            self.now = None;
        }
        if self.now.is_some() {
            return Ok(());
        }
        let Some(words) = self.waiting.pop_front() else { return Ok(()) };
        let say = |words: &String| Say { words: words.clone(), language: settings.language.clone(), voice: settings.voice.clone(), speed: settings.speed, options: Vec::new() };
        speaker.say(&say(&words)).inspect_err(|_| self.waiting.clear())?;
        if let Some(next) = self.waiting.front() {
            speaker.expect(&say(next));
        }
        self.now = Some(Now { words, at: 0, since: now });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::{Can, Voice};

    /// Says nothing aloud, and tells what a test gives it.
    #[derive(Default)]
    struct Scripted {
        asked: Vec<Say>,
        comes: Vec<Said>,
        stops: usize,
        fails: bool,
    }

    impl Speaker for Scripted {
        fn can(&self) -> Can {
            Can::Ready
        }
        fn voices(&self) -> Vec<Voice> {
            Vec::new()
        }
        fn say(&mut self, what: &Say) -> Result<(), Why> {
            self.asked.push(what.clone());
            if self.fails { Err(Why::NoVoice) } else { Ok(()) }
        }
        fn said(&mut self) -> Vec<Said> {
            std::mem::take(&mut self.comes)
        }
        fn stop(&mut self) {
            self.stops += 1;
            self.comes.clear();
        }
    }

    fn at(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    fn talking() -> (Talker, Scripted, Settings) {
        let (mut talker, mut speaker, settings) = (Talker::default(), Scripted::default(), Settings::default());
        talker.say(vec!["One two three.".into(), "Four.".into()], &mut speaker);
        talker.follow(&settings, &mut speaker, at(0)).unwrap();
        (talker, speaker, settings)
    }

    fn asked(speaker: &Scripted) -> Vec<&str> {
        speaker.asked.iter().map(|say| say.words.as_str()).collect()
    }

    #[test]
    fn one_sentence_follows_another_and_then_it_is_silent() {
        let (mut talker, mut speaker, settings) = talking();
        assert_eq!(asked(&speaker), ["One two three."]);
        speaker.comes = vec![Said::Began, Said::At(4)];
        talker.follow(&settings, &mut speaker, at(1)).unwrap();
        assert_eq!(speaker.asked.len(), 1);
        speaker.comes = vec![Said::Ended];
        talker.follow(&settings, &mut speaker, at(2)).unwrap();
        assert_eq!(asked(&speaker), ["One two three.", "Four."]);
        speaker.comes = vec![Said::Ended];
        talker.follow(&settings, &mut speaker, at(3)).unwrap();
        assert!(!talker.is_talking());
        assert_eq!(speaker.stops, 0);
    }

    #[test]
    fn another_speed_counts_from_the_word_it_is_at() {
        let (mut talker, mut speaker, mut settings) = talking();
        speaker.comes = vec![Said::At(4)];
        talker.follow(&settings, &mut speaker, at(1)).unwrap();
        settings.speed = 1.5;
        talker.change(&mut speaker);
        talker.follow(&settings, &mut speaker, at(1)).unwrap();
        assert_eq!(asked(&speaker), ["One two three.", "two three."]);
        assert_eq!(speaker.asked[1].speed, 1.5);
    }

    #[test]
    fn stopped_it_says_nothing_more() {
        let (mut talker, mut speaker, settings) = talking();
        talker.stop(&mut speaker);
        talker.follow(&settings, &mut speaker, at(1)).unwrap();
        assert_eq!((speaker.asked.len(), speaker.stops, talker.is_talking()), (1, 1, false));
    }

    #[test]
    fn a_voice_that_never_says_it_ended_does_not_hold_the_rest_back() {
        let (mut talker, mut speaker, settings) = talking();
        talker.follow(&settings, &mut speaker, at(10)).unwrap();
        assert_eq!(speaker.asked.len(), 1);
        talker.follow(&settings, &mut speaker, at(12)).unwrap();
        assert_eq!(asked(&speaker), ["One two three.", "Four."]);
    }

    #[test]
    fn a_device_with_no_voice_says_so_once() {
        let (mut talker, mut speaker, settings) = (Talker::default(), Scripted { fails: true, ..Scripted::default() }, Settings::default());
        talker.say(vec!["One.".into(), "Two.".into()], &mut speaker);
        assert_eq!(talker.follow(&settings, &mut speaker, at(0)), Err(Why::NoVoice));
        assert!(!talker.is_talking());
    }
}
