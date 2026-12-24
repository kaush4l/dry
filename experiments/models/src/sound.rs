//! sound.rs: wav files (one channel, 16 bit), and sound at another number of samples a second.

use crate::Error;

/// A wav file's samples, from -1 to 1, and how many there are in a second.
pub fn read(file: &[u8]) -> Result<(Vec<f32>, usize), Error> {
    if file.get(..4) != Some(b"RIFF") || file.get(8..12) != Some(b"WAVE") {
        return Err("this is no wav file".into());
    }
    let (mut at, mut rate) = (12, None);
    while let Some(head) = file.get(at..at + 8) {
        let size = u32::from_le_bytes(head[4..].try_into()?) as usize;
        let body = file.get(at + 8..(at + 8).saturating_add(size)).ok_or("the wav file ends too early")?;
        match &head[..4] {
            b"fmt " if body.len() >= 16 => {
                let (channels, bits) = (u16::from_le_bytes([body[2], body[3]]), u16::from_le_bytes([body[14], body[15]]));
                if (channels, bits) != (1, 16) {
                    return Err(format!("only one channel of 16 bit is read, this has {channels} of {bits}").into());
                }
                rate = Some(u32::from_le_bytes(body[4..8].try_into()?) as usize);
            }
            b"data" => {
                let samples = body.as_chunks().0.iter().map(|&two| i16::from_le_bytes(two) as f32 / 32768.0).collect();
                return Ok((samples, rate.ok_or("the wav file does not say how fast it is")?));
            }
            _ => {}
        }
        at += 8 + size + size % 2;
    }
    Err("the wav file holds no sound".into())
}

/// Samples as a wav file.
pub fn write(samples: &[f32], rate: usize) -> Vec<u8> {
    let (size, rate) = (samples.len() as u32 * 2, rate as u32);
    let mut file = Vec::with_capacity(44 + samples.len() * 2);
    file.extend(b"RIFF");
    file.extend((36 + size).to_le_bytes());
    file.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    file.extend(rate.to_le_bytes());
    file.extend((rate * 2).to_le_bytes());
    file.extend(b"\x02\0\x10\0data");
    file.extend(size.to_le_bytes());
    file.extend(samples.iter().flat_map(|sample| ((sample.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()));
    file
}

/// The same sound with fewer or more samples a second. What the new rate cannot hold is filtered out, not folded back.
pub fn resample(samples: &[f32], from: usize, to: usize) -> Vec<f32> {
    if from == to {
        return samples.to_vec();
    }
    const REACH: f64 = 16.0;
    let cut = (to as f64 / from as f64).min(1.0);
    let reach = REACH / cut;
    (0..samples.len() * to / from)
        .map(|n| {
            let middle = n as f64 * from as f64 / to as f64;
            let first = (middle - reach).ceil().max(0.0) as usize;
            let last = ((middle + reach).floor() as usize).min(samples.len() - 1);
            let sum: f64 = (first..=last)
                .map(|at| {
                    let away = at as f64 - middle;
                    let x = away * cut * std::f64::consts::PI;
                    let wave = if x.abs() < 1e-9 { 1.0 } else { x.sin() / x };
                    let window = 0.5 + 0.5 * (away / reach * std::f64::consts::PI).cos();
                    samples[at] as f64 * wave * window * cut
                })
                .sum();
            sum as f32
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, rate: usize) -> Vec<f32> {
        (0..rate).map(|n| 0.5 * (n as f32 * hz * std::f32::consts::TAU / rate as f32).sin()).collect()
    }

    #[test]
    fn a_wav_file_comes_back_as_it_was() {
        let sound = tone(300.0, 24_000);
        let (back, rate) = read(&write(&sound, 24_000)).unwrap();
        assert_eq!((back.len(), rate), (sound.len(), 24_000));
        assert!(sound.iter().zip(&back).all(|(a, b)| (a - b).abs() < 1e-3));
        assert!(read(b"RIFF").is_err());
    }

    #[test]
    fn a_tone_keeps_its_pitch_and_one_too_high_is_gone() {
        let middle = 2_000..14_000;
        let same = resample(&tone(440.0, 24_000), 24_000, 16_000);
        assert_eq!(same.len(), 16_000);
        let wanted = tone(440.0, 16_000);
        assert!(middle.clone().all(|n| (same[n] - wanted[n]).abs() < 0.01));
        let gone = resample(&tone(10_000.0, 24_000), 24_000, 16_000);
        assert!(middle.into_iter().all(|n| gone[n].abs() < 0.01));
    }
}
