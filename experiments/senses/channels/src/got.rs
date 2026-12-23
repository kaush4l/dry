//! got.rs: what one use of a channel gave, with the facts that say whether it is any good.

use base64::Engine;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Fact {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Got {
    /// Words, when that is what came or what is worth saying.
    pub words: String,
    /// `image/png`, `audio/wav`…; empty when there are no bytes.
    pub mime: String,
    pub bytes: Vec<u8>,
    pub facts: Vec<Fact>,
}

impl Got {
    pub fn words(words: impl Into<String>) -> Self {
        Got { words: words.into(), ..Got::default() }
    }

    pub fn of(mime: &str, bytes: Vec<u8>) -> Self {
        let size = in_kilobytes(bytes.len());
        Got { mime: mime.into(), bytes, ..Got::default() }.with("size", size)
    }

    pub fn with(mut self, name: &str, value: impl ToString) -> Self {
        self.facts.push(Fact { name: name.into(), value: value.to_string() });
        self
    }

    pub fn fact(&self, name: &str) -> Option<&str> {
        self.facts.iter().find(|fact| fact.name == name).map(|fact| fact.value.as_str())
    }

    /// The bytes as one address: what the engine's `Picture` holds, and what a page can show.
    pub fn address(&self) -> String {
        format!("data:{};base64,{}", self.mime, base64::engine::general_purpose::STANDARD.encode(&self.bytes))
    }
}

pub fn in_kilobytes(bytes: usize) -> String {
    format!("{:.1} KB", bytes as f64 / 1024.0)
}

/// The bytes inside a `data:…;base64,…` address.
pub fn from_address(address: &str) -> Result<Vec<u8>, String> {
    let (_, text) = address.split_once(";base64,").ok_or("not a base64 data address")?;
    base64::engine::general_purpose::STANDARD.decode(text).map_err(|problem| format!("the address is broken: {problem}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_gives_back_the_bytes_it_was_made_of() {
        let got = Got::of("image/png", vec![1, 2, 3]);
        assert_eq!(got.address(), "data:image/png;base64,AQID");
        assert_eq!(from_address(&got.address()), Ok(vec![1, 2, 3]));
        assert_eq!(got.fact("size"), Some("0.0 KB"));
        assert!(from_address("hello").is_err());
    }
}
