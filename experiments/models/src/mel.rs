//! mel.rs: 30 seconds of sound as the picture Whisper looks at: 80 rows of pitch, 3,000 columns of a
//! hundredth of a second. Every number in it is a formula, so there is no file to keep.

use std::f64::consts::PI;

pub const RATE: usize = 16_000;
pub const ROWS: usize = 80;
pub const COLUMNS: usize = 3_000;
const WINDOW: usize = 400;
const STEP: usize = 160;
const PITCHES: usize = WINDOW / 2 + 1;

/// The picture, row after row. Sound past 30 s is left out; shorter sound is followed by silence.
pub fn picture(samples: &[f32]) -> Vec<f32> {
    let turns = turns();
    let filters = filters();
    // The window's middle stands on the column's moment, so the start is mirrored to have something before it.
    let sample = |at: isize| samples.get(at.unsigned_abs()).copied().unwrap_or(0.0) as f64;
    let mut picture = vec![0f32; ROWS * COLUMNS];
    let mut part = [(0.0, 0.0); WINDOW];
    let mut waves = [(0.0, 0.0); WINDOW];
    for column in 0..COLUMNS {
        let start = (column * STEP) as isize - (WINDOW / 2) as isize;
        for (n, slot) in part.iter_mut().enumerate() {
            let hann = 0.5 - 0.5 * turns[n].0;
            *slot = (sample(start + n as isize) * hann, 0.0);
        }
        fourier(&part, 1, &mut waves, &turns);
        for (row, filter) in filters.iter().enumerate() {
            let power: f64 = filter.iter().map(|&(pitch, weight)| weight * (waves[pitch].0.powi(2) + waves[pitch].1.powi(2))).sum();
            picture[row * COLUMNS + column] = power.max(1e-10).log10() as f32;
        }
    }
    let loudest = picture.iter().copied().fold(f32::MIN, f32::max);
    for value in &mut picture {
        *value = (value.max(loudest - 8.0) + 4.0) / 4.0;
    }
    picture
}

/// The circle cut in 400: (cosine, sine) of each step, clockwise.
fn turns() -> [(f64, f64); WINDOW] {
    std::array::from_fn(|n| {
        let angle = -2.0 * PI * n as f64 / WINDOW as f64;
        (angle.cos(), angle.sin())
    })
}

/// The waves a piece of sound is made of. It splits the piece by 2 and by 5 until one sample is left (400 = 2⁴ × 5²).
fn fourier(input: &[(f64, f64)], stride: usize, output: &mut [(f64, f64)], turns: &[(f64, f64); WINDOW]) {
    let size = output.len();
    if size == 1 {
        output[0] = input[0];
        return;
    }
    let ways = if size.is_multiple_of(2) { 2 } else { 5 };
    let part = size / ways;
    for way in 0..ways {
        fourier(&input[way * stride..], stride * ways, &mut output[way * part..(way + 1) * part], turns);
    }
    for k in 0..part {
        let held: [(f64, f64); 5] = std::array::from_fn(|way| if way < ways { output[way * part + k] } else { (0.0, 0.0) });
        for turn in 0..ways {
            let at = turn * part + k;
            output[at] = held[..ways].iter().enumerate().fold((0.0, 0.0), |sum, (way, &(re, im))| {
                let (cos, sin) = turns[way * at * (WINDOW / size) % WINDOW];
                (sum.0 + re * cos - im * sin, sum.1 + re * sin + im * cos)
            });
        }
    }
}

/// For each row the pitches it listens to and how much (Slaney's mel scale: even up to 1,000 Hz, then by ratio).
fn filters() -> Vec<Vec<(usize, f64)>> {
    let to_mel = |hz: f64| if hz < 1000.0 { hz * 3.0 / 200.0 } else { 15.0 + (hz / 1000.0).ln() * 27.0 / 6.4f64.ln() };
    let to_hz = |mel: f64| if mel < 15.0 { mel * 200.0 / 3.0 } else { 1000.0 * ((mel - 15.0) * 6.4f64.ln() / 27.0).exp() };
    let top = to_mel(RATE as f64 / 2.0);
    let edge = |n: usize| to_hz(top * n as f64 / (ROWS + 1) as f64);
    (0..ROWS)
        .map(|row| {
            let (low, middle, high) = (edge(row), edge(row + 1), edge(row + 2));
            (0..PITCHES)
                .filter_map(|pitch| {
                    let hz = (pitch * RATE) as f64 / WINDOW as f64;
                    let weight = ((hz - low) / (middle - low)).min((high - hz) / (high - middle)) * 2.0 / (high - low);
                    (weight > 0.0).then_some((pitch, weight))
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_waves_are_the_ones_the_slow_formula_gives() {
        let input: Vec<_> = (0..WINDOW).map(|n| ((n * n % 97) as f64 - 48.0, 0.0)).collect();
        let mut fast = vec![(0.0, 0.0); WINDOW];
        fourier(&input, 1, &mut fast, &turns());
        for (k, &(re, im)) in fast.iter().enumerate() {
            let slow = input.iter().enumerate().fold((0.0, 0.0), |sum, (n, x)| {
                let angle = -2.0 * PI * (n * k) as f64 / WINDOW as f64;
                (sum.0 + x.0 * angle.cos(), sum.1 + x.0 * angle.sin())
            });
            assert!((re - slow.0).abs() < 1e-6 && (im - slow.1).abs() < 1e-6, "wave {k}");
        }
    }

    #[test]
    fn a_steady_tone_is_brightest_in_its_own_row() {
        let tone: Vec<f32> = (0..RATE).map(|n| (n as f32 * 1000.0 * std::f32::consts::TAU / RATE as f32).sin()).collect();
        let picture = picture(&tone);
        let brightest = (0..ROWS).max_by(|&a, &b| picture[a * COLUMNS + 50].total_cmp(&picture[b * COLUMNS + 50])).unwrap();
        // 1,000 Hz is mel 15, and a row is 45.245 / 81 mel wide: the middle nearest to it is that of row 26.
        assert_eq!(brightest, 26);
        assert_eq!(picture.len(), ROWS * COLUMNS);
    }

    #[test]
    fn silence_is_one_even_grey() {
        assert!(picture(&[]).iter().all(|&value| value == -1.5));
    }
}
