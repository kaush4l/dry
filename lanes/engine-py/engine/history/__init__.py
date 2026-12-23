"""history/mod.rs: where an engine's run-time messages are kept, apart from its instructions.

    pub trait MessageStore {
        fn load(&self, engine: &str) -> Result<Vec<Message>, Error>;
        fn append(&self, engine: &str, message: &Message) -> Result<(), Error>;
    }

The place is inferred from the engine's name.
"""

from abc import ABC, abstractmethod

from engine.message import Message


class MessageStore(ABC):
    @abstractmethod
    def load(self, engine: str) -> list[Message]: ...

    @abstractmethod
    def append(self, engine: str, message: Message) -> None: ...
