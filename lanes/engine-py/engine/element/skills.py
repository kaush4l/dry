"""element/skills.rs: # Skills. Every skill's name and description, then the content of the open ones.
It is also an artifact: the model opens a skill when it needs it and closes it to save room.

    ## Available skills
    [
    	brief: Answers in as few words as will do.
    ]
    ## Open skills
    ### brief
    {the skill's content}

Which skills are open is not kept anywhere: it is read back from the history's skills.open and
skills.close calls, so a new engine for the next request opens the same ones.
"""

import re

from engine.element import Element
from engine.message import Message
from engine.skill import Skill
from engine.tool import artifact, tool

CALL = re.compile(r"skills\.(open|close)\((.*)\) → (?:opened|closed) .*")


@artifact
class Skills(Element):
    """Opens a skill's content into the prompt, or closes it."""

    title = "Skills"
    hint = "every skill with its description; then the content of the open ones"
    skills: list[Skill] = []
    opened: list[str] = []

    @tool
    def open(self, name: str) -> str:
        """Opens a skill: its content is in the prompt from the next step."""
        if not self.find(name):
            return f"error: no skill named {name}"
        if name not in self.opened:
            self.opened.append(name)
        return f"opened {name}"

    @tool
    def close(self, name: str) -> str:
        """Closes a skill: its content leaves the prompt; its description stays."""
        if name in self.opened:
            self.opened.remove(name)
        return f"closed {name}"

    def find(self, name: str) -> Skill | None:
        return next((s for s in self.skills if s.name == name), None)

    def replay(self, messages: list[Message]) -> None:
        """Opens again what the history opened and did not close."""
        for m in messages:
            found = CALL.fullmatch(m.words) if m.role == "tool" else None
            if found:
                (self.open if found[1] == "open" else self.close)(found[2])

    def write(self) -> str:
        if not self.skills:
            return "(none)"
        listed = [f"\t{s.name}: {s.description}" for s in self.skills]
        lines = ["## Available skills", "[", *listed, "]", "## Open skills"]
        open_ones = [s for s in self.skills if s.name in self.opened]
        lines += [f"### {s.name}\n{s.content}" for s in open_ones] or ["(none open)"]
        return "\n".join(lines)
