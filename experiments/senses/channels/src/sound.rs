//! sound.rs: a clip of sound as numbers, its level, and its WAV file. One voice (mono).

/// The rate speech models listen at.
pub const SPEECH_RATE: u32 = 16_000;
/// Quieter than any room: what silence is called, as a logarithm has no value for 0.
const SILENCE: f32 = -120.0;
/// A WAV file's header, when it has only the two parts it needs.
const HEADER: usize = 44;

#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub rate: u32,
    /// Each from -1 to 1.
    pub samples: Vec<f32>,
}

impl Clip {
    pub fn seconds(&self) -> f32 {
        self.samples.len() as f32 / self.rate as f32
    }

    /// The loudest moment, in dB under the loudest there can be (0).
    pub fn peak(&self) -> f32 {
        in_decibels(self.samples.iter().fold(0.0, |loudest, sample| loudest.max(sample.abs())))
    }

    /// How loud it is over its whole length, in the same dB.
    pub fn level(&self) -> f32 {
        level(&self.samples)
    }

    /// The same clip at another rate: each new sample is the mean of the old ones it covers, or the
    /// nearest one when the new rate is higher.
    pub fn at_rate(&self, rate: u32) -> Clip {
        if rate == self.rate || self.samples.is_empty() {
            return Clip { rate, samples: self.samples.clone() };
        }
        let step = self.rate as f64 / rate as f64;
        let count = (self.samples.len() as f64 / step).floor() as usize;
        let mut samples = Vec::with_capacity(count);
        for i in 0..count {
            let from = ((i as f64 * step) as usize).min(self.samples.len() - 1);
            let to = (((i + 1) as f64 * step) as usize).clamp(from + 1, self.samples.len());
            let covered = &self.samples[from..to];
            samples.push(covered.iter().sum::<f32>() / covered.len() as f32);
        }
        Clip { rate, samples }
    }

    /// A WAV file: 16-bit whole numbers.
    pub fn wav(&self) -> Vec<u8> {
        let length = self.samples.len() as u32 * 2;
        let mut file = Vec::with_capacity(HEADER + length as usize);
        file.extend(b"RIFF");
        file.extend((HEADER as u32 - 8 + length).to_le_bytes());
        file.extend(b"WAVEfmt ");
        file.extend(16u32.to_le_bytes());
        file.extend(1u16.to_le_bytes()); // plain numbers, not packed
        file.extend(1u16.to_le_bytes()); // one voice
        file.extend(self.rate.to_le_bytes());
        file.extend((self.rate * 2).to_le_bytes());
        file.extend(2u16.to_le_bytes());
        file.extend(16u16.to_le_bytes());
        file.extend(b"data");
        file.extend(length.to_le_bytes());
        for sample in &self.samples {
            file.extend(((sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16).to_le_bytes());
        }
        file
    }

    /// Reads a 16-bit, one-voice WAV file: its parts may come in any order, with others between.
    pub fn from_wav(file: &[u8]) -> Result<Clip, String> {
        if file.len() < 12 || &file[..4] != b"RIFF" || &file[8..12] != b"WAVE" {
            return Err("not a WAV file".into());
        }
        let mut rate = None;
        let mut at = 12;
        while at + 8 <= file.len() {
            let length = u32::from_le_bytes([file[at + 4], file[at + 5], file[at + 6], file[at + 7]]) as usize;
            let part = &file[at + 8..(at + 8).saturating_add(length).min(file.len())];
            match (&file[at..at + 4], rate) {
                (b"fmt ", _) if part.len() >= 16 => {
                    let (voices, bits) = (u16::from_le_bytes([part[2], part[3]]), u16::from_le_bytes([part[14], part[15]]));
                    if (voices, bits) != (1, 16) {
                        return Err(format!("a WAV file of {voices} voices and {bits} bits; this reads 1 and 16"));
                    }
                    rate = Some(u32::from_le_bytes([part[4], part[5], part[6], part[7]]));
                }
                (b"data", Some(rate)) => {
                    let samples = part.as_chunks::<2>().0.iter().map(|two| i16::from_le_bytes(*two) as f32 / i16::MAX as f32);
                    return Ok(Clip { rate, samples: samples.collect() });
                }
                _ => {}
            }
            // A part of odd length is followed by one empty byte.
            at = at.saturating_add(8 + length + length % 2);
        }
        Err("a WAV file with no sound in it".into())
    }
}

pub fn level(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return SILENCE;
    }
    let power = samples.iter().map(|sample| sample * sample).sum::<f32>() / samples.len() as f32;
    in_decibels(power.sqrt())
}

/// 1 is 0 dB, a tenth is -20 dB.
fn in_decibels(loudness: f32) -> f32 {
    if loudness <= 0.0 { SILENCE } else { (20.0 * loudness.log10()).max(SILENCE) }
}

/// A level as a bar, 0 (silent) to 1 (loudest): -60 dB and under is 0.
pub fn as_bar(decibels: f32) -> f32 {
    ((decibels + 60.0) / 60.0).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, loudness: f32) -> Clip {
        let samples = (0..rate).map(|i| loudness * (i as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin()).collect();
        Clip { rate, samples }
    }

    #[test]
    fn a_half_loud_tone_measures_6_db_down_at_its_peak_and_9_over_all() {
        let clip = tone(48_000, 0.5);
        assert!((clip.peak() + 6.0).abs() < 0.1, "{}", clip.peak());
        assert!((clip.level() + 9.0).abs() < 0.1, "{}", clip.level());
        assert_eq!(level(&[0.0; 10]), SILENCE);
    }

    #[test]
    fn a_clip_keeps_its_length_and_level_through_16_khz_and_a_wav_file() {
        let clip = tone(48_000, 0.5).at_rate(SPEECH_RATE);
        let back = Clip::from_wav(&clip.wav()).unwrap();
        assert_eq!((back.rate, back.samples.len()), (16_000, 16_000));
        assert!((back.level() + 9.0).abs() < 0.2, "{}", back.level());
    }

    #[test]
    fn a_broken_wav_file_is_an_error_and_never_a_crash() {
        let whole = tone(8_000, 0.5).wav();
        for length in 0..60 {
            // Cut short: either refused, or read as far as it goes.
            let _ = Clip::from_wav(&whole[..length]);
        }
        assert!(Clip::from_wav(b"hello").is_err());
    }
}
