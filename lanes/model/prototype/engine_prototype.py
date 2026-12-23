# /// script
# requires-python = ">=3.14"
# dependencies = ["pydantic>=2.10"]
# ///
"""PROTOTYPE, throwaway. Answers one question: does the engine on the model page hold up as plain code?

Shaped like LocalAgents (Python 3.14, pydantic): an abstract Engine and ReactEngine that extends it,
a response read from an .md file, and an inference object. Only pydantic; the rest is the standard library.

What it shows, each decided on the model page:
  - every engine is a domain object, EngineSpec: its fields are the metadata keys. Reading is abstract:
    MarkdownReader reads engines/{name}.md (metadata between --- lines, then the instructions);
    SqliteReader reads the row of that name from the table named after the class, EngineSpec.
    Either way the same EngineSpec comes back, and makes a new ReactEngine; no class per engine.
  - an engine's run-time messages are kept apart from its instructions: engines/ holds the skeleton,
    history/{engine}/{thread}.md the messages. Each request makes a new ReactEngine, which reads them back.
  - responses/Standard.md becomes the class Standard: the file name is the object's name, each line a key.
  - every key holds a list; TOON writes  key [a, "b, c"]  (no colon, quotes around a value with a comma).
  - the same Standard is asked for and read back in JSON or TOON.
  - the engine holds its elements: system instructions, tools, context, history, response instructions.
  - failure is the engine's flow: a failed parse is sent back once, a second failure stops.
  - reply is a tool; when the engine sees it, the loop stops.

Run:
  uv run engine_prototype.py           engines/counter.md, a model stood in by fixed answers
  uv run engine_prototype.py --json    the same, the file's format: toon overridden with JSON
  uv run engine_prototype.py --live    ask a local model (LM Studio at 127.0.0.1:1234) one question
"""

from __future__ import annotations

import json
import re
import shutil
import sqlite3
import sys
import urllib.request
from abc import ABC, abstractmethod
from datetime import datetime
from pathlib import Path
from typing import Callable, ClassVar, Literal, get_origin

from pydantic import BaseModel, ConfigDict, Field, PrivateAttr, ValidationError, create_model

HERE = Path(__file__).parent


def show(title: str, body: str) -> None:
    """Prints one labelled block, so every change of state can be seen."""
    print(f"\n── {title} " + "─" * max(0, 70 - len(title)))
    print("\n".join("   " + line for line in body.splitlines()))


# ═══ Response: the data comes from an .md file, the behaviour is written here once ═══


class ParseError(Exception):
    """The model's words could not be read back into the response."""


class FileError(Exception):
    """An .md file the app is made from could not be read. Says the file and the line."""


def split_list(text: str, at: int) -> list[str]:
    """Reads the values from just after a '[' to its ']'. A comma inside quotes does not split."""
    items, item, quoted = [], "", False
    for ch in text[at:]:
        if ch == '"':
            quoted = not quoted
        elif ch == "," and not quoted:
            items.append(item)
            item = ""
            continue
        elif ch == "]" and not quoted:
            items.append(item)
            return [unquote(x) for x in items if x.strip()]
        item += ch
    raise ParseError("a [ is never closed with ]")


def unquote(value: str) -> str:
    """ "17, then 16" → 17, then 16. A value with quotes only inside it is kept as it is."""
    value = value.strip()
    if len(value) >= 2 and value[0] == value[-1] == '"' and '"' not in value[1:-1]:
        return value[1:-1]
    return value


def quote(value: str) -> str:
    """Puts quotes around a value only if it would not read back as one value without them."""
    return value if split_list(value + "]", 0) == [value] else f'"{value}"'


class Format(ABC):
    """How the fields are written as instructions, and how an answer is read back. An interface."""

    @abstractmethod
    def instructions(self, fields: dict[str, str]) -> str: ...

    @abstractmethod
    def parse(self, keys: list[str], words: str) -> dict[str, list[str]]: ...

    @abstractmethod
    def write(self, values: dict[str, list[str]]) -> str: ...


class Json(Format):
    def instructions(self, fields):
        keys = "\n".join(f"- {k}: {d}" for k, d in fields.items())
        like = ", ".join(f'"{k}": ["..."]' for k in fields)
        return (
            "## Response format\nAnswer with one JSON object and nothing else. "
            "Every key holds a list of values, also when there is one. Its keys, in this order:\n"
            f"{keys}\nLike this:\n{{{like}}}"
        )

    def parse(self, keys, words):
        start = words.find("{")
        if start < 0:
            raise ParseError("no JSON object found")
        try:
            data, _ = json.JSONDecoder().raw_decode(words[start:])  # the first object; words after it are left
        except json.JSONDecodeError as e:
            raise ParseError(f"not valid JSON: {e.msg}") from None
        missing = [k for k in keys if k not in data]
        if missing:
            raise ParseError(f"missing keys: {', '.join(missing)}")
        return {k: data[k] for k in keys}

    def write(self, values):
        return json.dumps(values, ensure_ascii=False)


class Toon(Format):
    """Each key on a line of its own, no colon, its values in brackets:  key [a, "b, c"]"""

    def instructions(self, fields):
        keys = "\n".join(f"- {k}: {d}" for k, d in fields.items())
        like = "\n".join(f"{k} []" for k in fields)
        return (
            "## Response format\nAnswer with every key, in this order, each on a line of its own, "
            "written key [] with its values inside the brackets, separated by commas. "
            "A value that holds a comma goes in quotes. One value or many. Nothing else. The keys:\n"
            f"{keys}\nLike this:\n{like}"
        )

    def parse(self, keys, words):
        values = {}
        for key in keys:
            found = re.search(rf"^[ \t]*{re.escape(key)}[ \t]*\[", words, re.MULTILINE)
            if not found:
                raise ParseError(f"missing key: {key} []")
            values[key] = split_list(words, found.end())
        return values

    def write(self, values):
        return "\n".join(f"{k} [{', '.join(quote(v) for v in vs)}]" for k, vs in values.items())


class Response(BaseModel):
    """What every response does, in any format. Its fields are not written here: they come from an .md file."""

    @classmethod
    def fields(cls) -> dict[str, str]:
        return {name: field.description or "" for name, field in cls.model_fields.items()}

    @classmethod
    def instructions(cls, format: Format) -> str:
        return format.instructions(cls.fields())

    @classmethod
    def parse(cls, format: Format, words: str) -> Response:
        """Gives back the object, or raises the error and nothing more: asking again is the engine's flow."""
        values = format.parse(list(cls.model_fields), words)
        try:
            return cls.model_validate(values)
        except ValidationError as e:
            first = e.errors()[0]
            raise ParseError(f"{'.'.join(map(str, first['loc']))}: {first['msg']}") from None

    def write(self, format: Format) -> str:
        """Back to text in the format, for the history. parse() reads it again."""
        return format.write(self.model_dump())


def read_response(path: Path) -> type[Response]:
    """responses/Standard.md becomes the class Standard: one list[str] field per '- key: description' line.
    (In Rust the build would write this class; here it is made when the script starts.)"""
    fields = {}
    for number, line in enumerate(path.read_text().splitlines(), 1):
        if not line.strip():
            continue
        found = re.fullmatch(r"- (\w+): (.+)", line.strip())
        if not found:
            raise FileError(f"{path.name}:{number}: expected '- key: description', found {line!r}")
        fields[found[1]] = (list[str], Field(description=found[2]))
    return create_model(path.stem, __base__=Response, **fields)


# ═══ Elements: what goes into the prompt. Each writes its own part ═══


class Message(BaseModel):
    role: Literal["person", "model", "tool", "engine"]
    words: str


class Element(BaseModel, ABC):
    model_config = ConfigDict(arbitrary_types_allowed=True)

    @abstractmethod
    def write(self) -> str: ...


class SystemInstructions(Element):
    text: str  # the engine file's text after its metadata

    def write(self):
        return self.text


class Tools(Element):
    tools: list[Callable[[str], str]]

    def find(self, name: str) -> Callable[[str], str] | None:
        return next((t for t in self.tools if t.__name__ == name), None)

    def write(self):
        lines = [f'- {t.__name__} "input": {(t.__doc__ or "").strip()}' for t in self.tools]
        return "## Tools\nCall a tool in act: its name, then its input in quotes.\n" + "\n".join(lines)


class Context(Element):
    def write(self):
        return f"## Context\nNow: {datetime.now().astimezone():%Y-%m-%d %H:%M %Z}"


class MessageStore(ABC):
    """Where an engine's run-time messages are kept, apart from its instructions. Abstract, like Reader."""

    @abstractmethod
    def load(self, engine: str, thread: str) -> list[Message]: ...

    @abstractmethod
    def append(self, engine: str, thread: str, message: Message) -> None: ...


class MarkdownMessages(MessageStore):
    """history/{engine}/{thread}.md: one '## role' heading per message, its words under it.
    A folder per engine, a file per thread; added to the moment a message comes."""

    def __init__(self, folder: Path):
        self.folder = folder

    def path(self, engine: str, thread: str) -> Path:
        return self.folder / engine / f"{thread}.md"

    def load(self, engine, thread):
        path = self.path(engine, thread)
        if not path.exists():
            return []
        messages: list[Message] = []
        for number, line in enumerate(path.read_text().splitlines(), 1):
            heading = re.fullmatch(r"## (person|model|tool|engine)", line.strip())
            if heading:
                messages.append(Message(role=heading[1], words=""))
            elif messages:
                messages[-1].words += line + "\n"
            elif line.strip():
                raise FileError(f"{path.name}:{number}: expected '## role' before any words")
        for message in messages:
            message.words = message.words.strip()
        return messages

    def append(self, engine, thread, message):
        path = self.path(engine, thread)
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("a") as file:
            file.write(f"## {message.role}\n{message.words}\n\n")


class History(Element):
    """This thread's messages: read from the store when the engine is made, written to it as they come."""

    store: MessageStore
    engine: str
    thread: str
    messages: list[Message] = []

    def model_post_init(self, _context) -> None:
        self.messages = self.store.load(self.engine, self.thread)

    def add(self, role: str, words: str) -> None:
        message = Message(role=role, words=words)
        self.messages.append(message)
        self.store.append(self.engine, self.thread, message)

    def write(self):
        lines = [f"[{m.role}] {m.words}" for m in self.messages] or ["(nothing yet)"]
        return "## History\n" + "\n".join(lines)


class ResponseInstructions(Element):
    answer: type[Response]  # Standard, read from responses/Standard.md
    format: Format  # Json() or Toon(): chosen by whoever makes the engine

    def write(self):
        return self.answer.instructions(self.format)


# ═══ Tools. reply is one of them ═══


def count_down(number: str) -> str:
    """Gives back the number one below the given number."""
    return str(int(number) - 1)


def reply(words: str) -> str:
    """Answers the person with these words. Ends the task."""
    return words


def split_call(call: str) -> tuple[str, str]:
    """'count_down "17"' → ('count_down', '17')"""
    found = re.fullmatch(r"(\w+)\s*(.*)", call.strip(), re.DOTALL)
    if not found:
        return call.strip(), ""
    return found[1], unquote(found[2])


# ═══ Inference: how the model is asked ═══


class Inference(BaseModel, ABC):
    @abstractmethod
    def ask(self, prompt: str) -> str: ...


class Scripted(Inference):
    """Stands in for a model: gives back the answers it was given, in order."""

    answers: list[str]

    def ask(self, prompt):
        return self.answers.pop(0)


class LocalModel(Inference):
    """Any OpenAI-compatible server; LM Studio by default (LocalAgents' default too). Standard library only."""

    url: str = "http://127.0.0.1:1234/v1/chat/completions"
    model: str = "qwen/qwen3-vl-30b"

    def ask(self, prompt):
        body = {"model": self.model, "messages": [{"role": "user", "content": prompt}], "temperature": 0.2}
        request = urllib.request.Request(self.url, json.dumps(body).encode(), {"Content-Type": "application/json"})
        with urllib.request.urlopen(request, timeout=300) as answer:
            return json.load(answer)["choices"][0]["message"]["content"]


# ═══ Engine: abstract, and one engine that extends it ═══


class Stopped(Exception):
    """The engine's flow ended without a reply."""


class Engine(BaseModel, ABC):
    """Abstract. Made with new: everything it needs goes in the brackets, and is checked there."""

    model_config = ConfigDict(arbitrary_types_allowed=True)

    @abstractmethod
    def loop(self, said: str) -> str: ...

    def exit(self) -> None:
        """The exit hook. Nothing to do in this prototype."""


class ReactEngine(Engine):
    """The one engine. Each engine file is a new ReactEngine, made by a reader, not a class of its own."""

    name: str  # the engine file's name
    instructions: SystemInstructions
    tools: Tools
    context: Context
    history: History
    response: ResponseInstructions
    inference: Inference
    retries: int = 1  # how many failed parses are sent back before the engine stops
    max_steps: int = 8

    _prompt_shown: bool = PrivateAttr(default=False)

    @property
    def elements(self) -> list[Element]:
        """The prompt's elements, in the order you listed them. Their order is not decided yet."""
        return [self.instructions, self.tools, self.context, self.history, self.response]

    def prompt(self) -> str:
        return "\n\n".join(element.write() for element in self.elements)

    def ask(self, step: int) -> Response:
        """One model call, parsed. A failed parse goes back to the model up to `retries` times; then stop."""
        failures = 0
        while True:
            if self._prompt_shown:
                show(f"step {step} · prompt: the same elements, the history now", self.history.write())
            else:
                show(f"step {step} · prompt", self.prompt())
                self._prompt_shown = True
            words = self.inference.ask(self.prompt())
            show("the model's words", words)
            try:
                answer = self.response.answer.parse(self.response.format, words)
            except ParseError as error:
                failures += 1
                if failures > self.retries:
                    raise Stopped(f"parse failed {failures} times; last: {error}") from None
                show("flow", f"parse failed: {error}\n→ send it back, retry {failures} of {self.retries}")
                self.history.add("model", words)
                self.history.add("engine", f"Your answer could not be read: {error}. Answer again in the response format.")
                continue
            show("parsed", repr(answer))
            return answer

    def loop(self, said: str) -> str:
        self.history.add("person", said)
        for step in range(1, self.max_steps + 1):
            answer = self.ask(step)
            self.history.add("model", answer.write(self.response.format))
            for call in answer.act:
                name, given = split_call(call)
                if name == "reply":
                    show("flow", "reply → give its words to the person, stop the loop")
                    return given
                tool = self.tools.find(name)
                try:
                    result = tool(given) if tool else f"error: no tool named {name}"
                except Exception as e:  # a tool error goes into the history, for the model to see
                    result = f"error: {e}"
                self.history.add("tool", f"{name} {quote(given)} → {result}")
                show("tool", f"{name}({given!r}) → {result}")
        raise Stopped(f"no reply after {self.max_steps} steps")


# ═══ Reading domain objects. What is read is the object's class; where from is the reader's ═══


class Record(BaseModel):
    """A domain object that is read, not written in code. Its fields are the metadata keys of an .md file,
    or the columns of a table. A key that is not a field is an error. `name` is the file's name or the row's."""

    model_config = ConfigDict(extra="forbid")
    body: ClassVar[str | None] = None  # which field gets an .md file's text after its metadata

    name: str


def from_text(kind: type[Record], raw: dict[str, object]) -> dict[str, object]:
    """The one conversion both readers share: a list field written 'a, b' becomes ['a', 'b']. Pydantic does the rest."""
    values = dict(raw)
    for key, field in kind.model_fields.items():
        if get_origin(field.annotation) is list and isinstance(values.get(key), str):
            values[key] = [v.strip() for v in values[key].split(",") if v.strip()]
    return values


def first_error(e: ValidationError) -> tuple[str, str]:
    first = e.errors()[0]
    return str(first["loc"][0]), first["msg"]


class Reader(ABC):
    """Where domain objects come from. Abstract: a Markdown folder, a SQLite database, anything else."""

    @abstractmethod
    def read[T: Record](self, kind: type[T], name: str) -> T: ...


class MarkdownReader(Reader):
    """One .md file per object: {folder}/{name}.md. Metadata between the first two --- lines, then the body."""

    def __init__(self, folder: Path):
        self.folder = folder

    def read(self, kind, name):
        path = self.folder / f"{name}.md"
        return self.parse(kind, path.name, path.read_text())

    def parse[T: Record](self, kind: type[T], filename: str, text: str) -> T:
        lines = text.splitlines()
        if not lines or lines[0].strip() != "---":
            raise FileError(f"{filename}:1: expected --- to open the metadata")
        end = next((n for n in range(1, len(lines)) if lines[n].strip() == "---"), None)
        if end is None:
            raise FileError(f"{filename}: the metadata is never closed with ---")
        raw: dict[str, object] = {"name": Path(filename).stem}
        line_of: dict[str, int] = {}
        for n in range(1, end):
            if not lines[n].strip():
                continue
            key, colon, value = lines[n].partition(":")
            if not colon:
                raise FileError(f"{filename}:{n + 1}: expected 'key: value', found {lines[n]!r}")
            raw[key.strip()] = value.strip()
            line_of[key.strip()] = n + 1
        if kind.body:
            raw[kind.body] = "\n".join(lines[end + 1 :]).strip()
        try:
            return kind(**from_text(kind, raw))
        except ValidationError as e:
            key, msg = first_error(e)
            raise FileError(f"{filename}:{line_of.get(key, 1)}: {key}: {msg}") from None


class SqliteReader(Reader):
    """One table per kind of object, named after its class: EngineSpec rows live in the table EngineSpec.
    Its columns are the object's fields; a list is written 'a, b', as in an .md file."""

    def __init__(self, db: sqlite3.Connection):
        self.db = db
        self.db.row_factory = sqlite3.Row

    def read(self, kind, name):
        table = kind.__name__
        try:
            row = self.db.execute(f'SELECT * FROM "{table}" WHERE name = ?', (name,)).fetchone()
        except sqlite3.OperationalError as e:
            raise FileError(f"table {table}: {e}") from None
        if row is None:
            raise FileError(f"table {table}: no row named {name!r}")
        raw = {key: row[key] for key in row.keys() if row[key] is not None}
        try:
            return kind(**from_text(kind, raw))
        except ValidationError as e:
            key, msg = first_error(e)
            raise FileError(f"table {table}, row {name!r}: {key}: {msg}") from None


# ═══ The engine as a domain object, and the ReactEngine made from it ═══

TOOLS = {tool.__name__: tool for tool in (count_down, reply)}  # every tool the app has; an engine picks by name


class EngineSpec(Record):
    """An engine, as data: what engines/{name}.md or a row of the EngineSpec table holds."""

    body: ClassVar[str | None] = "instructions"

    description: str
    tools: list[str]
    response: str  # responses/{response}.md
    format: Literal["json", "toon"]
    retries: int = 1
    max_steps: int = 8
    instructions: str


def new_engine(spec: EngineSpec, inference: Inference, store: MessageStore, thread: str) -> ReactEngine:
    """new ReactEngine(…), for one request: the skeleton from the spec, wherever it was read from;
    this thread's messages from the store. The inference is the app's, not the spec's."""
    unknown = [t for t in spec.tools if t not in TOOLS]
    if unknown:
        raise FileError(f"{spec.name}: tools: no tool named {', '.join(unknown)}")
    return ReactEngine(
        name=spec.name,
        instructions=SystemInstructions(text=spec.instructions),
        tools=Tools(tools=[TOOLS[t] for t in spec.tools]),
        context=Context(),
        history=History(store=store, engine=spec.name, thread=thread),
        response=ResponseInstructions(
            answer=read_response(HERE / "responses" / f"{spec.response}.md"),
            format=Json() if spec.format == "json" else Toon(),
        ),
        inference=inference,
        retries=spec.retries,
        max_steps=spec.max_steps,
    )


# ═══ The cases ═══

# A dict is a good answer, written by the format under test; a string is sent as it is.
CASES = {
    "1 · answered, with two tool calls": (
        "Count down from 17 and tell me the two numbers after it.",
        [
            {"think": ["17 given, so step down once"], "act": ['count_down "17"']},
            {"think": ["16 now, one more step"], "act": ['count_down "16"']},
            {"think": ["16 and 15 are the two after 17, so reply"], "act": ['reply "16, then 15"']},
        ],
    ),
    "2 · a bad answer, sent back once, then answered": (
        "Count down one from 9.",
        [
            "Sure! The next number is 8.",
            {"think": ["9 given, step down once"], "act": ['count_down "9"']},
            {"think": ["got 8"], "act": ['reply "8"']},
        ],
    ),
    "3 · a bad answer twice: the engine stops": (
        "Count down one from 9.",
        ["Sure! The next number is 8.", "think: 9 given. act: reply 8"],
    ),
}


# Engine files that are wrong, each read as if from disk.
BROKEN = {
    "loud.md": "---\ndescription: Shouts.\ntools: count_down, shout\nresponse: Standard\nformat: toon\n---\nShout.",
    "yaml.md": "---\ndescription: Answers in YAML.\ntools: reply\nresponse: Standard\nformat: yaml\n---\nAnswer.",
    "typo.md": "---\ndescription: A typo.\ntools: reply\nresponse: Standard\nformat: toon\nretires: 2\n---\nAnswer.",
}


def run(title: str, engine: ReactEngine, said: str) -> None:
    print(f"\n\n{'═' * 74}\n{title}\n{'═' * 74}")
    show("the person", said)
    try:
        show("REPLY to the person", engine.loop(said))
    except Stopped as stop:
        show("STOPPED", str(stop))
    engine.exit()


def store_row(db: sqlite3.Connection, record: Record) -> None:
    """Only to fill the demo database: one table per class, one column per field, a list written 'a, b'."""
    table, columns = type(record).__name__, list(type(record).model_fields)
    db.execute(f'CREATE TABLE IF NOT EXISTS "{table}" ({", ".join(f'"{c}" TEXT' for c in columns)})')
    values = [", ".join(v) if isinstance(v, list) else v for v in record.model_dump().values()]
    db.execute(f'INSERT INTO "{table}" VALUES ({", ".join("?" * len(columns))})', values)


def main() -> None:
    markdown = MarkdownReader(HERE / "engines")
    shutil.rmtree(HERE / "history", ignore_errors=True)  # PROTOTYPE: the messages are written fresh each run
    messages = MarkdownMessages(HERE / "history")

    if "--live" in sys.argv:
        engine = new_engine(markdown.read(EngineSpec, "counter"), LocalModel(), messages, "live")
        run("live · engines/counter.md", engine, input("\nSay something to the local model: "))
        return

    for number, (title, (said, answers)) in enumerate(CASES.items(), 1):
        # a new ReactEngine for each request; each case is a thread of its own
        engine = new_engine(markdown.read(EngineSpec, "counter"), Scripted(answers=[]), messages, f"case-{number}")
        if "--json" in sys.argv:
            engine.response.format = Json()
        fmt = engine.response.format
        engine.inference.answers = [a if isinstance(a, str) else fmt.write(a) for a in answers]
        run(f"{title} · engines/counter.md, {type(fmt).__name__}", engine, said)

    print(f"\n\n{'═' * 74}\n4 · engine files that are wrong: refused when read\n{'═' * 74}")
    for filename, text in BROKEN.items():
        try:
            new_engine(markdown.parse(EngineSpec, filename, text), Scripted(answers=[]), messages, "broken")
        except FileError as error:
            show(filename, str(error))

    print(f"\n\n{'═' * 74}\n5 · the same engine, read from SQLite\n{'═' * 74}")
    db = sqlite3.connect(":memory:")  # in memory: gone when the script ends
    from_md = markdown.read(EngineSpec, "counter")
    store_row(db, from_md)
    rows = db.execute('SELECT name, description, tools, response, format, retries, max_steps FROM "EngineSpec"').fetchall()
    show("table EngineSpec (instructions column left out here)", "\n".join(" | ".join(map(str, r)) for r in rows))
    sqlite = SqliteReader(db)
    from_db = sqlite.read(EngineSpec, "counter")
    show("SqliteReader.read(EngineSpec, 'counter') == MarkdownReader.read(EngineSpec, 'counter')", str(from_db == from_md))
    for name in ("loud",):
        try:
            sqlite.read(EngineSpec, name)
        except FileError as error:
            show(f"SqliteReader.read(EngineSpec, {name!r})", str(error))
    said, answers = CASES["1 · answered, with two tool calls"]
    engine = new_engine(from_db, Scripted(answers=[]), messages, "case-5")
    engine.inference.answers = [engine.response.format.write(a) for a in answers]
    run("5 · case 1 again, its engine read from the EngineSpec table", engine, said)

    # 6 · the next request in thread case-1: a new ReactEngine, the instructions from engines/,
    #     the messages so far from history/counter/case-1.md
    engine = new_engine(markdown.read(EngineSpec, "counter"), Scripted(answers=[]), messages, "case-1")
    engine.inference.answers = [
        engine.response.format.write(a)
        for a in (
            {"think": ["15 was the last number, so step down from 15"], "act": ['count_down "15"']},
            {"think": ["got 14"], "act": ['reply "14"']},
        )
    ]
    run("6 · the next request in thread case-1: a new ReactEngine reads the messages back", engine, "And the next one?")

    print(f"\n\n{'═' * 74}\nthe files\n{'═' * 74}")
    show("engines/ (the skeleton)", "\n".join(str(p.relative_to(HERE)) for p in sorted((HERE / "engines").rglob("*.md"))))
    show("history/ (the run-time messages)", "\n".join(str(p.relative_to(HERE)) for p in sorted((HERE / "history").rglob("*.md"))))
    show("history/counter/case-1.md", messages.path("counter", "case-1").read_text())


if __name__ == "__main__":
    main()
