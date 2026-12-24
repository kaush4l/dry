//! page.rs: hearing and speaking for a page. They run in a worker, because a calculation holds its thread; and a
//! worker that is ended gives its memory back, which a page's own wasm memory never does.

use rten_tensor::Tensor;
use wasm_bindgen::prelude::*;

use crate::kokoro::{Kokoro, Voice};
use crate::phonemes::{English, spanish};
use crate::whisper::Whisper;

type Said<T> = Result<T, JsError>;

fn sentence(why: crate::Error) -> JsError {
    JsError::new(&why.to_string())
}

#[wasm_bindgen]
pub struct Ear {
    whisper: Whisper,
    seen: Option<Tensor<f32>>,
}

#[wasm_bindgen]
impl Ear {
    #[wasm_bindgen(constructor)]
    pub fn new(encoder: Vec<u8>, decoder: Vec<u8>, vocab: &[u8]) -> Said<Ear> {
        Ok(Ear { whisper: Whisper::load(encoder, decoder, vocab).map_err(sentence)?, seen: None })
    }

    /// The first half: up to 30 s of sound, 16,000 samples a second.
    pub fn look(&mut self, samples: &[f32]) -> Said<()> {
        self.seen = Some(self.whisper.look(samples).map_err(sentence)?);
        Ok(())
    }

    /// The second half: the words in what `look` saw.
    pub fn words(&self, language: &str) -> Said<String> {
        let seen = self.seen.as_ref().ok_or_else(|| JsError::new("nothing was looked at yet"))?;
        Ok(self.whisper.words(seen, language).map_err(sentence)?.words)
    }
}

#[wasm_bindgen]
pub struct Mouth {
    kokoro: Kokoro,
    english: English,
}

#[wasm_bindgen]
impl Mouth {
    #[wasm_bindgen(constructor)]
    pub fn new(kokoro: Vec<u8>, gold: &str) -> Said<Mouth> {
        Ok(Mouth { kokoro: Kokoro::load(kokoro).map_err(sentence)?, english: English::load(gold).map_err(sentence)? })
    }

    /// Sound, 24,000 samples a second, for one sentence in `en` or `es`.
    pub fn say(&self, text: &str, language: &str, voice: &[u8]) -> Said<Vec<f32>> {
        let signs = if language == "es" { spanish(text) } else { self.english.signs(text).signs };
        self.kokoro.say(&signs, &Voice::read(voice).map_err(sentence)?, 1).map_err(sentence)
    }
}

/// A wav file as samples Whisper takes.
#[wasm_bindgen]
pub fn samples(file: &[u8]) -> Said<Vec<f32>> {
    let (samples, rate) = crate::sound::read(file).map_err(sentence)?;
    Ok(crate::sound::resample(&samples, rate, crate::mel::RATE))
}
