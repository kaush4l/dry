"""element/quest.rs: # Quest. The goal of this request: what the person said that started it."""

from engine.element import Element


class Quest(Element):
    title = "Quest"
    hint = "the goal: what the person said that started this request"
    text: str = ""

    def write(self) -> str:
        return self.text
