//! whisper.rs: the picture of a sound to words. Two graphs: the encoder looks at the picture once, the decoder
//! then says one piece of a word at a time and is given what it said before.

use rten::{Model, NodeId, Value, ValueOrView};
use rten_tensor::prelude::*;
use rten_tensor::{NdTensor, Tensor};

use crate::{Error, mel};

/// The ids `vocab.json` does not list: the file ends with END, and what follows is Whisper's own order.
const END: usize = 50257;
const START: i32 = 50258;
const LANGUAGES: [(&str, i32); 6] = [("en", 50259), ("de", 50261), ("es", 50262), ("fr", 50265), ("pt", 50267), ("it", 50274)];
const WRITE_DOWN: i32 = 50359;
const NO_TIMES: i32 = 50363;
/// Whisper's own limit: half of the 448 places it has.
const MOST_PIECES: usize = 224;

pub struct Whisper {
    encoder: Model,
    decoder: Model,
    /// The letters of each piece, as bytes: one letter may be cut between two pieces.
    pieces: Vec<Vec<u8>>,
    ids: NodeId,
    seen: NodeId,
    go_on: NodeId,
    logits: NodeId,
    /// What the decoder gives to be handed back at its next step: (its name out, its name in, is it the encoder's).
    memory: Vec<(NodeId, NodeId, bool)>,
}

pub struct Heard {
    pub words: String,
    pub pieces: usize,
}

impl Whisper {
    pub fn load(encoder: Vec<u8>, decoder: Vec<u8>, vocab: &[u8]) -> Result<Whisper, Error> {
        let (encoder, decoder) = (Model::load(encoder)?, Model::load(decoder)?);
        let mut memory = Vec::new();
        for &out in decoder.output_ids() {
            let name = decoder.node_info(out).and_then(|info| info.name().map(String::from)).unwrap_or_default();
            if let Some(rest) = name.strip_prefix("present") {
                memory.push((out, decoder.node_id(&format!("past_key_values{rest}"))?, name.contains(".encoder.")));
            }
        }
        Ok(Whisper {
            pieces: pieces(vocab)?,
            ids: decoder.node_id("input_ids")?,
            seen: decoder.node_id("encoder_hidden_states")?,
            go_on: decoder.node_id("use_cache_branch")?,
            logits: decoder.node_id("logits")?,
            memory,
            encoder,
            decoder,
        })
    }

    /// What the encoder sees in up to 30 s of sound (16,000 samples a second).
    pub fn look(&self, samples: &[f32]) -> Result<Tensor<f32>, Error> {
        let picture = NdTensor::from_data([1, mel::ROWS, mel::COLUMNS], mel::picture(samples));
        Ok(self.encoder.run_one(picture.into(), None)?.try_into()?)
    }

    /// The words in what the encoder saw. Always the likeliest piece next, no second guess.
    pub fn words(&self, seen: &Tensor<f32>, language: &str) -> Result<Heard, Error> {
        let (_, language) = LANGUAGES.iter().find(|(name, _)| *name == language).ok_or_else(|| format!("no language {language} here"))?;
        let mut next = vec![START, *language, WRITE_DOWN, NO_TIMES];
        let mut kept: Vec<Value> = self.memory.iter().map(|_| Tensor::<f32>::zeros(&[1, 8, 0, 64]).into()).collect();
        let mut said: Vec<usize> = Vec::new();
        while said.len() < MOST_PIECES {
            let first = said.is_empty();
            let mut inputs: Vec<(NodeId, ValueOrView)> = vec![
                (self.ids, NdTensor::from_data([1, next.len()], next).into()),
                (self.seen, seen.view().into()),
                (self.go_on, NdTensor::from_data([1], vec![i32::from(!first)]).into()),
            ];
            // The encoder's half never changes, so it is only shown; the decoder's own grows, so it is handed over.
            let mut stays = Vec::new();
            for (&(_, name, of_encoder), value) in self.memory.iter().zip(kept.drain(..)) {
                if of_encoder { stays.push((name, value)) } else { inputs.push((name, value.into())) }
            }
            inputs.extend(stays.iter().map(|(name, value)| (*name, value.as_view().into())));
            let wanted: Vec<NodeId> = std::iter::once(self.logits).chain(self.memory.iter().map(|part| part.0)).collect();
            let mut given = self.decoder.run(inputs, &wanted, None)?.into_iter();
            let logits: Tensor<f32> = given.next().ok_or("the decoder gave nothing")?.try_into()?;
            let mut stays = stays.into_iter();
            for (&(_, _, of_encoder), new) in self.memory.iter().zip(given) {
                let old = if of_encoder { stays.next() } else { None };
                kept.push(match old {
                    Some((_, old)) if !first => old,
                    _ => new,
                });
            }
            let piece = likeliest(&logits, first)?;
            if piece == END {
                break;
            }
            said.push(piece);
            next = vec![piece as i32];
        }
        let bytes: Vec<u8> = said.iter().flat_map(|&piece| self.pieces[piece].iter().copied()).collect();
        Ok(Heard { words: String::from_utf8_lossy(&bytes).trim().to_string(), pieces: said.len() })
    }
}

/// The best piece after the last one. Whisper's marks are never words; and nothing begins with a space or the end.
fn likeliest(logits: &Tensor<f32>, first: bool) -> Result<usize, Error> {
    const SPACE: usize = 220;
    let last = logits.size(1) - 1;
    let row = logits.slice((0, last)).to_vec();
    let best = row.iter().enumerate().take(END + 1).filter(|(id, _)| !(first && (*id == SPACE || *id == END)));
    best.max_by(|a, b| a.1.total_cmp(b.1)).map(|(id, _)| id).ok_or_else(|| "the decoder gave no piece".into())
}

/// `vocab.json` turned around: the bytes of each id. The file writes a byte that has no letter of its own as another
/// letter (a space is `Ġ`), in the order the bytes come.
fn pieces(vocab: &[u8]) -> Result<Vec<Vec<u8>>, Error> {
    let own = |byte: u8| matches!(byte, b'!'..=b'~' | 0xA1..=0xAC | 0xAE..=0xFF);
    let mut letters = std::collections::HashMap::new();
    let mut others = 0;
    for byte in 0..=255u8 {
        letters.insert(if own(byte) { byte as char } else { char::from_u32(256 + others).unwrap_or(' ') }, byte);
        others += u32::from(!own(byte));
    }
    let vocab: std::collections::HashMap<String, usize> = serde_json::from_slice(vocab)?;
    let mut pieces = vec![Vec::new(); END + 1];
    for (letter_text, id) in vocab {
        let bytes = letter_text.chars().map(|letter| letters.get(&letter).copied()).collect::<Option<Vec<u8>>>();
        *pieces.get_mut(id).ok_or("the word list is longer than Whisper's")? = bytes.ok_or("the word list has a letter that stands for no byte")?;
    }
    Ok(pieces)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_piece_is_bytes_and_a_letter_may_be_cut_in_two() {
        let pieces = pieces("{\"Ġhola\": 3, \"Ã\": 7, \"±\": 8}".as_bytes()).unwrap();
        assert_eq!(pieces[3], b" hola");
        assert_eq!(String::from_utf8([pieces[7].clone(), pieces[8].clone()].concat()).unwrap(), "ñ");
    }

    #[test]
    fn a_mark_is_never_a_word_and_nothing_begins_with_the_end() {
        let mut row = vec![0.0; 51_865];
        (row[42], row[END], row[50_300]) = (1.0, 2.0, 3.0);
        let logits = Tensor::from_data(&[1, 1, 51_865], row);
        assert_eq!(likeliest(&logits, true).unwrap(), 42);
        assert_eq!(likeliest(&logits, false).unwrap(), END);
    }
}
