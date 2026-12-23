//! element/quest.rs: # Quest. The goal of this request: what the person said that started it.

use crate::element::Element;

#[derive(Default)]
pub struct Quest {
    pub text: String,
}

impl Element for Quest {
    fn title(&self) -> &'static str {
        "Quest"
    }
    fn hint(&self) -> &'static str {
        "the goal: what the person said that started this request"
    }
    fn write(&self) -> String {
        self.text.clone()
    }
}
