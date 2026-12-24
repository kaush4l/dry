//! Cuts the microphone's sound into phrases, for what hears only a finished piece of it: a phrase begins
//! when someone is loud enough, and ends when they are quiet for a while. What was never loud enough is
//! dropped: a model that is given silence writes words nobody said.

use super::level;
use super::sound::Sound;

/// How much is looked at together, in parts of a second.
const LOOKS: usize = 10;
/// How much from before the first loud moment belongs to a phrase: a word may begin softly.
const BEFORE: usize = 3;
/// How many loud moments a phrase has at least: one alone is a knock on the table.
const LEAST: usize = 2;
/// The longest phrase, in seconds: a model hears 30 at once.
const LONGEST: usize = 28;

pub struct Phrases {
    /// In looks: how long it is quiet at the end of a phrase.
    quiet: usize,
    loudness: f32,
    rate: usize,
    /// What is not a whole look yet.
    rest: Vec<f32>,
    /// The phrase, or while none has begun the moments before it.
    phrase: Vec<f32>,
    has_begun: bool,
    loud: usize,
    quiet_for: usize,
}

impl Phrases {
    /// `quiet` in seconds; `loudness` as `level` counts it, 0 to 1.
    pub fn new(quiet: f32, loudness: f32) -> Phrases {
        Phrases { quiet: ((quiet * LOOKS as f32).round() as usize).max(1), loudness, rate: 0, rest: Vec::new(), phrase: Vec::new(), has_begun: false, loud: 0, quiet_for: 0 }
    }

    /// More sound: the phrases that are whole with it.
    pub fn take(&mut self, sound: &Sound) -> Vec<Sound> {
        // Another microphone, with another number of samples: what it had is a phrase of its own.
        let mut whole: Vec<Sound> = if sound.rate != self.rate { self.end().into_iter().collect() } else { Vec::new() };
        self.rate = sound.rate;
        self.rest.extend(&sound.samples);
        let look = (self.rate / LOOKS).max(1);
        while self.rest.len() >= look {
            let next: Vec<f32> = self.rest.drain(..look).collect();
            whole.extend(self.look(&next));
        }
        whole
    }

    /// Nothing more comes: what was being said, if anything was.
    pub fn end(&mut self) -> Option<Sound> {
        self.phrase.append(&mut self.rest);
        self.cut()
    }

    fn look(&mut self, samples: &[f32]) -> Option<Sound> {
        let is_loud = level(samples) >= self.loudness;
        self.phrase.extend(samples);
        if is_loud {
            (self.has_begun, self.quiet_for) = (true, 0);
            self.loud += 1;
        } else if self.has_begun {
            self.quiet_for += 1;
        } else {
            let kept = samples.len() * BEFORE;
            self.phrase.drain(..self.phrase.len().saturating_sub(kept));
        }
        let is_long = self.phrase.len() >= LONGEST * self.rate;
        (self.has_begun && (self.quiet_for >= self.quiet || is_long)).then(|| self.cut()).flatten()
    }

    fn cut(&mut self) -> Option<Sound> {
        let samples = std::mem::take(&mut self.phrase);
        let is_said = std::mem::take(&mut self.has_begun) && std::mem::take(&mut self.loud) >= LEAST;
        self.quiet_for = 0;
        self.loud = 0;
        is_said.then_some(Sound { samples, rate: self.rate })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: usize = 1_000;

    fn of(seconds: f32, loud: f32) -> Sound {
        Sound { samples: (0..(seconds * RATE as f32) as usize).map(|n| if n % 2 == 0 { loud } else { -loud }).collect(), rate: RATE }
    }

    #[test]
    fn a_phrase_ends_where_it_is_quiet_and_silence_is_none() {
        let mut phrases = Phrases::new(0.6, 0.25);
        assert_eq!(phrases.take(&of(20., 0.0001)), [], "silence is never a phrase");
        assert_eq!(phrases.take(&of(1., 0.2)), []);
        let whole = phrases.take(&of(1., 0.0001));
        assert_eq!(whole.len(), 1);
        // A moment before it, itself, and the quiet that ended it.
        assert!((whole[0].lasts() - 1.9).abs() < 0.05, "{}", whole[0].lasts());
        assert_eq!(phrases.end(), None);
    }

    #[test]
    fn what_is_being_said_at_the_end_is_a_phrase_and_a_knock_is_none() {
        let mut phrases = Phrases::new(0.6, 0.25);
        phrases.take(&of(0.75, 0.2));
        assert!((phrases.end().unwrap().lasts() - 0.75).abs() < 0.01);
        phrases.take(&of(0.1, 0.5));
        assert_eq!(phrases.take(&of(2., 0.0001)), []);
        assert_eq!(phrases.end(), None);
    }

    #[test]
    fn who_never_pauses_is_cut_before_it_is_too_long_for_a_model() {
        let mut phrases = Phrases::new(0.6, 0.25);
        let whole = phrases.take(&of(60., 0.2));
        assert_eq!(whole.iter().map(Sound::lasts).collect::<Vec<_>>(), [28., 28.]);
    }

    #[test]
    fn another_microphone_begins_another_phrase() {
        let mut phrases = Phrases::new(0.6, 0.25);
        phrases.take(&of(1., 0.2));
        let whole = phrases.take(&Sound { rate: 2 * RATE, ..of(0.2, 0.2) });
        assert_eq!((whole.len(), whole[0].rate), (1, RATE));
    }
}
