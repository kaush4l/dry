//! kokoro.rs: the signs of a sentence to sound, in one of the voices. One graph, one step.

use rten::{Model, NodeId, ValueOrView};
use rten_tensor::prelude::*;
use rten_tensor::{NdTensor, Tensor};
use uccharan::profile::kokoro_ids;

use crate::Error;

pub const RATE: usize = 24_000;
/// The most signs it can say at once.
pub const MOST_SIGNS: usize = 510;
/// How many numbers describe a voice, for each length of a sentence.
const WIDE: usize = 256;

pub struct Kokoro {
    model: Model,
    signs: NodeId,
    voice: NodeId,
    speed: NodeId,
}

/// A voice: one row of numbers for each length of a sentence, from 1 sign to 510.
pub struct Voice(Vec<f32>);

impl Voice {
    pub fn read(file: &[u8]) -> Result<Voice, Error> {
        if file.len() != MOST_SIGNS * WIDE * 4 {
            return Err(format!("a voice is {} bytes long, this file {}", MOST_SIGNS * WIDE * 4, file.len()).into());
        }
        Ok(Voice(file.as_chunks().0.iter().map(|&four| f32::from_le_bytes(four)).collect()))
    }
}

impl Kokoro {
    pub fn load(file: Vec<u8>) -> Result<Kokoro, Error> {
        let model = Model::load(file)?;
        let named = |names: &[&str]| names.iter().find_map(|name| model.find_node(name)).ok_or_else(|| format!("the graph has no input {names:?}"));
        Ok(Kokoro { signs: named(&["input_ids", "tokens"])?, voice: named(&["style", "ref_s"])?, speed: named(&["speed"])?, model })
    }

    /// Sound (24,000 samples a second) for the signs of one sentence. The file we have takes a whole number as its
    /// speed (1, or twice as fast), though Kokoro itself takes any: slower and a little faster need another export.
    pub fn say(&self, signs: &str, voice: &Voice, speed: i32) -> Result<Vec<f32>, Error> {
        let many = signs.chars().count();
        if !(1..=MOST_SIGNS).contains(&many) {
            return Err(format!("one sentence is 1 to {MOST_SIGNS} signs long, this is {many}").into());
        }
        let ids: Vec<i32> = kokoro_ids(signs).into_iter().map(|id| id as i32).collect();
        let row = &voice.0[(many - 1) * WIDE..many * WIDE];
        let inputs: Vec<(NodeId, ValueOrView)> = vec![
            (self.signs, NdTensor::from_data([1, ids.len()], ids).into()),
            (self.voice, NdTensor::from_data([1, WIDE], row.to_vec()).into()),
            (self.speed, NdTensor::from_data([1], vec![speed]).into()),
        ];
        let sound: Tensor<f32> = self.model.run(inputs, &self.model.output_ids()[..1], None)?.remove(0).try_into()?;
        Ok(sound.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_of_another_size_is_no_voice() {
        assert!(Voice::read(&[0; 16]).is_err());
        assert!(Voice::read(&vec![0; 522_240]).is_ok());
    }
}
