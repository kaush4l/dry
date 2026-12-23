"""record.rs: a domain object read from somewhere, not written in code.

    pub trait Record: Sized {
        const FOLDER: &'static str;         // Markdown: {root}/{FOLDER}/{name}.md
        const BODY: Option<&'static str>;   // the field that takes a file's text after its metadata
        const DEFAULTS: &'static [(&'static str, &'static str)];   // a key left out, as if written so
        fn table() -> &'static str;         // SQLite: the struct's own name
    }

A field is plain data (String, i64, Vec<String>) or another Record named by its name: a pointer,
or a list of them (skills: a, b).
A key that is not a field is an error.
"""

from typing import ClassVar

from pydantic import BaseModel, ConfigDict


class Record(BaseModel):
    model_config = ConfigDict(extra="forbid", frozen=True)

    folder: ClassVar[str] = ""
    body: ClassVar[str | None] = None
    defaults: ClassVar[dict[str, str]] = {}

    name: str  # the file's name, or the row's name column

    @classmethod
    def table(cls) -> str:
        return cls.__name__
