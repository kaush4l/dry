//! Hearing and speaking on a Mac, by what the system has: the microphone (AVAudioEngine), its
//! recogniser, held to this computer (Speech), and its voices (AVSpeechSynthesizer).
//!
//! ```text
//!   allowed.rs   whether the app may listen, and the system's questions to the person
//!   listener.rs  the microphone into one recognition task after another
//!   speaker.rs   words into a voice
//!   plain.rs     the microphone and the loudspeaker as sound alone, for a model of the app's own
//!   check.rs     the same into sound nobody hears, for `--check-senses`
//! ```
//!
//! What is decided over them is in the core (`dry_core::voice`), and tested there.

pub mod allowed;
mod check;
mod listener;
mod plain;
mod speaker;

pub use check::lasts;
pub use listener::Microphone;
pub use plain::{PlainLoudspeaker, PlainMicrophone};
pub use speaker::MacVoice;
