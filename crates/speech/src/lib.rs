//! Whisper hears and Kokoro speaks, inside our own program (docs/models.md).
//!
//! ```text
//!   sound ─► mel.rs ─► whisper.rs ─► words          words ─► phonemes.rs ─► kokoro.rs ─► sound
//!            the picture Whisper looks at                    the signs Kokoro learned from
//! ```
//!
//! `load` is all the app knows of it: a shape's name and its files in, something that hears or speaks out.

pub mod kokoro;
pub mod mel;
pub mod phonemes;
pub mod times;
pub mod whisper;

use dry_core::voice::sound::{resample, stretch};
use dry_core::voice::{Hear, Part, Say, Sound, Speak, Why, Worker, same_tongue};

/// Whatever went wrong, as a sentence.
pub type Error = Box<dyn std::error::Error + Send + Sync>;

/// Read a model of this shape: it takes a second or so, and all its memory.
pub fn load(shape: &str, parts: &[Part]) -> Result<Worker, Error> {
    match shape {
        "whisper" => Ok(Worker::Hears(Box::new(whisper::Whisper::load(read(parts, "encoder")?, read(parts, "decoder")?, &read(parts, "words")?)?))),
        "kokoro" => Ok(Worker::Speaks(Box::new(Reader::load(parts)?))),
        _ => Err(format!("no code here for the shape {shape}").into()),
    }
}

fn read(parts: &[Part], part: &str) -> Result<Vec<u8>, Error> {
    let found = parts.iter().find(|one| one.part == part).ok_or_else(|| format!("the part {part} is missing"))?;
    std::fs::read(&found.path).map_err(|why| format!("{}: {why}", found.path.display()).into())
}

impl Hear for whisper::Whisper {
    fn hear(&mut self, phrase: &Sound, language: &str) -> Result<String, Why> {
        let tongue = language.split(['-', '_']).next().unwrap_or(language);
        let samples = resample(&phrase.samples, phrase.rate, mel::RATE);
        let heard = self.look(&samples).and_then(|seen| self.words(&seen, tongue)).map_err(failed)?;
        Ok(heard.words)
    }
}

fn failed(why: Error) -> Why {
    Why::Failed(why.to_string())
}

/// Kokoro with all it needs to read: the dictionary, and a voice of each name.
struct Reader {
    kokoro: kokoro::Kokoro,
    english: phonemes::English,
    voices: Vec<(Part, kokoro::Voice)>,
}

impl Reader {
    fn load(parts: &[Part]) -> Result<Reader, Error> {
        let voice = |part: &Part| Ok::<_, Error>((part.clone(), kokoro::Voice::read(&std::fs::read(&part.path)?)?));
        Ok(Reader {
            english: phonemes::English::load(&String::from_utf8(read(parts, "phonemes")?)?)?,
            voices: parts.iter().filter(|part| part.part == "voice").map(voice).collect::<Result<_, _>>()?,
            kokoro: kokoro::Kokoro::load(read(parts, "voice-maker")?)?,
        })
    }

    /// The one picked, when it speaks the language, or else the language's own.
    fn voice(&self, what: &Say) -> Result<&(Part, kokoro::Voice), Error> {
        let mut speaks = self.voices.iter().filter(|(part, _)| same_tongue(&part.language, &what.language));
        let picked = speaks.clone().find(|(part, _)| Some(&part.name) == what.voice.as_ref());
        picked.or_else(|| speaks.next()).ok_or_else(|| format!("no voice of this model speaks {}", what.language).into())
    }
}

impl Speak for Reader {
    fn say(&mut self, what: &Say, give: &mut dyn FnMut(Sound) -> bool) -> Result<(), Why> {
        give(self.sound(what).map_err(failed)?);
        Ok(())
    }
}

impl Reader {
    fn sound(&self, what: &Say) -> Result<Sound, Error> {
        let (part, voice) = self.voice(what)?;
        let is_spanish = same_tongue(&part.language, "es");
        // The file takes only 1 or 2 as its speed. What is between is made of the sound itself, from the
        // nearer of the two: words said fast are clearer than words pressed together.
        let own = if what.speed > 1.6 { 2 } else { 1 };
        let mut samples = Vec::new();
        for piece in pieces(&what.words) {
            let words = times::written_out(piece, is_spanish);
            let signs = if is_spanish { phonemes::spanish(&words) } else { self.english.signs(&words).signs };
            for signs in kokoro::fitting(&signs) {
                samples.extend(self.kokoro.say(signs, voice, own)?);
            }
        }
        Ok(Sound { samples: stretch(&samples, kokoro::RATE, what.speed / own as f32), rate: kokoro::RATE })
    }
}

/// The lines of what is said: each is read by itself.
fn pieces(words: &str) -> impl Iterator<Item = &str> {
    words.lines().map(str::trim).filter(|line| line.chars().any(char::is_alphanumeric))
}
