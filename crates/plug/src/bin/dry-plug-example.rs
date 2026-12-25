//! One plug of each kind, with no model in it: begin yours from it. The ears count the sounds they hear, and the voice
//! says each word as a tone.
//!
//! ```text
//!   cargo run -p dry-plug --bin dry-plug-example -- voice about     its model file, for models/tones.md
//! ```

use std::process::ExitCode;

use dry_plug::{Listens, Options, Speaks, Words, listens, speaks};

const RATE: usize = 16_000;

/// What the app shows of it, and what can be set. The app has no word of this in its code.
const EARS: &str = "Counts the sounds it hears.

## model
- name: Counting ears
- role: listen
- runs: plug

## parameter
- key: threshold
- name: Threshold
- about: How loud a sound is at least
- kind: number
- least: 0.01
- most: 0.5
- step: 0.01
- default: 0.05
";

const VOICE: &str = "Says every word as a tone.

## model
- name: Tones
- role: speak
- runs: plug

## parameter
- key: voice
- name: Voice
- about: How high it speaks
- kind: one-of
- choices: low, high
- default: low

## parameter
- key: speed
- name: Speed
- about: 1 is its own
- kind: number
- least: 0.5
- most: 2
- step: 0.25
- default: 1
- unit: times
";

#[derive(Default)]
struct Ears {
    threshold: f32,
    count: usize,
    /// Samples since the last loud one; none: it is quiet.
    quiet: Option<usize>,
}

/// A quarter of a second of quiet ends a sound, and a second the phrase.
const BETWEEN: usize = RATE / 4;

impl Listens for Ears {
    fn begin(&mut self, options: &Options) -> Result<(), String> {
        let threshold = options.get("threshold").and_then(|value| value.as_f64()).unwrap_or(0.05);
        *self = Ears { threshold: threshold as f32, ..Ears::default() };
        Ok(())
    }

    fn take(&mut self, sound: &[f32], tell: &mut dyn FnMut(Words)) -> Result<(), String> {
        for sample in sound {
            if sample.abs() >= self.threshold {
                if self.quiet.is_none_or(|quiet| quiet > BETWEEN) {
                    self.count += 1;
                    tell(self.words(false));
                }
                self.quiet = Some(0);
            } else if let Some(quiet) = &mut self.quiet {
                *quiet += 1;
                if *quiet >= RATE {
                    self.end(tell)?;
                }
            }
        }
        Ok(())
    }

    fn end(&mut self, tell: &mut dyn FnMut(Words)) -> Result<(), String> {
        if self.count > 0 {
            tell(self.words(true));
        }
        (self.count, self.quiet) = (0, None);
        Ok(())
    }
}

impl Ears {
    fn words(&self, is_final: bool) -> Words {
        Words { words: format!("{} sounds", self.count), is_final }
    }
}

struct Voice;

impl Speaks for Voice {
    fn say(&mut self, words: &str, options: &Options, give: &mut dyn FnMut(&[f32]) -> bool) -> Result<(), String> {
        let pitch = if options.get("voice").is_some_and(|voice| voice == "high") { 880. } else { 220. };
        let speed = options.get("speed").and_then(|value| value.as_f64()).unwrap_or(1.);
        let long = (RATE as f64 * 0.4 / speed) as usize;
        for _ in words.split_whitespace() {
            // A tone, and quiet as long as it.
            let tone = (0..long).map(|at| (at as f32 / RATE as f32 * pitch * std::f32::consts::TAU).sin() * 0.3);
            let sound: Vec<f32> = tone.chain(std::iter::repeat_n(0., long)).collect();
            if !give(&sound) {
                break;
            }
        }
        Ok(())
    }
}

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("ears") => listens(EARS, RATE, || Ok(Ears::default())),
        Some("voice") => speaks(VOICE, RATE, || Ok(Voice)),
        _ => {
            eprintln!("dry-plug-example ears|voice about|serve");
            ExitCode::FAILURE
        }
    }
}
