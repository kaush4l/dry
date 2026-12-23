"""The domain of CONTRACT.md section 2: data only, no behaviour.

Every model is frozen: a Run is never changed, `hear` makes a new one.
Unions carry `kind`. Output models have no defaults, so every field is
always written (nulls included).
"""

import json
from typing import Annotated, Any, Literal

from pydantic import AliasChoices, BaseModel, ConfigDict, Field
from pydantic_core import to_jsonable_python


def to_json(data: Any) -> str:
    """The one JSON writer: models by their JSON names (`with`), text as it is."""
    return json.dumps(to_jsonable_python(data, by_alias=True), ensure_ascii=False)


Mode = Literal["native", "embedded"]
Pacing = Literal["run", "step"]
Kind = Literal["model", "person", "tool", "nothing"]  # what a run waits for


class Frozen(BaseModel):
    model_config = ConfigDict(frozen=True)


class Input(BaseModel):
    """A request body: strict (a number is not text), unknown fields ignored."""

    model_config = ConfigDict(frozen=True, strict=True)


# ---------------------------------------------------------------- the run


class Used(Frozen):
    read: int
    wrote: int


class Call(Frozen):
    id: str
    name: str
    # `with` is a Python keyword. Any JSON: an object when the model behaved.
    with_: Any = Field(validation_alias=AliasChoices("with", "with_"), serialization_alias="with")


class PersonTurn(Frozen):
    kind: Literal["person"]
    words: str


class ModelTurn(Frozen):
    kind: Literal["model"]
    words: str
    thought: str
    calls: list[Call]
    used: Used | None


class ToolTurn(Frozen):
    kind: Literal["tool"]
    call: Call
    allowed: bool | None
    came_back: str | None
    failed: bool


class NotesTurn(Frozen):
    kind: Literal["notes"]
    words: str
    asked: str
    used: Used | None


type Turn = Annotated[PersonTurn | ModelTurn | ToolTurn | NotesTurn, Field(discriminator="kind")]


class Run(Frozen):
    engine: str
    turns: list[Turn]
    stopped: bool
    shorten: bool
    servers: dict[str, bool]  # a server's name -> what the person answered about starting it (section 17.3)


# ---------------------------------------------------------------- what is heard


class Said(Frozen):
    kind: Literal["said"]
    words: str


class Replied(Frozen):
    kind: Literal["replied"]
    words: str
    thought: str
    calls: list[Call]
    used: Used | None


class Allowed(Frozen):
    kind: Literal["allowed"]
    yes: bool


class CameBackHeard(Frozen):
    kind: Literal["came_back"]
    words: str
    failed: bool


class ShortenHeard(Frozen):
    kind: Literal["shorten"]


class StoppedHeard(Frozen):
    kind: Literal["stopped"]


type Heard = Annotated[
    Said | Replied | Allowed | CameBackHeard | ShortenHeard | StoppedHeard, Field(discriminator="kind")
]


# ---------------------------------------------------------------- the prompt and what is wanted


class Card(Frozen):
    name: str
    about: str
    takes: dict[str, Any]  # a JSON Schema object
    asks: bool


class Message(Frozen):
    role: Literal["user", "assistant", "tool"]
    content: str
    calls: list[Call]  # assistant only; else []
    call_id: str | None  # tool only


class Prompt(Frozen):
    system: str
    messages: list[Message]
    tools: list[Card]
    must_call: bool


class WantModel(Frozen):
    kind: Literal["model"]
    prompt: Prompt


class WantPerson(Frozen):
    kind: Literal["person"]
    call: Call


class WantTool(Frozen):
    kind: Literal["tool"]
    call: Call


class WantNothing(Frozen):
    kind: Literal["nothing"]


type Want = Annotated[WantModel | WantPerson | WantTool | WantNothing, Field(discriminator="kind")]


# ---------------------------------------------------------------- engines


class Phase(Frozen):
    name: str
    tools: list[str] | None
    response: Literal["reply", "call"]
    goal: str

    def has(self, tool: str) -> bool:
        """Whether the model is offered `tool` here (goto-phase always is; `calc.*` stands for all of a server's)."""
        if tool == "goto-phase" or self.tools is None or tool in self.tools:
            return True
        server, dot, _ = tool.partition(".")
        return bool(dot) and f"{server}.*" in self.tools


class Server(Frozen):
    """One MCP server an engine's file names (section 17.1)."""

    name: str
    command: str  # one shell command, as the file has it
    passes: list[str]  # names of the environment variables it is given
    tools: list[str]  # which of its tools the model is offered where no phase says otherwise; `*` is all


class Engine(Frozen):
    name: str
    about: str
    model: str | None
    tools: list[str]
    mcp: list[Server]
    instructions: str
    phases: list[Phase]


# ---------------------------------------------------------------- what the host shows


class Doing(Frozen):
    state: Literal["waiting", "thinking", "working", "asking", "stopped", "failed", "paused"]
    tool: str | None  # working
    why: str | None  # failed
    next: Literal["model", "tool"] | None  # paused


class Summary(Frozen):
    id: str
    name: str
    engine: str
    mode: Mode
    pace: Pacing
    doing: Doing
    last: str
    asks: Call | None
    turns: int
    lacks: list[str]
    used: Used
    full: int | None
    phase: str | None
    held: int
    version: int


class Growing(Frozen):
    words: str
    thought: str
    calls: list[str]  # names


class Shown(Frozen):
    instance: Summary
    run: Run
    growing: Growing | None


class Moment(Frozen):
    seq: int
    at: str
    heard: Heard
    before: Kind
    after: Kind
    turns_before: int
    turns_after: int
    phase: str | None
    ms: int
    trace_id: str
    span_id: str


class MomentShown(Frozen):
    moment: Moment
    run_before: Run
    run_after: Run
    asked: Prompt | None


class Trace(Frozen):
    trace_id: str
    name: str
    start: str
    ms: float
    spans: int
    failed: bool


class Span(Frozen):
    trace_id: str
    span_id: str
    parent_id: str | None
    name: str
    kind: Literal["server", "client", "internal"]
    start: str
    ms: float
    failed: bool
    attributes: dict[str, Any]


class Problem(Frozen):
    error: str
    code: str


# ---------------------------------------------------------------- request and small answer bodies


class Hello(Frozen):
    lane: str
    language: str
    framework: str
    protocol: int
    model: str
    address: str


class Done(Frozen):
    done: str


class Start(Input):
    engine: str
    name: str | None = None
    words: str | None = None
    mode: Mode | None = None
    pace: Pacing | None = None


class Words(Input):
    words: str


class Answer(Input):
    call: str
    yes: bool


class Pace(Input):
    pace: Pacing


class CameBack(Input):
    call: str
    words: str
    failed: bool
    files: dict[str, str] | None = None


class Files(Frozen):
    files: dict[str, str]
