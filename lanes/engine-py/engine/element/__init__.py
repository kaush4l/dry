"""element/mod.rs: one section of the prompt. Each element has a title, a hint saying what goes in it,
and writes its own body; the engine writes '# {title}' above the body.

    pub trait Element {
        const TITLE: &'static str;
        const HINT: &'static str;    // the template shows <!-- HINT --> where the body goes
        fn write(&self) -> String;   // the body, without the title
    }
"""

from abc import ABC, abstractmethod
from typing import ClassVar

from pydantic import BaseModel, ConfigDict


class Element(BaseModel, ABC):
    model_config = ConfigDict(arbitrary_types_allowed=True)

    title: ClassVar[str]
    hint: ClassVar[str]

    @abstractmethod
    def write(self) -> str: ...

    def section(self) -> str:
        return f"# {self.title}\n{self.write()}"

    def placeholder(self) -> str:
        return f"# {self.title}\n<!-- {self.hint} -->"
