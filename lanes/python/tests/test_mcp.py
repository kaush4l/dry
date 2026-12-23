"""MCP servers (CONTRACT section 17): the engine file, names, cards, words, and the talk with a real program."""

import shutil
from pathlib import Path
from typing import Any

import pytest

from dry_lane.agent import START, Agent
from dry_lane.domain import Allowed, Call, ModelTurn, PersonTurn, Replied, Run, Said, ToolTurn, Turn
from dry_lane.engine_files import Endpoint, load_shared, read_endpoint, read_engine
from dry_lane.mcp import Connection, Ended, Servers, cards_of, from_wire, said_no, to_wire, words_of

FAKE = Path(__file__).parents[2] / "conformance" / "fake-mcp.ts"
SHARED_FOLDER = Path(__file__).parents[2] / "shared"
SHARED = load_shared(SHARED_FOLDER)
MOCK = read_endpoint("mock.md", (SHARED_FOLDER / "models" / "mock.md").read_text(encoding="utf-8"))

ADDER = """Adds.

## tools
- read

## mcp
- calc: python3 tools/calc.py
  - tools: add, echo
- issues: npx -y issues-server
  - passes: ISSUES_TOKEN, ISSUES_HOST

## phase: one
- tools: read, calc.add
Add it up.

## phase: all
- tools: calc.*, issues.search
Use them all.

## phase: rest
Finish.

## instructions
You add.
"""


# ---------------------------------------------------------------- the engine file (17.1)


def test_a_file_names_its_servers_and_what_they_say():
    engine = read_engine("adder", ADDER)
    assert [(s.name, s.command, s.passes, s.tools) for s in engine.mcp] == [
        ("calc", "python3 tools/calc.py", [], ["add", "echo"]),
        ("issues", "npx -y issues-server", ["ISSUES_TOKEN", "ISSUES_HOST"], []),
    ]
    assert engine.tools == ["read"]
    assert [phase.tools for phase in engine.phases] == [["read", "calc.add"], ["calc.*", "issues.search"], None]


def test_an_engine_without_servers_has_none():
    assert read_engine("plain", "Plain.\n\n## instructions\nYou work.\n").mcp == []


def test_a_comment_inside_the_section_does_not_move_the_line_numbers():
    text = "A.\n\n## mcp\n<!-- a note -->\n- calc: x\n  - speed: fast\n\n## instructions\nGo.\n"
    with pytest.raises(ValueError, match=r", line 6: `speed` is not something a server has \(tools, passes\)"):
        read_engine("a", text)


def engine_with(mcp: str, extra: str = "", tools: str = "- read") -> str:
    return f"A.\n\n## tools\n{tools}\n\n## mcp\n{mcp}\n\n{extra}## instructions\nGo.\n"


@pytest.mark.parametrize(
    ("file", "line", "sentence"),
    [
        (engine_with("- calc.x: s"), 7, "`calc.x`: a server's name has no dot, since its tools are named `server.tool`"),
        (engine_with("- Calc: s"), 7, "`Calc`: a name is lower-case letters, digits and dashes"),
        (engine_with("- calc_x: s"), 7, "`calc_x`: a name is lower-case letters, digits and dashes"),
        (engine_with("- app: s"), 7, "`app`: no server can be named app, since `app.<tool>` names one of the app's own tools"),
        (engine_with("- calc: s\n- calc: t"), 8, "the server `calc` is here twice"),
        (engine_with("- calc"), 7, "`calc` needs the command that starts it: `- calc: python3 server.py`"),
        (engine_with("- calc: s\n  - tools: a\n  - tools: b"), 9, "`tools` is here twice under `calc`"),
        (engine_with("- calc: s\n  - passes: KEY=abc"), 8, "`KEY` is not the name of an environment variable; `passes` lists names only (letters, digits and _), never a value"),
        (engine_with("- calc: s", tools="- read\n- calc.add"), 5, "`calc.add` is a server's tool: name it under its server in `## mcp` (`- tools: add`), or in a phase's `- tools:` line"),
        (engine_with("- calc: s", "## phase: p\n- tools: calk.add\nGo.\n\n"), 10, "`calk.add` names no server of `## mcp`; a server's tool is written `server.tool`, or `server.*` for all of them"),
        (engine_with("- calc: s", "## phase: p\n- tools: calc.\nGo.\n\n"), 10, "`calc.` names no tool; write `calc.add`, or `calc.*` for all of them"),
    ],
)  # fmt: skip
def test_a_mistake_in_mcp_stops_the_start_with_its_line(file: str, line: int, sentence: str):
    with pytest.raises(ValueError) as stopped:
        read_engine("broken", file)
    assert str(stopped.value) == f"broken, line {line}: {sentence}"


def test_mcp_twice_is_refused():
    with pytest.raises(ValueError, match="`## mcp` is here twice"):
        read_engine("twice", "A.\n\n## mcp\n- a: x\n\n## mcp\n- b: y\n\n## instructions\nGo.\n")


# ---------------------------------------------------------------- names, cards and words


def test_the_first_dot_is_written_as_two_underscores_and_the_first_pair_is_read_as_the_dot():
    for name, wire in [
        ("calc.add", "calc__add"),
        ("git.log.short", "git__log.short"),
        ("files.read__all", "files__read__all"),
    ]:
        assert to_wire(name) == wire
        assert from_wire(wire) == name
    assert to_wire("goto-phase") == from_wire("goto-phase") == "goto-phase"


def test_a_listed_tool_becomes_a_card():
    listed: list[dict[str, Any]] = [
        {"name": "add", "description": "  Adds.  ", "inputSchema": {"type": "object", "properties": {"a": {"type": "number", "description": "x" * 400}}}},
        {"name": "now"},
        {"description": "no name"},
        {"name": ""},
        {"name": "odd", "inputSchema": "not an object"},
        {"name": "add", "description": "listed twice"},
        {"name": "long", "description": "w" * 600},
    ]  # fmt: skip
    cards = cards_of("calc", listed)
    assert [card.name for card in cards] == ["calc.add", "calc.now", "calc.odd", "calc.long"]
    assert cards[0].about == "Adds."
    assert cards[0].takes["properties"]["a"]["description"] == "x" * 299 + "…"
    assert listed[0]["inputSchema"]["properties"]["a"]["description"] == "x" * 400  # what came is not changed
    assert cards[1].about == "The tool now of the MCP server calc. Its server says nothing more about it."
    assert cards[1].takes == cards[2].takes == {"type": "object", "properties": {}}
    assert cards[3].about == "w" * 499 + "…"
    assert not any(card.asks for card in cards)


def test_a_result_is_said_in_words():
    assert words_of({"content": [{"type": "text", "text": "5"}]}) == ("5", False)
    parts = [
        {"type": "text", "text": "one"},
        {"type": "image", "data": "A"},
        {"type": "text", "text": "two"},
        {"data": 1},
    ]
    assert words_of({"content": parts}) == ("one\n(image content)\ntwo\n(other content)", False)
    assert words_of({"content": [], "isError": True}) == ("(the tool gave back nothing)", True)
    assert words_of({"content": [{"type": "text", "text": ""}]}) == ("(the tool gave back nothing)", False)
    assert words_of({"isError": "yes"}) == ("(the tool gave back nothing)", False)  # only `true` is a failure


# ---------------------------------------------------------------- the agent: questions, offers, refusals


def agent_of(text: str = ADDER, serving: bool = True, endpoint: Endpoint = MOCK) -> Agent:
    engine = read_engine("adder", text)
    listed = {
        "calc": cards_of("calc", [{"name": "add"}, {"name": "echo"}, {"name": "fail"}]),
        "issues": cards_of("issues", [{"name": "search"}, {"name": "close"}]),
    }
    return Agent(engine, [], [], endpoint, "", "", serving=serving, listed=listed)


def run_of(*turns: Turn, servers: dict[str, bool] | None = None) -> Run:
    return Run(engine="adder", turns=list(turns), stopped=False, shorten=False, servers=servers or {})


def said(words: str = "go") -> PersonTurn:
    return PersonTurn(kind="person", words=words)


def test_the_first_phase_asks_about_the_servers_it_offers_one_at_a_time():
    agent = agent_of()
    waits, asked = agent.waits(run_of(said()))
    assert waits == "person"
    assert asked == Call(id="mcp-calc-1", name=START, with_={"name": "calc", "command": "python3 tools/calc.py"})
    assert agent.waits(run_of(said(), servers={"calc": True}))[0] == "model"  # `issues` has no tool in phase one


def test_a_question_has_the_names_a_server_passes_and_the_number_of_turns():
    agent = agent_of("A.\n\n## mcp\n- issues: i\n  - tools: *\n  - passes: A, B\n\n## instructions\nGo.\n")
    _, asked = agent.waits(run_of(said(), said("more")))
    assert asked == Call(id="mcp-issues-2", name=START, with_={"name": "issues", "command": "i", "passes": ["A", "B"]})


def test_a_server_whose_phase_names_nothing_of_it_is_not_asked_about():
    only_read = "A.\n\n## mcp\n- calc: c\n  - tools: add\n\n## phase: a\n- tools: read\nGo.\n\n## instructions\nGo.\n"
    assert agent_of(only_read).waits(run_of(said()))[0] == "model"
    assert agent_of(ADDER, serving=False).waits(run_of(said()))[0] == "model"  # embedded: nobody is asked


def test_a_yes_is_kept_and_a_no_is_closing_the_steps_that_wait_for_it():
    agent = agent_of()
    model = ModelTurn(kind="model", words="", thought="", used=None, calls=[Call(id="a", name="calc.add", with_={})])
    waiting = ToolTurn(
        kind="tool", call=Call(id="a", name="calc.add", with_={}), allowed=None, came_back=None, failed=False
    )
    run = run_of(said(), model, waiting, servers={})
    waits, asked = agent.waits(run)
    assert (waits, asked and asked.id) == ("person", "mcp-calc-3")  # asked before the step is done
    heard = agent.hear(run, Allowed(kind="allowed", yes=False))
    step = heard.turns[-1]
    assert isinstance(step, ToolTurn)
    assert (step.allowed, step.came_back, step.failed) == (None, said_no("calc"), True)
    assert heard.servers == {"calc": False}
    assert agent.hear(run, Allowed(kind="allowed", yes=True)).servers == {"calc": True}


def test_speaking_forgets_every_no_and_keeps_the_yes():
    agent = agent_of()
    run = run_of(said(), servers={"calc": False, "issues": True})
    assert agent.hear(run, Said(kind="said", words="again")).servers == {"issues": True}


def test_the_cards_of_a_request_are_dry_own_then_each_servers_in_its_order():
    agent = agent_of()
    assert [card.name for card in agent.offered(0)] == ["calc.add"]  # phase one names one tool of one server
    assert [card.name for card in agent.offered(1)] == ["calc.add", "calc.echo", "calc.fail", "issues.search"]
    assert [card.name for card in agent.offered(2)] == ["calc.add", "calc.echo"]  # no line: the server's own


def test_the_system_text_ends_with_what_the_person_refused():
    agent = agent_of()
    system = agent.system(run_of(said(), servers={"calc": False}))
    assert system.endswith(f"\n\n{said_no('calc')}")
    assert said_no("issues") not in system  # phase one offers nothing of it


def reply_with(*names: str) -> Replied:
    return Replied(
        kind="replied",
        words="",
        thought="",
        used=None,
        calls=[Call(id=f"c{n}", name=name, with_={}) for n, name in enumerate(names)],
    )


def test_a_call_of_a_servers_tool_is_judged_when_it_is_heard():
    agent = agent_of()
    run = run_of(said(), servers={"calc": True})
    heard = agent.hear(run, reply_with("calc.add", "calc.fail", "calc.echo", "fly.x", "calc."))
    results = [turn.came_back for turn in heard.turns if isinstance(turn, ToolTurn)]
    assert results[0] is None  # offered in phase one, the person said yes: it waits for the host
    assert results[1:3] == [
        "calc.fail is not a tool of the one phase. Its tools are: calc.add.",
        "calc.echo is not a tool of the one phase. Its tools are: calc.add.",
    ]
    assert results[3] == "There is no tool named fly.x. The tools are: calc.add."
    assert results[4] == "There is no tool named calc.. The tools are: calc.add."


def test_the_tools_a_refusal_lists_end_with_what_the_file_writes_and_the_cards_do_not_show():
    assert agent_of().names(1) == "calc.add, calc.echo, calc.fail, issues.search, calc.*"


def test_a_servers_tool_not_named_by_a_phase_without_a_line_is_refused_with_the_servers_name():
    plain = "A.\n\n## mcp\n- calc: c\n  - tools: add\n\n## instructions\nGo.\n"
    agent = agent_of(plain)
    heard = agent.hear(run_of(said(), servers={"calc": True}), reply_with("calc.echo"))
    step = heard.turns[-1]
    assert isinstance(step, ToolTurn)
    assert (
        step.came_back
        == "calc.echo is not a tool this engine's file names of the MCP server calc. The tools are: calc.add."
    )


def test_a_call_of_a_servers_tool_in_a_linux_machine_fails_at_once():
    agent = agent_of(serving=False)
    heard = agent.hear(run_of(said()), reply_with("calc.add"))
    step = heard.turns[-1]
    assert isinstance(step, ToolTurn)
    assert (step.came_back, step.failed) == ("calc.add: MCP servers do not run inside a Linux machine yet.", True)


def test_a_call_after_a_no_is_refused_with_the_same_words():
    agent = agent_of()
    heard = agent.hear(run_of(said(), servers={"calc": False}), reply_with("calc.add"))
    step = heard.turns[-1]
    assert isinstance(step, ToolTurn)
    assert step.came_back == said_no("calc")


# ---------------------------------------------------------------- a real program: conformance/fake-mcp.ts

needs_bun = pytest.mark.skipif(shutil.which("bun") is None, reason="the fake server runs on bun")


def fake(tmp_path: Path, flags: str = "") -> Any:
    from dry_lane.domain import Server

    return Server(name="fake", command=f'bun "{FAKE}" {flags}', passes=[], tools=["*"])


def logged(tmp_path: Path) -> list[dict[str, Any]]:
    import json

    return [json.loads(line) for line in (tmp_path / "fake.log").read_text().splitlines()]


@needs_bun
async def test_the_greeting_the_list_in_pages_and_a_call_go_out_as_the_contract_says(tmp_path: Path):
    connection = await Connection.spawn(fake(tmp_path, "--pages"), tmp_path)
    try:
        await connection.greet()
        tools = await connection.list_tools()
        words = await connection.call("echo", {"text": "hello"})
    finally:
        await connection.close()
    assert [tool.get("name") for tool in tools][:3] == ["echo", "fail", "slow"]
    assert len(cards_of("fake", tools)) == 14  # the tool with no name is left out
    assert words == ("hello", False)
    sent = logged(tmp_path)
    assert [(m.get("id"), m["method"]) for m in sent] == [
        (1, "initialize"),
        (None, "notifications/initialized"),
        (2, "tools/list"),
        (3, "tools/list"),
        (4, "tools/call"),
    ]
    assert sent[0]["params"]["protocolVersion"] == "2025-11-25"
    assert sent[3]["params"] == {"cursor": "2"}
    assert sent[4]["params"] == {"name": "echo", "arguments": {"text": "hello"}}


@needs_bun
async def test_an_error_answer_is_a_failed_result_and_a_banner_is_passed_by(tmp_path: Path):
    connection = await Connection.spawn(fake(tmp_path, "--banner"), tmp_path)
    try:
        await connection.greet()
        assert await connection.call("reject", {}) == ("fake: this tool answers with an error, not a result.", True)
        assert await connection.call("fail", {}) == ("fake: this tool always fails.", True)
    finally:
        await connection.close()


@needs_bun
async def test_a_server_that_ends_in_a_call_says_how_and_the_next_call_starts_it_again_once_a_turn(tmp_path: Path):
    servers = Servers([fake(tmp_path)], tmp_path)
    again = "It is started again when you next call one of its tools."
    died = "The MCP server fake ended before it answered (with exit code 3). The last it wrote: fake-mcp: told to crash, so it ends."
    try:
        await servers.ensure_listed([servers.slots["fake"].server])
        first = await servers.call("fake", "pid", {}, True, 1)
        assert await servers.call("fake", "crash", {}, True, 1) == (f"{died} {again}", True)
        second = await servers.call("fake", "pid", {}, True, 1)
        assert second[0] != first[0]  # started again: another process
        assert await servers.call("fake", "crash", {}, True, 1) == (
            f"{died} It was started again once in this turn already, so it stays ended until the person next speaks.",
            True,
        )
        stays = await servers.call("fake", "echo", {"text": "x"}, True, 1)
        assert stays[1] and stays[0].startswith(
            "The MCP server fake ended again after it was started again in this turn"
        )
        assert (await servers.call("fake", "echo", {"text": "x"}, True, 2)) == (
            "x",
            False,
        )  # the person spoke: a new turn
        assert (await servers.call("fake", "fly", {}, True, 2))[0].startswith(
            "The MCP server fake has no tool named fly."
        )
        assert (await servers.call("fake", "echo", {}, False, 2))[0].endswith("nobody said yes to fake.")
    finally:
        await servers.end_all()


@needs_bun
async def test_a_program_that_ends_when_first_spoken_to_fails_the_greeting(tmp_path: Path):
    connection = await Connection.spawn(fake(tmp_path, "--exit 4"), tmp_path)
    with pytest.raises(Ended) as ended:
        await connection.greet()
    assert str(ended.value) == (
        "The MCP server fake ended before it answered (with exit code 4). "
        "The last it wrote: fake-mcp: told to exit with 4 before it answered."
    )
    await connection.close()
