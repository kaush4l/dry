"""message.rs: one message of an engine's history, kept as one line.

    pub enum Role { Person, Model, Tool, Engine }
    pub struct Message { pub role: Role, pub words: String, pub at: String }   // at: when, ISO 8601
"""

from datetime import datetime
from typing import Literal

from pydantic import BaseModel, ConfigDict, Field

type Role = Literal["person", "model", "tool", "engine"]


def now() -> str:
    return datetime.now().astimezone().isoformat(timespec="seconds")


class Message(BaseModel):
    model_config = ConfigDict(extra="forbid")

    role: Role
    words: str
    at: str = Field(default_factory=now)
