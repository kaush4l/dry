//! The ears and the voice of a server's machine, lent to the devices paired with it: the models that the person
//! picked there to listen and to speak. A browser page starts no program, so its microphone's sound becomes words
//! there, and words become sound there:
//!
//! | route                  | sends     | gets back |
//! |------------------------|-----------|-----------|
//! | `GET  /v1/voice`       | nothing   | `Lent`: who listens and who speaks there |
//! | `POST /v1/voice/ready` | nothing   | `Done`: both are being read into memory |
//! | `POST /v1/voice/hear`  | `HearAsk`: the next piece of what the microphone heard | `HeardThere`: the words that came since |
//! | `POST /v1/voice/say`   | `SayAsk`  | sound, while it is made: 4 bytes that say how many samples a second, then the samples, of 16 bits each (both little-endian) |
//!
//! Any paired device may see who does it. Only the remote control may ask one. Which model it is, is picked on that
//! machine and nowhere else: a device names no program.

use serde::{Deserialize, Serialize};

use crate::voice::Live;

pub const VOICE: &str = "/v1/voice";

/// The samples in a second of what a device sends to be heard.
pub const HEARD_RATE: usize = 16_000;

/// The most seconds of sound in one `HearAsk`: it stays under what a request may hold.
pub const MOST_HEARD: f32 = 1.;

/// Who listens and who speaks on the machine; none: nobody that could for a device.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Lent {
    /// The machine's name.
    pub computer: String,
    /// Whether this device may ask them.
    pub may_use: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hears: Option<LentModel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaks: Option<LentModel>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LentModel {
    pub name: String,
    /// `en`, `de`; none: any.
    #[serde(default)]
    pub languages: Vec<String>,
}

impl LentModel {
    pub fn knows(&self, language: &str) -> bool {
        let tongue = language.split(['-', '_']).next().unwrap_or_default();
        self.languages.is_empty() || self.languages.iter().any(|known| known.eq_ignore_ascii_case(tongue))
    }
}

/// What came of one listening since the last ask, in order: it begins, or goes on, or ends.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HearAsk {
    /// The device's own name for this listening.
    pub listening: String,
    /// It begins with this, in this language.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub begin: Option<String>,
    /// Samples of 16 bits, `HEARD_RATE` a second, as base64.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sound: String,
    /// Nothing more is said: the last words are to come, then `Over`.
    #[serde(default)]
    pub end: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HeardThere {
    pub came: Vec<Came>,
}

/// `voice::Live`, as it travels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Came {
    Words { words: String, is_final: bool },
    Over,
}

impl From<Live> for Came {
    fn from(live: Live) -> Came {
        match live {
            Live::Words { words, is_final } => Came::Words { words, is_final },
            Live::Over => Came::Over,
        }
    }
}

impl From<Came> for Live {
    fn from(came: Came) -> Live {
        match came {
            Came::Words { words, is_final } => Live::Words { words, is_final },
            Came::Over => Live::Over,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SayAsk {
    pub words: String,
    pub language: String,
    /// 1 is the voice's own speed.
    pub speed: f32,
}

/// Samples from -1 to 1 as they travel: 16 bits each, the small byte first.
pub fn packed(samples: &[f32]) -> Vec<u8> {
    samples.iter().flat_map(|sample| ((sample.clamp(-1., 1.) * 32767.) as i16).to_le_bytes()).collect()
}

/// The same back. (An odd byte at the end is half a sample, and none.)
pub fn unpacked(bytes: &[u8]) -> Vec<f32> {
    bytes.as_chunks().0.iter().map(|&two| f32::from(i16::from_le_bytes(two)) / 32768.).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_comes_back_as_it_was_and_too_loud_is_as_loud_as_can_be() {
        let back = unpacked(&packed(&[0., 0.5, -0.5, 3.]));
        for (is, was) in back.iter().zip([0., 0.5, -0.5, 1.]) {
            assert!((is - was).abs() < 0.001, "{is} {was}");
        }
        assert_eq!(unpacked(&[0, 0, 7]).len(), 1);
    }

    #[test]
    fn one_ask_fits_a_request() {
        let sound = (HEARD_RATE as f32 * MOST_HEARD) as usize * 2;
        assert!(sound.div_ceil(3) * 4 + 1024 < 64 * 1024);
    }

    #[test]
    fn a_model_that_names_no_language_knows_all() {
        assert!(LentModel::default().knows("de-DE"));
        let english = LentModel { languages: vec!["en".into()], ..LentModel::default() };
        assert!(english.knows("en-GB") && !english.knows("de-DE"));
    }
}
