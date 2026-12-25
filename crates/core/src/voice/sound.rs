//! Sound as numbers: wav files (one channel, 16 bit), the same sound with another number of samples a
//! second, and the same words faster or slower at the same pitch.

/// Samples from -1 to 1, and how many there are in a second.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sound {
    pub samples: Vec<f32>,
    pub rate: usize,
}

impl Sound {
    /// In seconds.
    pub fn lasts(&self) -> f32 {
        self.samples.len() as f32 / self.rate.max(1) as f32
    }
}

/// The sound in a wav file.
pub fn read(file: &[u8]) -> Result<Sound, String> {
    if file.get(..4) != Some(b"RIFF") || file.get(8..12) != Some(b"WAVE") {
        return Err("this is no wav file".to_string());
    }
    let (mut at, mut rate) = (12, None);
    while let Some(head) = file.get(at..at + 8) {
        let size = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        // (A server that writes while it speaks does not know the size yet, and says the most there is.)
        let end = (at + 8).saturating_add(size);
        let body = file.get(at + 8..if &head[..4] == b"data" { end.min(file.len()) } else { end }).ok_or("the wav file ends too early")?;
        match &head[..4] {
            b"fmt " if body.len() >= 16 => {
                let (channels, bits) = (u16::from_le_bytes([body[2], body[3]]), u16::from_le_bytes([body[14], body[15]]));
                if (channels, bits) != (1, 16) {
                    return Err(format!("only one channel of 16 bit is read, this has {channels} of {bits}"));
                }
                rate = Some(u32::from_le_bytes([body[4], body[5], body[6], body[7]]) as usize);
            }
            b"data" => {
                let samples = body.as_chunks().0.iter().map(|&two| i16::from_le_bytes(two) as f32 / 32768.0).collect();
                return Ok(Sound { samples, rate: rate.filter(|rate| *rate > 0).ok_or("the wav file does not say how fast it is")? });
            }
            _ => {}
        }
        at = end.saturating_add(size % 2);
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
    if from == to || samples.is_empty() {
        return samples.to_vec();
    }
    (0..samples.len() * to / from).map(|n| between(samples, n as f64 * from as f64 / to as f64, from, to)).collect()
}

/// How many samples on each side one of the new rate is made of.
fn reach(from: usize, to: usize) -> f64 {
    16.0 / (to as f64 / from as f64).min(1.0)
}

/// The sound at `middle`, which may lie between two samples.
fn between(samples: &[f32], middle: f64, from: usize, to: usize) -> f32 {
    let (cut, reach) = ((to as f64 / from as f64).min(1.0), reach(from, to));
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
}

/// `resample` for sound that comes in pieces: the same samples as if it had come whole.
pub struct Resampler {
    from: usize,
    to: usize,
    /// What the next samples are still made of, and how many were let go before it.
    kept: Vec<f32>,
    gone: usize,
    /// Samples given.
    given: usize,
}

impl Resampler {
    pub fn new(from: usize, to: usize) -> Resampler {
        Resampler { from: from.max(1), to: to.max(1), kept: Vec::new(), gone: 0, given: 0 }
    }

    pub fn more(&mut self, samples: &[f32]) -> Vec<f32> {
        if self.from == self.to {
            return samples.to_vec();
        }
        self.kept.extend_from_slice(samples);
        let whole = (self.gone + self.kept.len()) as f64 - reach(self.from, self.to) - 1.0;
        self.give(|_, middle| middle <= whole)
    }

    /// The last of it.
    pub fn end(mut self) -> Vec<f32> {
        let all = (self.gone + self.kept.len()) * self.to / self.from;
        if self.from == self.to { Vec::new() } else { self.give(|n, _| n < all) }
    }

    fn give(&mut self, can: impl Fn(usize, f64) -> bool) -> Vec<f32> {
        let mut made = Vec::new();
        let middle = |n: usize| n as f64 * self.from as f64 / self.to as f64;
        while can(self.given, middle(self.given)) {
            made.push(between(&self.kept, middle(self.given) - self.gone as f64, self.from, self.to));
            self.given += 1;
        }
        let past = ((middle(self.given) - reach(self.from, self.to)).floor().max(0.0) as usize).saturating_sub(self.gone).min(self.kept.len());
        self.kept.drain(..past);
        self.gone += past;
        made
    }
}

/// The same words in less time (`speed` over 1) or in more, at the same pitch: short pieces are laid over
/// one another nearer together or further apart, each moved a little to where it fits what is there.
pub fn stretch(samples: &[f32], rate: usize, speed: f32) -> Vec<f32> {
    // 30 ms of a piece, half of it over the one before; it may be moved by 8 ms, more than a deep voice's wave half.
    let (piece, reach) = (rate * 30 / 1_000 / 2 * 2, rate * 8 / 1_000);
    let hop = piece / 2;
    if (speed - 1.).abs() < 0.01 || samples.len() < piece * 2 + reach || speed <= 0. {
        return samples.to_vec();
    }
    let rises = |at: usize| 0.5 - 0.5 * (at as f32 / piece as f32 * std::f32::consts::TAU).cos();
    let many = (samples.len() as f32 / speed) as usize / hop;
    let mut made = vec![0.; (many + 1) * hop];
    // The first half has nothing to be laid over.
    made[..hop].copy_from_slice(&samples[..hop]);
    let mut before = 0;
    for n in 0..many.saturating_sub(1) {
        let wanted = (n as f32 * hop as f32 * speed) as usize;
        // What would follow the last piece by itself: the new one is to sound like it.
        let follows = &samples[(before + hop).min(samples.len())..(before + piece).min(samples.len())];
        let from = if n == 0 { 0 } else { fits(samples, follows, wanted.saturating_sub(reach)..wanted + reach) };
        if from + piece > samples.len() {
            made.truncate(n * hop + hop);
            break;
        }
        for (at, sample) in samples[from..from + piece].iter().enumerate() {
            let share = if n == 0 && at < hop { 0. } else { rises(at) };
            made[n * hop + at] += sample * share;
        }
        before = from;
    }
    made
}

/// Where in `places` the samples are most like `like`: the one with the highest likeness (every second sample is enough).
fn fits(samples: &[f32], like: &[f32], places: std::ops::Range<usize>) -> usize {
    let likeness = |from: usize| {
        let (mut both, mut own) = (0., 1e-6);
        for (a, b) in like.iter().zip(&samples[from..]).step_by(2) {
            both += a * b;
            own += b * b;
        }
        both / f32::sqrt(own)
    };
    let last = samples.len().saturating_sub(like.len());
    let start = places.start.min(last);
    (start..places.end.min(last)).max_by(|a, b| likeness(*a).total_cmp(&likeness(*b))).unwrap_or(start)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, rate: usize) -> Vec<f32> {
        (0..rate).map(|n| 0.5 * (n as f32 * hz * std::f32::consts::TAU / rate as f32).sin()).collect()
    }

    #[test]
    fn sound_that_comes_in_pieces_is_resampled_as_if_it_came_whole() {
        let sound: Vec<f32> = (0..9_000).map(|n| (n as f32 * 0.05).sin()).collect();
        for (from, to) in [(48_000, 16_000), (44_100, 16_000), (16_000, 24_000), (16_000, 16_000)] {
            let mut resampler = Resampler::new(from, to);
            let mut made: Vec<f32> = sound.chunks(700).flat_map(|piece| resampler.more(piece)).collect();
            made.extend(resampler.end());
            let whole = resample(&sound, from, to);
            assert_eq!(made.len(), whole.len(), "{from} to {to}");
            assert!(made.iter().zip(&whole).all(|(a, b)| (a - b).abs() < 1e-4), "{from} to {to}");
        }
    }

    #[test]
    fn a_wav_file_comes_back_as_it_was() {
        let sound = tone(300.0, 24_000);
        let Sound { samples: back, rate } = read(&write(&sound, 24_000)).unwrap();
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

    /// How often it goes from below to above nothing, in a second.
    fn pitch(samples: &[f32], rate: usize) -> f32 {
        let crossings = samples.windows(2).filter(|two| two[0] < 0. && two[1] >= 0.).count();
        crossings as f32 * rate as f32 / samples.len() as f32
    }

    #[test]
    fn words_said_faster_or_slower_keep_their_pitch_and_have_no_gaps() {
        let sound = tone(200.0, 24_000);
        for speed in [0.5, 0.75, 1.25, 1.5, 2.] {
            let other = stretch(&sound, 24_000, speed);
            let lasts = other.len() as f32 / sound.len() as f32;
            assert!((lasts * speed - 1.).abs() < 0.06, "{speed}: {lasts}");
            assert!((pitch(&other, 24_000) - 200.).abs() < 8., "{speed}: {}", pitch(&other, 24_000));
            let middle = &other[2_000..other.len() - 2_000];
            let quietest = middle.chunks(240).map(|part| part.iter().fold(0f32, |most, sample| most.max(sample.abs()))).fold(1., f32::min);
            assert!(quietest > 0.4, "{speed}: a gap, {quietest}");
        }
        assert_eq!(stretch(&sound, 24_000, 1.), sound);
        assert_eq!(stretch(&[0.1; 20], 24_000, 2.), [0.1; 20]);
    }
}
