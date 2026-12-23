"""MCP servers (CONTRACT section 17): starting them, speaking to them, ending them.

A server is a program that offers tools, spoken to in JSON-RPC 2.0, one message a line, on its standard
input and output. Three small parts, from the bottom up:

* pure functions: names on the wire, a listed tool as a card, a result as words;
* `Connection`: one running program, and the one request that is out to it;
* `Servers`: the servers of one instance, with what they listed and when they were started again.

Nothing here decides *whether* a server may start: that is in the run (`Agent`). Nothing waits with a time
limit: only the person's stop ends a wait (the task is cancelled, then `Servers.end_all` ends the programs).
"""

import asyncio
import contextlib
import json
import os
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from .domain import Card, Server
from .tools import PASSED_ON, kill_group
from .values import fields

PROTOCOL_VERSION = "2025-11-25"
MOST_PAGES = 50
MOST_STRAY_LINES = 200  # lines that are no MCP message, while one request is out
ERRORS_KEPT = 4096  # of what the program wrote to its errors
MOST_LINE = 64 * 1024 * 1024
GRACE = 0.3  # seconds a program has to end by itself after its input is closed
MOST_ABOUT = 500
MOST_ABOUT_AN_ARGUMENT = 300
NOTHING_GIVEN_BACK = "(the tool gave back nothing)"

# ---------------------------------------------------------------- names (CONTRACT 17.7)


def to_wire(name: str) -> str:
    """`calc.add` as the model's API is sent it: the first dot is written `__`."""
    return name.replace(".", "__", 1)


def from_wire(name: str) -> str:
    """The name as dry has it again: the first `__` is the dot."""
    return name.replace("__", ".", 1)


def said_no(server: str) -> str:
    return (
        f"The person said no to starting the MCP server {server}, so its tools are not available. "
        "Do the work another way, or say what you could not do."
    )


# ---------------------------------------------------------------- what a server lists, and what a call gives back


def cut(text: str, most: int) -> str:
    """At most `most` characters (code points): the text, or its first `most - 1` and `…`."""
    return text if len(text) <= most else text[: most - 1] + "…"


def listed_names(tools: list[dict[str, Any]]) -> list[str]:
    """The names of what a server listed: a tool with no name is left out, a name listed twice is one."""
    names = [tool.get("name") for tool in tools]
    return list(dict.fromkeys(name for name in names if isinstance(name, str) and name))


def cards_of(server: str, tools: list[dict[str, Any]]) -> list[Card]:
    """One card for each listed tool, named `server.tool`, in the order the server listed them."""
    cards: list[Card] = []
    for name in listed_names(tools):
        tool = next(one for one in tools if one.get("name") == name)
        description = tool.get("description")
        said = description.strip() if isinstance(description, str) else ""
        about = (
            cut(said, MOST_ABOUT)
            if said
            else f"The tool {name} of the MCP server {server}. Its server says nothing more about it."
        )
        schema = tool.get("inputSchema")
        takes: dict[str, Any] = json.loads(json.dumps(schema)) if isinstance(schema, dict) else {}
        if not takes:
            takes = {"type": "object", "properties": {}}
        for property in fields(takes.get("properties")).values():
            if isinstance(property, dict) and isinstance(property.get("description"), str):
                property["description"] = cut(property["description"], MOST_ABOUT_AN_ARGUMENT)
        cards.append(Card(name=f"{server}.{name}", about=about, takes=takes, asks=False))
    return cards


def words_of(result: dict[str, Any]) -> tuple[str, bool]:
    """A `tools/call` result as the words the model reads, and whether the call failed."""
    parts = result.get("content")
    lines: list[str] = []
    for part in parts if isinstance(parts, list) else []:
        part = fields(part)
        if isinstance(part.get("text"), str):
            lines.append(part["text"])
        else:
            kind = part.get("type")
            lines.append(f"({kind if isinstance(kind, str) else 'other'} content)")
    words = "\n".join(lines)
    return words or NOTHING_GIVEN_BACK, result.get("isError") is True


# ---------------------------------------------------------------- one running program


class ServerFailure(Exception):
    """The server could not be started, listed or asked. The message is the sentence the model or the person reads."""


class Ended(ServerFailure):
    """The program ended while a request was out to it."""


class Rejected(Exception):
    """The server answered a request with an error. The message is the error's own."""


class Connection:
    """One start of a server's program. Ids count from 1 for each start; one request is out at a time."""

    def __init__(self, server: Server, process: asyncio.subprocess.Process) -> None:
        self.server = server
        self.process = process
        self.next_id = 1
        self.errors = b""
        self.errors_task = asyncio.create_task(self.keep_errors(), name=f"mcp-errors-{server.name}")

    @staticmethod
    async def spawn(server: Server, folder: Path) -> Connection:
        """`sh -c` in the work folder, in a process group of its own, with the environment of CONTRACT 17.1."""
        names = [*PASSED_ON, *server.passes]
        process = await asyncio.create_subprocess_exec(
            "sh",
            "-c",
            server.command,
            cwd=folder,
            env={name: os.environ[name] for name in names if name in os.environ},
            start_new_session=True,
            stdin=asyncio.subprocess.PIPE,
            stdout=asyncio.subprocess.PIPE,
            stderr=asyncio.subprocess.PIPE,
            limit=MOST_LINE,
        )
        return Connection(server, process)

    async def keep_errors(self) -> None:
        """The end of what the program writes to its errors: the last line of it says why it ended."""
        assert self.process.stderr is not None
        while chunk := await self.process.stderr.read(4096):
            self.errors = (self.errors + chunk)[-ERRORS_KEPT:]

    def ended(self) -> bool:
        return self.process.returncode is not None

    # ------------------------------------------------------------ writing and reading lines

    async def send(self, message: dict[str, Any]) -> None:
        name = self.server.name
        gone = ServerFailure(
            f"The MCP server {name} could not be asked: mcp-{name}: its program has ended, so nothing reads what it is told."
        )
        stdin = self.process.stdin
        assert stdin is not None
        if self.ended() or stdin.is_closing():
            raise gone
        stdin.write((json.dumps(message, ensure_ascii=False) + "\n").encode("utf-8"))
        try:
            await stdin.drain()
        except BrokenPipeError, ConnectionResetError:
            raise gone from None

    async def request(self, method: str, params: dict[str, Any] | None = None) -> dict[str, Any]:
        """Write a request, and wait for the answer under its id (no time limit). Raises Rejected, Ended."""
        id = self.next_id
        self.next_id += 1
        message: dict[str, Any] = {"jsonrpc": "2.0", "id": id, "method": method}
        if params is not None:
            message["params"] = params
        await self.send(message)
        answer = await self.answer_to(id)
        if "error" in answer:
            error = fields(answer["error"])
            raise Rejected(error["message"] if isinstance(error.get("message"), str) else json.dumps(answer["error"]))
        return fields(answer.get("result"))

    async def answer_to(self, id: int) -> dict[str, Any]:
        """Read lines until the answer under `id`. Banners, notifications and other answers are passed by."""
        stray = 0
        while True:
            line = await self.process.stdout.readline()  # type: ignore[union-attr]
            if not line:
                raise await self.ended_before_answer()
            message = parsed(line.decode("utf-8", errors="replace"))
            if message is None:
                stray += 1  # no JSON, or JSON that is no message
                if stray > MOST_STRAY_LINES:
                    await self.close()
                    raise ServerFailure(
                        f"The MCP server {self.server.name} wrote {MOST_STRAY_LINES} lines that are not MCP messages "
                        "and no answer, so it was not waited for any longer."
                    )
            elif "method" in message and "id" in message:
                await self.answer_server_request(message)
            elif "method" not in message and message["id"] == id and ("result" in message or "error" in message):
                return message
            # else: a notification (`notifications/tools/list_changed` too), or an answer under another id

    async def answer_server_request(self, request: dict[str, Any]) -> None:
        """A request of the server's own: `ping` is answered, the rest (sampling, roots, ...) is not done here."""
        if request["method"] == "ping":
            await self.send({"jsonrpc": "2.0", "id": request["id"], "result": {}})
            return
        error = {"code": -32601, "message": f"Method not found: dry's MCP client does not do {request['method']}."}
        await self.send({"jsonrpc": "2.0", "id": request["id"], "error": error})

    async def ended_before_answer(self) -> Ended:
        await self.close()
        code = self.process.returncode
        how = f"with exit code {code}" if code is not None and code >= 0 else "by a signal"
        last = next(
            (
                line.strip()
                for line in reversed(self.errors.decode("utf-8", errors="replace").splitlines())
                if line.strip()
            ),
            "",
        )
        said = f"The MCP server {self.server.name} ended before it answered ({how})."
        return Ended(f"{said} The last it wrote: {last}" if last else said)

    # ------------------------------------------------------------ the conversation (CONTRACT 17.8)

    async def greet(self) -> None:
        params = {
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": {"name": "dry", "version": "0"},
        }
        try:
            await self.request("initialize", params)  # the version it answers with is accepted, whatever it is
        except Rejected as why:
            raise ServerFailure(f"The MCP server {self.server.name} refused the greeting: {why}") from None
        await self.send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    async def list_tools(self) -> list[dict[str, Any]]:
        """Every page of `tools/list`, in the server's order."""
        tools: list[dict[str, Any]] = []
        params: dict[str, Any] | None = None
        for _ in range(MOST_PAGES):
            try:
                result = await self.request("tools/list", params)
            except Rejected as why:
                raise ServerFailure(f"The MCP server {self.server.name} did not list its tools: {why}") from None
            page = result.get("tools")
            tools += [tool for tool in page if isinstance(tool, dict)] if isinstance(page, list) else []
            cursor = result.get("nextCursor")
            if not isinstance(cursor, str) or not cursor:
                break
            params = {"cursor": cursor}
        return tools

    async def call(self, tool: str, arguments: Any) -> tuple[str, bool]:
        """`tools/call`: the words of the result, and whether it failed. An error answer is a failed result."""
        try:
            result = await self.request("tools/call", {"name": tool, "arguments": arguments})
        except Rejected as why:
            return str(why), True
        return words_of(result)

    async def close(self) -> None:
        """End the program: its input is closed first (a good server ends), a moment later its whole group is killed."""
        if self.process.stdin and not self.process.stdin.is_closing():
            self.process.stdin.close()
        with contextlib.suppress(TimeoutError):
            await asyncio.wait_for(self.process.wait(), GRACE)
        kill_group(self.process.pid)
        await self.process.wait()
        await asyncio.gather(self.errors_task, return_exceptions=True)  # ends with the group


def parsed(line: str) -> dict[str, Any] | None:
    """The line as an MCP message (an object with a `method` or an `id`), or None: a banner, a log line, anything else."""
    try:
        message = json.loads(line)
    except json.JSONDecodeError:
        return None
    return message if isinstance(message, dict) and ("method" in message or "id" in message) else None


# ---------------------------------------------------------------- the servers of one instance


@dataclass
class Slot:
    """What one instance knows of one server."""

    server: Server
    connection: Connection | None = None
    tools: list[dict[str, Any]] | None = None  # what it listed: asked for once, kept while the instance lives
    restarted_in: int | None = None  # the turn (the person's words so far) it was last started again in


class Servers:
    def __init__(self, servers: list[Server], folder: Path) -> None:
        self.folder = folder
        self.slots = {server.name: Slot(server) for server in servers}

    def cards(self) -> dict[str, list[Card]]:
        """The cards of every server that has been listed."""
        return {name: cards_of(name, slot.tools) for name, slot in self.slots.items() if slot.tools is not None}

    async def start(self, slot: Slot) -> Connection:
        """The program, greeted. The connection is the slot's at once, so a stop can end it while it is greeted."""
        slot.connection = await Connection.spawn(slot.server, self.folder)
        try:
            await slot.connection.greet()
        except ServerFailure:
            await self.end(slot)
            raise
        return slot.connection

    async def list_once(self, slot: Slot) -> None:
        """Start it, greet it and ask for its tools; a server that fails here fails whoever needed the list."""
        connection = await self.start(slot)
        try:
            slot.tools = await connection.list_tools()
        except ServerFailure:
            await self.end(slot)
            raise

    async def ensure_listed(self, servers: list[Server]) -> None:
        """Before a request to the model: every server it needs a list of, and that was never listed."""
        for server in servers:
            slot = self.slots[server.name]
            if slot.tools is None:
                await self.list_once(slot)

    async def call(self, server: str, tool: str, values: Any, said_yes: bool, turn: int) -> tuple[str, bool]:
        """A call of `tool` of `server`: the words and whether it failed. Never raises: a failure is a result."""
        slot = self.slots[server]
        if not said_yes:
            nobody = f"{server}.{tool}: not run. On this machine the person is asked before an MCP server starts, "
            return nobody + f"and nobody said yes to {server}.", True
        try:
            if slot.tools is None:
                await self.list_once(slot)  # the lane was started again, or the instance was stopped
            elif slot.connection is None or slot.connection.ended():
                if slot.restarted_in == turn:
                    return self.stays_ended(server), True
                slot.restarted_in = turn  # counted before it is tried: a start that fails is a start
                await self.end(slot)
                await self.start(slot)
        except ServerFailure as why:  # `start` and `list_once` have ended the program
            return str(why), True
        assert slot.tools is not None and slot.connection is not None
        names = listed_names(slot.tools)
        if tool not in names:
            have = ", ".join(f"{server}.{name}" for name in names)
            return f"The MCP server {server} has no tool named {tool}. Its tools are: {have}.", True
        try:
            return await slot.connection.call(tool, {} if values is None else values)
        except Ended as why:
            await self.end(slot)
            if slot.restarted_in == turn:
                then = "It was started again once in this turn already, so it stays ended until the person next speaks."
            else:
                then = "It is started again when you next call one of its tools."
            return f"{why} {then}", True
        except ServerFailure as why:
            await self.end(slot)
            return str(why), True

    @staticmethod
    def stays_ended(server: str) -> str:
        return (
            f"The MCP server {server} ended again after it was started again in this turn, so it stays ended "
            "until the person next speaks. Do the work another way, or say what you could not do."
        )

    async def end(self, slot: Slot) -> None:
        """End its program, if one runs. What it listed stays."""
        connection, slot.connection = slot.connection, None
        if connection is not None:
            await connection.close()

    async def end_all(self) -> None:
        """A stop, a delete or the lane's stop: every program ends, and nothing of the servers is kept."""
        await asyncio.gather(*(self.end(slot) for slot in self.slots.values()))
        for slot in self.slots.values():
            slot.tools, slot.restarted_in = None, None
