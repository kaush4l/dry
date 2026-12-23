"""Reading `shared/`: engine files, the tool table, the model's endpoint file, two texts."""

import json
import re
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Literal

from pydantic import BaseModel

from .domain import Card, Engine, Mode, Phase, Server

KNOWN_SECTIONS = "model, tools, mcp, phase: <name>, instructions"
SERVER_KEYS = ("tools", "passes")  # what a server's lines under `## mcp` may say (CONTRACT 17.1)


class Endpoint(BaseModel):
    """Where the model is asked: the `## endpoint` section of a models/*.md file."""

    api: Literal["chat", "messages", "responses", "command"]
    address: str  # "" for a command
    model: str  # "" when the file has none (a command needs none)
    command: str  # "" unless the api is command
    key_variable: str | None
    limit: int
    limit_key: str  # the key the request sends the limit under
    holds: int | None


class Shared(BaseModel):
    engines: dict[str, Engine]
    tool_specs: list[dict[str, Any]]
    ask_for_notes: str
    read_the_notes: str


def load_shared(folder: Path) -> Shared:
    engines: dict[str, Engine] = {}
    for file in sorted((folder / "engines").glob("*.md")):
        engines[file.stem] = read_engine(file.stem, file.read_text(encoding="utf-8"))
    return Shared(
        engines=engines,
        tool_specs=json.loads((folder / "tools.json").read_text(encoding="utf-8")),
        ask_for_notes=(folder / "parts" / "ask-for-notes.md").read_text(encoding="utf-8"),
        read_the_notes=(folder / "parts" / "read-the-notes.md").read_text(encoding="utf-8"),
    )


def card_of(spec: dict[str, Any], mode: Mode) -> Card:
    """One entry of tools.json as the card the model reads in this mode."""
    about = " ".join(part for part in [spec["about"], spec["by_mode"].get(mode)] if part)
    properties = {take["name"]: {"type": "string", "description": take["about"]} for take in spec["takes"]}
    required = [take["name"] for take in spec["takes"] if take["required"]]
    takes = {"type": "object", "properties": properties, "required": required}
    return Card(name=spec["name"], about=about, takes=takes, asks=mode in spec["asks_in"])


# ---------------------------------------------------------------- engine files


def _is_comment(line: str) -> bool:
    text = line.strip()
    return text.startswith("<!--") and text.endswith("-->")


@dataclass
class Section:
    """A `## heading` of a file. `numbers[i]` is the file's line number of `lines[i]` (comments are skipped)."""

    heading: str
    number: int  # the line of the heading
    lines: list[str] = field(default_factory=list)
    numbers: list[int] = field(default_factory=list)


def _sections(text: str) -> tuple[str, list[Section]]:
    """The first paragraph (`about`), then each `## heading` with its line number and lines.

    Everything under `## instructions` is the instructions, even lines that look like headings.
    """
    about: list[str] = []
    ended = False  # a blank line ends the first paragraph
    sections: list[Section] = []
    for number, line in enumerate(text.splitlines(), start=1):
        in_instructions = bool(sections) and sections[-1].heading == "instructions"
        if not in_instructions and _is_comment(line):
            continue
        if not in_instructions and line.startswith("## "):
            sections.append(Section(line[3:].strip(), number))
        elif sections:
            sections[-1].lines.append(line)
            sections[-1].numbers.append(number)
        elif line.strip() and not ended:
            about.append(line.strip())
        elif about:
            ended = True
    return " ".join(about), sections


def _items(name: str, number: int, lines: list[str]) -> list[str]:
    """The `- item` lines under a heading; any other line that is not blank is a mistake."""
    items: list[str] = []
    for offset, line in enumerate(lines, start=1):
        if line.strip() and not line.startswith("- "):
            raise ValueError(f"{name}, line {number + offset}: expected a line `- name`, found `{line}`")
        if line.strip():
            items.append(line[2:].strip())
    return items


def read_engine(name: str, text: str) -> Engine:
    about, sections = _sections(text)
    model: str | None = None
    tools: list[str] = []
    tool_lines: list[int] = []  # the line of each of `tools`
    mcp: list[Server] | None = None
    phases: list[tuple[Phase, int]] = []  # each with the line of its `- tools:` line (0 without one)
    instructions: str | None = None
    for section in sections:
        heading = section.heading
        if heading == "model":
            model = next(iter(_items(name, section.number, section.lines)), None)
        elif heading == "tools":
            tools = _items(name, section.number, section.lines)
            tool_lines = [number for number, line in zip(section.numbers, section.lines) if line.strip()]
        elif heading == "mcp":
            if mcp is not None:
                raise ValueError(f"{name}, line {section.number}: `## mcp` is here twice")
            mcp = _servers(name, section)
        elif heading.startswith("phase:"):
            phases.append(_phase(name, section, heading[len("phase:") :].strip()))
        elif heading == "instructions":
            instructions = "\n".join(section.lines).strip()
        else:
            raise ValueError(
                f"{name}, line {section.number}: `## {heading}` is not a section an engine has ({KNOWN_SECTIONS})"
            )
    if instructions is None:
        raise ValueError(f"{name}: it has no `## instructions` section")
    servers = mcp or []
    _check_server_tools(name, servers, list(zip(tool_lines, tools)), phases)
    return Engine(
        name=name,
        about=about,
        model=model,
        tools=tools,
        mcp=servers,
        instructions=instructions,
        phases=[phase for phase, _ in phases],
    )


def _phase(name: str, section: Section, phase_name: str) -> tuple[Phase, int]:
    """`- tools:` and `- response:` lines lead; the rest is the goal. Also the line of the `- tools:` line."""
    tools: list[str] | None = None
    tools_line = 0
    response: Literal["reply", "call"] = "reply"
    lines = list(zip(section.numbers, section.lines))
    while lines and (lines[0][1].startswith("- tools:") or lines[0][1].startswith("- response:")):
        number, line = lines.pop(0)
        key, _, value = line[2:].partition(":")
        if key == "tools":
            tools = [word.strip() for word in value.split(",") if word.strip()]
            tools_line = number
        elif value.strip() in ("reply", "call"):
            response = "call" if value.strip() == "call" else "reply"
        else:
            raise ValueError(f"{name}, line {section.number}: `response` is reply or call, not `{value.strip()}`")
    goal = "\n".join(line for _, line in lines).strip()
    return Phase(name=phase_name, tools=tools, response=response, goal=goal), tools_line


# ---------------------------------------------------------------- `## mcp` (CONTRACT section 17.1)

SERVER_NAME = re.compile(r"[a-z][a-z0-9]*(-[a-z0-9]+)*")
VARIABLE_NAME = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")


def _servers(name: str, section: Section) -> list[Server]:
    """The servers of `## mcp`: `- name: command` lines, each with `  - tools:` and `  - passes:` lines under it."""
    servers: list[dict[str, Any]] = []
    seen: set[str] = set()  # the settings the newest server has had
    for number, line in zip(section.numbers, section.lines):
        where = f"{name}, line {number}"
        if not line.strip():
            continue
        if line.startswith("  - "):
            if not servers:
                raise ValueError(f"{where}: expected a server first, as `- name: command`, found `{line.strip()}`")
            _setting(where, servers[-1], line[4:], seen)
        elif line.startswith("- "):
            servers.append(_server(where, line[2:], [one["name"] for one in servers]))
            seen = set()
        else:
            raise ValueError(f"{where}: expected a line `- name: command`, found `{line}`")
    return [Server(**one) for one in servers]


def _server(where: str, text: str, taken: list[str]) -> dict[str, Any]:
    name, _, command = (part.strip() for part in text.partition(":"))
    if "." in name:
        raise ValueError(f"{where}: `{name}`: a server's name has no dot, since its tools are named `server.tool`")
    if not SERVER_NAME.fullmatch(name):
        raise ValueError(f"{where}: `{name}`: a name is lower-case letters, digits and dashes")
    if name == "app":
        raise ValueError(
            f"{where}: `app`: no server can be named app, since `app.<tool>` names one of the app's own tools"
        )
    if name in taken:
        raise ValueError(f"{where}: the server `{name}` is here twice")
    if not command:
        raise ValueError(f"{where}: `{name}` needs the command that starts it: `- {name}: python3 server.py`")
    return {"name": name, "command": command, "passes": [], "tools": []}


def _setting(where: str, server: dict[str, Any], text: str, seen: set[str]) -> None:
    key, _, value = (part.strip() for part in text.partition(":"))
    if key not in SERVER_KEYS:
        raise ValueError(f"{where}: `{key}` is not something a server has (tools, passes)")
    if key in seen:
        raise ValueError(f"{where}: `{key}` is here twice under `{server['name']}`")
    seen.add(key)
    names = [word.strip() for word in value.split(",") if word.strip()]
    if key == "passes":
        for word in names:
            if not VARIABLE_NAME.fullmatch(word):
                shown = re.split(r"[=\s]", word)[0]  # what comes before a value: a value may be a key, never repeated
                raise ValueError(
                    f"{where}: `{shown}` is not the name of an environment variable; "
                    "`passes` lists names only (letters, digits and _), never a value"
                )
    server[key] = list(dict.fromkeys(names))  # each once


def _check_server_tools(
    name: str, servers: list[Server], tools: list[tuple[int, str]], phases: list[tuple[Phase, int]]
) -> None:
    """A server's tool is named in `## mcp` or in a phase's `- tools:` line, never under `## tools`."""
    known = [server.name for server in servers]
    for number, entry in tools:
        server, dot, tool = entry.partition(".")
        if dot and server in known:
            raise ValueError(
                f"{name}, line {number}: `{entry}` is a server's tool: name it under its server in `## mcp` "
                f"(`- tools: {tool}`), or in a phase's `- tools:` line"
            )
    for phase, number in phases:
        for entry in phase.tools or []:
            server, dot, tool = entry.partition(".")
            if dot and server not in known:
                raise ValueError(
                    f"{name}, line {number}: `{entry}` names no server of `## mcp`; "
                    "a server's tool is written `server.tool`, or `server.*` for all of them"
                )
            if dot and not tool:
                raise ValueError(
                    f"{name}, line {number}: `{entry}` names no tool; write `{server}.add`, or `{server}.*` for all of them"
                )


# ---------------------------------------------------------------- the model's file (CONTRACT section 16.6)

# What each API calls its answer limit; the first is the one sent when the file writes none.
LIMIT_KEYS = {
    "chat": ["max_tokens", "max_completion_tokens"],
    "messages": ["max_tokens"],
    "responses": ["max_output_tokens"],
    "command": ["max_tokens"],
}
ALL_LIMIT_KEYS = ["max_tokens", "max_completion_tokens", "max_output_tokens"]
ENDPOINT_KEYS = ["api", "address", "model", "command", "key", "holds", *ALL_LIMIT_KEYS]
MOST_TOKENS_DEFAULT = 8192


def ticked(names: list[str]) -> str:
    return " or ".join(f"`{name}`" for name in names)


def read_endpoint(file: str, text: str) -> Endpoint:
    """The model file: `## endpoint` and its `- key: value` lines. The first mistake stops the start.

    A line that cannot be used goes first, from the top; then the whole file is looked at. `file` is the path as given.
    """
    found: dict[str, str] = {}
    limit_line = 0  # the line of the answer limit, once written
    limit_key = ""
    _, sections = _sections(text)
    for section in sections:
        heading, number = section.heading, section.number
        if heading != "endpoint":
            raise ValueError(f"{file}, line {number}: `## {heading}` is not a heading a model file has (endpoint)")
        for offset, line in enumerate(section.lines, start=1):
            if not line.strip():
                continue
            where = f"{file}, line {number + offset}"
            if not line.startswith("- "):
                raise ValueError(f"{where}: expected a line `- key: value`, found `{line}`")
            key, _, value = (part.strip() for part in line[2:].partition(":"))
            if key not in ENDPOINT_KEYS:
                raise ValueError(
                    f"{where}: `{key}` is not something an endpoint has (api, address, model, command, key, holds, "
                    "and the answer limit: max_tokens, max_completion_tokens or max_output_tokens)"
                )
            if key == "key" and not value:
                raise ValueError(
                    f"{where}: `key` is empty: give the name of the environment variable that holds the key, or leave the line out"
                )
            if key == "key" and not re.fullmatch(r"[A-Z_][A-Z0-9_]*", value):
                raise ValueError(
                    f"{where}: `key` is the name of an environment variable (LIKE_THIS) that holds the key, never the key itself"
                )
            if key in ["holds", *ALL_LIMIT_KEYS] and not (value.isascii() and value.isdigit() and int(value) > 0):
                raise ValueError(f"{where}: `{key}` is a number of tokens above 0")
            if key in ALL_LIMIT_KEYS:
                if limit_line:
                    raise ValueError(f"{where}: the answer limit is written once (it is already on line {limit_line})")
                limit_line, limit_key = number + offset, key
            found[key] = value
    return _endpoint(file, found, limit_key)


def _endpoint(file: str, found: dict[str, str], limit_key: str) -> Endpoint:
    """The mistakes of the whole file, in the order of section 16.6."""

    def wrong(problem: str) -> ValueError:
        return ValueError(f"{file}: {problem}")

    api = found.get("api", "")
    if api not in LIMIT_KEYS:
        raise wrong(f"`{api}` is not an API this app speaks (chat, responses, messages, command)")
    mine = LIMIT_KEYS[api]
    if limit_key and limit_key not in mine:
        raise wrong(f"`{limit_key}` is the answer limit of another API; `{api}` takes {ticked(mine)}")
    command, address = found.get("command", ""), found.get("address", "")
    if api == "command" and not command:
        raise wrong("`command` is the program to run, as typed in a terminal: claude -p")
    if api == "command" and address:
        raise wrong("a command has no `address`; the program is in `command`")
    if api != "command" and "command" in found:
        raise wrong(f"`command` is for the command API; `{api}` is reached at its `address`")
    if api != "command" and not address.startswith(("http://", "https://")):
        raise wrong("`address` starts with http:// or https://")
    if "@" in address:
        raise wrong("`address` holds no name or password (no `@`); give the key with `key`")
    sent_under = limit_key or mine[0]
    limit = int(found.get(sent_under, MOST_TOKENS_DEFAULT))
    if api != "command" and "holds" in found and int(found["holds"]) <= limit:
        raise wrong(f"`holds` counts the answer too, so it is more than `{sent_under}` ({limit})")
    if api != "command" and not found.get("model"):
        raise wrong("`model` is the model's name, as its server knows it")
    return Endpoint(
        api=api,  # pyright: ignore[reportArgumentType]  # checked above
        address=address.rstrip("/"),
        model=found.get("model", ""),
        command=command,
        key_variable=found.get("key"),
        limit=limit,
        limit_key=sent_under,
        holds=int(found["holds"]) if "holds" in found else None,
    )
