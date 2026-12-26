//! element/instructions.rs: # You. The engine file's text after its metadata, without the example of an
//! answer, which stands where the model is told how to answer (`element/response.rs`); for a model that
//! can read little the first sentence of each of its lines, or what the file says it is (`Tells`).

use crate::cycle::{Tells, first_sentence};
use crate::element::Element;
use crate::skill::without_example;

pub struct Instructions {
    pub text: String,
    pub description: String,
    pub tells: Tells,
}

impl Element for Instructions {
    fn title(&self) -> &'static str {
        "You"
    }
    fn hint(&self) -> &'static str {
        "the engine file's instructions"
    }
    fn write(&self) -> String {
        let (text, _) = without_example(&self.text);
        match self.tells {
            Tells::Bare if !self.description.is_empty() => self.description.clone(),
            Tells::Short => text.lines().map(first_sentence).collect::<Vec<_>>().join("\n"),
            _ => text.to_string(),
        }
    }
}
