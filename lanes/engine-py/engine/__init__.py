"""lib.rs: the crate `engine`.

Every Python file here is one Rust file, with the same name:
    engine/__init__.py        src/lib.rs
    engine/error.py           src/error.rs
    engine/read/__init__.py   src/read/mod.rs       and so on.
An abstract class is a trait; a pydantic model is a struct; raising an error is returning Err(…).
"""

from engine.error import Error, FileError, ParseError, Stopped
from engine.record import Record
from engine.read import Reader
from engine.read.markdown import MarkdownReader
from engine.read.sqlite import SqliteReader
from engine.format import Format, Values
from engine.format.json import Json
from engine.format.toon import Toon
from engine.response import Answer, ResponseSpec
from engine.message import Message, Role
from engine.history import MessageStore
from engine.history.jsonl import JsonlMessages
from engine.tool import Artifact, Part, Tool, Toolbox, artifact, reply, tool
from engine.inference import Inference
from engine.inference.scripted import Scripted
from engine.inference.local import Local
from engine.react import Engine, EngineSpec, ReactEngine
