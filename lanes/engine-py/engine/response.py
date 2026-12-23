"""response.rs: what an answer must hold, read from responses/{name}.md, and the answer read back.

    pub struct ResponseSpec { pub name: String, pub keys: IndexMap<String, String> }   // key → description
    pub struct Answer { pub values: Values }

In Rust the build also writes one struct per response file, `Standard { think: Vec<String>, act: Vec<String> }`,
so a key's name is checked when compiling. Python reads a key by its name.
"""

import re
from typing import ClassVar

from pydantic import BaseModel, ValidationError, field_validator

from engine.error import ParseError
from engine.format import Format, Values
from engine.record import Record


class ResponseSpec(Record):
    """responses/Standard.md, the whole file being its keys: '- key: description', one a line, in order."""

    folder: ClassVar[str] = "responses"
    body: ClassVar[str | None] = "keys"

    keys: dict[str, str]

    @field_validator("keys", mode="before")
    @classmethod
    def read_keys(cls, text: object) -> object:
        if not isinstance(text, str):
            return text
        keys: dict[str, str] = {}
        for number, line in enumerate(text.splitlines(), 1):
            if not line.strip():
                continue
            found = re.fullmatch(r"- (\w+): (.+)", line.strip())
            if not found:
                raise ValueError(f"line {number}: expected '- key: description', found {line.strip()!r}")
            keys[found[1]] = found[2]
        if not keys:
            raise ValueError("no keys")
        return keys

    def instructions(self, format: Format) -> str:
        return format.instructions(self.keys)

    def parse(self, format: Format, words: str) -> Answer:
        """The answer, or a ParseError and nothing more: asking again is the engine's flow."""
        values = format.parse(list(self.keys), words)
        try:
            return Answer(values=values)
        except ValidationError as e:
            first = e.errors()[0]
            raise ParseError(f"{'.'.join(map(str, first['loc'][1:]))}: {first['msg']}") from None


class Answer(BaseModel):
    values: Values

    def get(self, key: str) -> list[str]:
        return self.values[key]

    def write(self, format: Format) -> str:
        """Back to text in the format, for the history. parse() reads it again."""
        return format.write(self.values)
