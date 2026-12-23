"""inference/mod.rs: how the model is asked, and how its tokenizer counts.

    pub trait Inference {
        fn ask(&mut self, prompt: &str) -> Result<String, Error>;
        fn count(&self, text: &str) -> Option<usize> { None }    // tokens, by the model's own tokenizer
        fn window(&self) -> Option<usize> { None }               // the most tokens the model takes
        fn about(&self) -> String;                               // what it is, for a person to read
    }
"""

from abc import ABC, abstractmethod

from pydantic import BaseModel


class Inference(BaseModel, ABC):
    @abstractmethod
    def ask(self, prompt: str) -> str: ...

    def count(self, text: str) -> int | None:
        return None

    def window(self) -> int | None:
        return None

    @abstractmethod
    def about(self) -> dict[str, object]: ...
