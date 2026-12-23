"""history/jsonl.rs: {folder}/{engine}.jsonl, made when absent. One message a line, added the moment it comes:

    {"role": "person", "words": "Count down from 17.", "at": "2026-12-19T16:20:05-05:00"}
"""

from pathlib import Path

from pydantic import ValidationError

from engine.error import FileError
from engine.history import MessageStore
from engine.message import Message


class JsonlMessages(MessageStore):
    def __init__(self, folder: Path):
        self.folder = folder

    def path(self, engine: str) -> Path:
        return self.folder / f"{engine}.jsonl"

    def load(self, engine: str) -> list[Message]:
        path = self.path(engine)
        if not path.exists():
            path.parent.mkdir(parents=True, exist_ok=True)
            path.touch()
        messages: list[Message] = []
        for number, line in enumerate(path.read_text().splitlines(), 1):
            if not line.strip():
                continue
            try:
                messages.append(Message.model_validate_json(line))
            except ValidationError as e:
                raise FileError(f"{path.name}:{number}", e.errors()[0]["msg"]) from None
        return messages

    def append(self, engine: str, message: Message) -> None:
        path = self.path(engine)
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("a") as file:
            file.write(message.model_dump_json() + "\n")
