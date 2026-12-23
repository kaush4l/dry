//! element/instructions.rs: # Instructions. The engine file's text after its metadata.

use crate::element::Element;

pub struct Instructions {
    pub text: String,
}

impl Element for Instructions {
    fn title(&self) -> &'static str {
        "Instructions"
    }
    fn hint(&self) -> &'static str {
        "the engine file's instructions"
    }
    fn write(&self) -> String {
        self.text.clone()
    }
}
