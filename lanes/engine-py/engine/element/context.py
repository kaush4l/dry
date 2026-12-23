"""element/context.rs: # Context. What the engine is given to know for this request: the time now,
how long this prompt is in the model's tokens, and what each of its artifacts says about itself."""

from datetime import datetime

from engine.element import Element
from engine.tool import Part, artifacts


class Context(Element):
    title = "Context"
    hint = "the time, the prompt's length in tokens, and what each artifact says about itself"
    parts: list[Part] = []
    length: str = "unknown"  # set by the engine once the prompt is counted: '1234 of 1048576 tokens'

    def write(self) -> str:
        lines = [f"Now: {datetime.now().astimezone():%Y-%m-%d %H:%M %Z}", f"Prompt length: {self.length}"]
        for path, found in (pair for p in self.parts for pair in artifacts(p)):
            if found.context:
                lines.append(f"{path}: {found.context()}")
        return "\n".join(lines)
