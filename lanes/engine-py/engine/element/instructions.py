"""element/instructions.rs: # Instructions. The engine file's text after its metadata."""

from engine.element import Element


class Instructions(Element):
    title = "Instructions"
    hint = "the engine file's instructions"
    text: str

    def write(self) -> str:
        return self.text
