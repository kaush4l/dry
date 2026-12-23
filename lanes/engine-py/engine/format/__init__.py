"""format/mod.rs: how a response's keys are written as instructions, and how an answer is read back.

    pub type Values = IndexMap<String, Vec<String>>;   // each key, in order, and its values

    pub trait Format {
        fn instructions(&self, keys: &IndexMap<String, String>) -> String;   // key → description
        fn parse(&self, keys: &[String], words: &str) -> Result<Values, Error>;
        fn write(&self, values: &Values) -> String;                         // back to text, for the history
    }
"""

from abc import ABC, abstractmethod

type Values = dict[str, list[str]]


class Format(ABC):
    @abstractmethod
    def instructions(self, keys: dict[str, str]) -> str: ...

    @abstractmethod
    def parse(self, keys: list[str], words: str) -> Values: ...

    @abstractmethod
    def write(self, values: Values) -> str: ...


def key_lines(keys: dict[str, str]) -> str:
    """'- think: one short sentence …', one line a key. Both formats list the keys this way."""
    return "\n".join(f"- {key}: {about}" for key, about in keys.items())
