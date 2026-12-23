"""element/tools.rs: # Tools. One tool a line, name(args): description. An artifact's tools are grouped
under its name, each starting with a dot; the model calls one by its path, notes.tags.add(home).

    The following are the list of tools
    [
    	count_down(number): Gives back the number one below the given number.
    	notes: Keeps short notes for the person.
    		.add(note): Adds a note.
    		tags: The tags on the notes.
    			.add(tag): Adds a tag.
    ]
"""

from engine.element import Element
from engine.tool import Artifact, Part, Tool, flatten


class Tools(Element):
    title = "Tools"
    hint = "one tool a line, name(args): description; an artifact's tools grouped under it"
    parts: list[Part]

    def find(self, path: str) -> Tool | None:
        return next((t for p in self.parts for t in flatten(p) if t.name == path), None)

    def write(self) -> str:
        lines = [line for p in self.parts for line in listed(p, 1, top=True)]
        return "\n".join(["The following are the list of tools", "[", *lines, "]"])


def listed(part: Part, depth: int, top: bool) -> list[str]:
    tabs = "\t" * depth
    if isinstance(part, Tool):
        return [f"{tabs}{'' if top else '.'}{part.name}({', '.join(part.args)}): {part.description}"]
    assert isinstance(part, Artifact)
    inner = [line for p in part.parts for line in listed(p, depth + 1, top=False)]
    return [f"{tabs}{part.name}: {part.description}", *inner]
