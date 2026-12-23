//! Bytes inside JSON: what a terminal's program wrote, and what was typed
//! into it, written as base64 text.
//!
//! ```text
//!   [0x1b, 0x5b, 0x48, 0xff]  ──►  "G1tI/w=="  ──►  [0x1b, 0x5b, 0x48, 0xff]
//!        in an Ask or Answer         in its JSON        read back, the same
//! ```
//!
//! Why not text: a terminal's bytes are not always text. A program may
//! write any byte, and one take may end in the middle of a letter that is
//! several bytes long. Text would have to change such bytes; base64 gives
//! every byte back exactly.
//!
//! Why not a JSON list of numbers (`[27,91,72,255]`): it takes three to
//! four characters a byte. Base64 takes four characters for every three
//! bytes, and a take can be a megabyte.
//!
//! The alphabet is the standard one (`+/`), padded with `=`: what every
//! other program's base64 reads. A field asks for this with
//! `#[serde(with = "bytes")]`; serde then calls the two functions below.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serializer};

/// Write the bytes as base64 text.
pub fn serialize<S: Serializer>(bytes: &[u8], to: S) -> Result<S::Ok, S::Error> {
    to.serialize_str(&STANDARD.encode(bytes))
}

/// Read base64 text back into bytes. Text that is not base64 is refused
/// with a sentence, so a wrong field is never read as empty.
pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<u8>, D::Error> {
    let text = String::deserialize(from)?;
    STANDARD.decode(&text).map_err(|problem| D::Error::custom(format!("bytes are written as base64: {problem}")))
}

#[cfg(test)]
mod tests {
    use serde::{Deserialize, Serialize};
    use serde_json::json;

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Holding {
        #[serde(with = "super")]
        bytes: Vec<u8>,
    }

    #[test]
    fn bytes_that_are_not_text_read_back_exactly() {
        // Every byte there is, so the ones no text holds (0xff, a lone 0x80) too.
        let all: Vec<u8> = (0..=255).collect();
        for bytes in [vec![], vec![0xff], vec![0x1b, b'[', b'H', 0xff], b"it-is-42\r\n".to_vec(), all] {
            let sent = serde_json::to_string(&Holding { bytes: bytes.clone() }).unwrap();
            assert_eq!(serde_json::from_str::<Holding>(&sent).unwrap().bytes, bytes, "{sent}");
        }
    }

    #[test]
    fn bytes_are_standard_base64_with_padding() {
        let sent = serde_json::to_value(Holding { bytes: vec![0x1b, b'[', b'H', 0xff] }).unwrap();
        assert_eq!(sent, json!({ "bytes": "G1tI/w==" }));
        assert_eq!(serde_json::to_value(Holding { bytes: vec![] }).unwrap(), json!({ "bytes": "" }));
    }

    #[test]
    fn text_that_is_not_base64_is_refused_with_a_sentence() {
        for wrong in [json!({ "bytes": "not base64!" }), json!({ "bytes": "G1tI/w" }), json!({ "bytes": [27, 91] })] {
            let problem = serde_json::from_value::<Holding>(wrong.clone()).unwrap_err().to_string();
            assert!(!problem.is_empty(), "{wrong}");
        }
        let problem = serde_json::from_value::<Holding>(json!({ "bytes": "not base64!" })).unwrap_err().to_string();
        assert!(problem.starts_with("bytes are written as base64"), "{problem}");
    }
}
