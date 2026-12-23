"""A restart: instances are read back from `<state>/instances/<id>/` and work goes on where it was."""

from pathlib import Path

import httpx
import pytest

from dry_lane.domain import Call, ModelTurn, PersonTurn, Run, Start, ToolTurn
from dry_lane.engine_files import load_shared, read_endpoint
from dry_lane.instance import Bus
from dry_lane.instances import STOPPED_BEFORE, Instances

SHARED_FOLDER = Path(__file__).parents[2] / "shared"
SHARED = load_shared(SHARED_FOLDER)
MOCK = read_endpoint("mock.md", (SHARED_FOLDER / "models" / "mock.md").read_text(encoding="utf-8"))


@pytest.fixture
async def client():
    async with httpx.AsyncClient() as client:
        yield client


def open_set(state: Path, client: httpx.AsyncClient) -> Instances:
    """A set of instances on a state folder: the same call a restart makes."""
    return Instances(SHARED, MOCK, state, client, Bus())


def step(id: str, allowed: bool | None, came_back: str | None = None) -> ToolTurn:
    call = Call(id=id, name="run-command", with_={"command": "sleep 100"})
    return ToolTurn(kind="tool", call=call, allowed=allowed, came_back=came_back, failed=False)


def run_with(*steps: ToolTurn) -> Run:
    turns = [
        PersonTurn(kind="person", words="go"),
        ModelTurn(kind="model", words="", thought="", calls=[s.call for s in steps], used=None),
        *steps,
    ]
    return Run(engine="helper", turns=turns, stopped=False, shorten=False, servers={})


async def test_a_step_that_was_allowed_but_not_answered_is_failed_after_a_restart(
    tmp_path: Path, client: httpx.AsyncClient
) -> None:
    before = open_set(tmp_path, client)
    instance = await before.start(Start(engine="helper"))
    instance.run = run_with(step("a", allowed=True))
    instance.changed()

    after = open_set(tmp_path, client)
    after.load()
    turn = after.get("helper-1").run.turns[-1]
    assert isinstance(turn, ToolTurn)
    assert (turn.came_back, turn.failed) == (STOPPED_BEFORE, True)
    assert STOPPED_BEFORE == "Stopped before it answered. It may have run."


async def test_a_step_still_waiting_for_the_yes_stays_waiting(tmp_path: Path, client: httpx.AsyncClient) -> None:
    before = open_set(tmp_path, client)
    instance = await before.start(Start(engine="helper"))
    instance.run = run_with(step("a", allowed=None))
    instance.changed()

    after = open_set(tmp_path, client)
    after.load()
    turn = after.get("helper-1").run.turns[-1]
    assert isinstance(turn, ToolTurn)
    assert (turn.allowed, turn.came_back) == (None, None)


async def test_ids_continue_after_a_restart_also_after_a_remove(tmp_path: Path, client: httpx.AsyncClient) -> None:
    first = open_set(tmp_path, client)
    await first.start(Start(engine="helper"))
    second = open_set(tmp_path, client)
    second.load()
    assert (await second.start(Start(engine="helper"))).id == "helper-2"

    await second.remove("helper-1")
    third = open_set(tmp_path, client)
    third.load()
    assert sorted(third.all) == ["helper-2"]
    assert (await third.start(Start(engine="helper"))).id == "helper-3"  # helper-1 is never used twice


async def test_the_work_folder_survives_a_restart(tmp_path: Path, client: httpx.AsyncClient) -> None:
    before = open_set(tmp_path, client)
    instance = await before.start(Start(engine="helper"))
    instance.folder.write("notes.txt", "keep me")

    after = open_set(tmp_path, client)
    after.load()
    assert after.get("helper-1").folder.read("notes.txt") == "keep me"
