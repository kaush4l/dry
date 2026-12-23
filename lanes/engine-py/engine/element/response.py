"""element/response.rs: # Response Format. The response's keys, written in the engine's format."""

from engine.element import Element
from engine.format import Format
from engine.response import ResponseSpec


class ResponseInstructions(Element):
    title = "Response Format"
    hint = "the response's keys, written in the engine's format"
    spec: ResponseSpec
    format: Format

    def write(self) -> str:
        return self.spec.instructions(self.format)
