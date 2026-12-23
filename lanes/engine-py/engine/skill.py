"""skill.rs: skills/{name}.md. What the engine can learn to do: a description, always shown,
and the content, shown only while the skill is open.

    pub struct Skill { pub name: String, pub description: String, pub content: String }
"""

from typing import ClassVar

from engine.record import Record


class Skill(Record):
    folder: ClassVar[str] = "skills"
    body: ClassVar[str | None] = "content"

    description: str
    content: str
