//! element/response.rs: # Response Format. The response's keys, written in the engine's format.

use crate::element::Element;
use crate::format::Format;
use crate::response::ResponseSpec;

pub struct ResponseInstructions {
    pub spec: ResponseSpec,
    pub format: Box<dyn Format>,
}

impl Element for ResponseInstructions {
    fn title(&self) -> &'static str {
        "Response Format"
    }
    fn hint(&self) -> &'static str {
        "the response's keys, written in the engine's format"
    }
    fn write(&self) -> String {
        self.spec.instructions(self.format.as_ref())
    }
}
