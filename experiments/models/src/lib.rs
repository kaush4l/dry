//! models: Whisper hears and Kokoro speaks, inside our own program (docs/models.md, step 1).
//!
//! ```text
//! sound ─► mel.rs ─► whisper.rs ─► words          words ─► phonemes.rs ─► kokoro.rs ─► sound
//! ```
//!
//! `mel.rs`      sound as the picture Whisper looks at
//! `whisper.rs`  the picture to words
//! `phonemes.rs` words to the signs Kokoro reads
//! `kokoro.rs`   the signs to sound
//! `sound.rs`    wav files, and another number of samples a second
//! `score.rs`    how many words were heard wrong
//! `page.rs`     the same four for a page's worker

pub mod kokoro;
pub mod mel;
#[cfg(target_family = "wasm")]
mod page;
pub mod phonemes;
pub mod score;
pub mod sound;
pub mod whisper;

/// Whatever went wrong, as a sentence.
pub type Error = Box<dyn std::error::Error + Send + Sync>;
