"""All instances, kept on disk: `<state>/instances/<id>/instance.json` and `work/`."""

import asyncio
import json
import time
from pathlib import Path

import httpx

from .agent import Agent
from .domain import Mode, Pacing, Run, Start, Summary, ToolTurn
from .engine_files import Endpoint, Shared, card_of
from .errors import bad_request, not_found
from .folder import write_atomically
from .instance import Bus, Instance
from .phases import card as goto_card

STOPPED_BEFORE = "Stopped before it answered. It may have run."


class Instances:
    def __init__(self, shared: Shared, endpoint: Endpoint, state: Path, client: httpx.AsyncClient, bus: Bus) -> None:
        self.shared, self.endpoint, self.client, self.bus = shared, endpoint, client, bus
        self.folder = state / "instances"
        self.counters_file = state / "counters.json"
        self.counters: dict[str, int] = {}
        self.all: dict[str, Instance] = {}

    def agent(self, engine: str, mode: Mode) -> Agent:
        """The engine with the cards of this mode; the tools of the engine that the host has not got are `lacks`."""
        cards = {spec["name"]: card_of(spec, mode) for spec in self.shared.tool_specs}
        file = self.shared.engines[engine]
        have = [cards[name] for name in file.tools if name in cards]
        goto = goto_card(file.phases)
        no_servers = [] if mode == "native" else [f"{server.name}.*" for server in file.mcp]
        return Agent(
            engine=file,
            cards=[*have, *([goto] if goto else [])],
            lacks=[*(name for name in file.tools if name not in cards), *no_servers],
            endpoint=self.endpoint,
            ask_for_notes=self.shared.ask_for_notes,
            read_the_notes=self.shared.read_the_notes,
            serving=mode == "native",  # an embedded instance runs no server (CONTRACT 17.2)
        )

    # ------------------------------------------------------------ reading back

    def load(self) -> None:
        """Read the instances back. A step that was allowed but has no result is failed: it may have run."""
        if self.counters_file.exists():
            self.counters = json.loads(self.counters_file.read_text(encoding="utf-8"))
        loaded: list[Instance] = []
        for file in self.folder.glob("*/instance.json"):
            kept = json.loads(file.read_text(encoding="utf-8"))
            run = Run.model_validate(kept["run"])
            turns = [
                turn.model_copy(update={"came_back": STOPPED_BEFORE, "failed": True})
                if isinstance(turn, ToolTurn) and turn.allowed is True and turn.came_back is None
                else turn
                for turn in run.turns
            ]
            run = run.model_copy(update={"turns": turns})
            loaded.append(self.make(kept["id"], kept["name"], kept["mode"], kept["pace"], run, kept["created"]))
        for instance in sorted(loaded, key=lambda one: one.created):
            self.all[instance.id] = instance

    def make(self, id: str, name: str, mode: Mode, pace: Pacing, run: Run, created: float) -> Instance:
        agent = self.agent(run.engine, mode)
        return Instance(id, name, mode, pace, agent, run, self.folder / id, self.client, self.bus, created)

    def resume(self) -> None:
        """Work goes on where it was."""
        for instance in self.all.values():
            instance.changed()
            instance.go()

    # ------------------------------------------------------------ the API's questions

    def get(self, id: str) -> Instance:
        if id not in self.all:
            raise not_found(f"No instance has the id {id}.")
        return self.all[id]

    def summaries(self) -> list[Summary]:
        return [instance.summary() for instance in self.all.values()]

    def next_id(self, engine: str) -> str:
        """`{engine}-{n}`, n counting up per engine, never used twice (the counter is kept)."""
        self.counters[engine] = self.counters.get(engine, 0) + 1
        write_atomically(self.counters_file, json.dumps(self.counters))
        return f"{engine}-{self.counters[engine]}"

    async def start(self, body: Start) -> Instance:
        if body.engine not in self.shared.engines:
            raise not_found(
                f"There is no engine named {body.engine}. The engines are: {', '.join(sorted(self.shared.engines))}."
            )
        if body.words is not None and not body.words.strip():
            raise bad_request("Say something first.")
        id = self.next_id(body.engine)
        mode, pace = body.mode or "native", body.pace or "run"
        run = Run(engine=body.engine, turns=[], stopped=False, shorten=False, servers={})
        instance = self.make(id, body.name or id, mode, pace, run, time.time())
        self.all[id] = instance
        instance.changed()
        if body.words is not None:
            await instance.say(body.words)
        return instance

    async def remove(self, id: str) -> None:
        instance = self.get(id)
        del self.all[id]
        await instance.remove()
        self.bus.publish("gone", {"id": id})

    async def close(self) -> None:
        for instance in self.all.values():
            if instance.task:
                instance.task.cancel()
        await asyncio.gather(*(i.task for i in self.all.values() if i.task), return_exceptions=True)
        await asyncio.gather(*(i.servers.end_all() for i in self.all.values()))  # the lane's stop ends the servers
