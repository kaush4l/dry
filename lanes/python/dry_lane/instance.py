"""One instance: a run, its work folder, and the one background task that makes it go.

Concurrency: asyncio, one task per instance (`turn`). The task is made inside the request that
set it off, so it carries that request's trace. Blocking work (disk, the command) never runs on
the event loop's thread. `step()` is the whole host: put a breakpoint there.
"""

import asyncio
import logging
import shutil
import time
from dataclasses import dataclass, field, replace
from datetime import UTC, datetime
from pathlib import Path
from typing import Any, Literal

import httpx
from opentelemetry import trace
from opentelemetry.trace import SpanKind, Status, StatusCode

from . import tools
from .agent import Agent, Refused, last_words, waiting_step
from .artifacts import gather, laid_out
from .domain import (
    Allowed,
    Call,
    CameBack,
    CameBackHeard,
    Doing,
    Growing,
    Heard,
    Kind,
    Mode,
    Moment,
    MomentShown,
    Pacing,
    PersonTurn,
    Prompt,
    Replied,
    Run,
    Said,
    ShortenHeard,
    Shown,
    StoppedHeard,
    Summary,
    Used,
    WantModel,
    to_json,
)
from .errors import ModelFailure, bad_request, not_now, stale
from .folder import Failed, Folder, write_atomically
from .mcp import ServerFailure, Servers
from .model import ask
from .phases import now as phase_index
from .prompts import used_total
from .tools import cut_to_most

MOST_STEPS = 200
MOST_MOMENTS = 200
GROWING_EVERY = 0.05  # at most 20 a second
EMBEDDED_TOOLS = ("run-command", "list-files")  # in embedded mode the open page does these
tracer = trace.get_tracer("dry_lane")


MOST_BEHIND = 10_000
DROPPED = ("", "")  # put last in a dropped reader's queue: its stream ends there


class Bus:
    """Every change, for the event stream. A subscriber is a queue of (event name, JSON text)."""

    def __init__(self) -> None:
        self.queues: set[asyncio.Queue[tuple[str, str]]] = set()

    def publish(self, event: str, data: Any) -> None:
        text = to_json(data)
        for queue in list(self.queues):
            if queue.qsize() >= MOST_BEHIND:  # it does not read: drop it rather than keep all for ever
                self.queues.discard(queue)
                queue.put_nowait(DROPPED)
            else:
                queue.put_nowait((event, text))


@dataclass(eq=False)
class Instance:
    id: str
    name: str
    mode: Mode
    pace: Pacing
    agent: Agent
    run: Run
    directory: Path
    client: httpx.AsyncClient
    bus: Bus
    created: float
    held: list[str] = field(default_factory=list)  # words said while a step was being done
    moments: list[MomentShown] = field(default_factory=list)
    next_seq: int = 1
    version: int = 0
    growing: Growing | None = None
    failure: str | None = None  # why the model could not be asked; the run is unchanged
    busy: Literal["model", "tool"] | None = None  # a request or a command is out
    paused_next: Literal["model", "tool"] | None = None
    permit: bool = False  # `POST step` lets exactly one step through
    task: asyncio.Task[None] | None = None
    poked: bool = False  # something changed while the task was finishing
    removed: bool = False  # once removed, nothing still going on writes the folder again
    last_growing_at: float = 0.0
    growing_flush: asyncio.TimerHandle | None = None

    def __post_init__(self) -> None:
        self.folder = Folder(self.directory / "work")
        self.servers = Servers(self.agent.engine.mcp, self.folder.top)  # none runs before the person said yes

    # ------------------------------------------------------------ what is shown

    def doing(self) -> Doing:
        waits, call = self.agent.waits(self.run)
        if self.failure:
            return Doing(state="failed", tool=None, why=self.failure, next=None)
        if self.run.stopped:
            return Doing(state="stopped", tool=None, why=None, next=None)
        if self.paused_next:
            return Doing(state="paused", tool=None, why=None, next=self.paused_next)
        if waits == "tool" and call:
            return Doing(state="working", tool=call.name, why=None, next=None)
        state = {"person": "asking", "model": "thinking", "notes": "thinking"}.get(waits, "waiting")
        return Doing(state=state, tool=None, why=None, next=None)  # type: ignore[arg-type]

    def summary(self) -> Summary:
        waits, call = self.agent.waits(self.run)
        phases = self.agent.engine.phases
        at = phase_index(phases, self.run.turns)
        read, wrote = used_total(self.run.turns)
        return Summary(
            id=self.id,
            name=self.name,
            engine=self.run.engine,
            mode=self.mode,
            pace=self.pace,
            doing=self.doing(),
            last=last_words(self.run),
            asks=call if waits == "person" else None,
            turns=len(self.run.turns),
            lacks=self.agent.lacks,
            used=Used(read=read, wrote=wrote),
            full=self.agent.full(self.run),
            phase=f"{phases[at].name} ({at + 1} of {len(phases)})" if phases else None,
            held=len(self.held),
            version=self.version,
        )

    def shown(self) -> Shown:
        return Shown(instance=self.summary(), run=self.run, growing=self.growing)

    # ------------------------------------------------------------ the one host function

    async def step(self) -> bool:
        """Do what the run waits for, once. False: nothing more to do now (a person, nothing, a pause, a failure)."""
        waits, call = self.agent.waits(self.run)
        if (
            waits in ("person", "nothing")
            or call is not None
            and self.mode == "embedded"
            and call.name in EMBEDDED_TOOLS
        ):
            return False  # an embedded command is done by the open page, which posts came-back
        kind: Literal["model", "tool"] = "tool" if waits == "tool" else "model"
        if self.pace == "step" and not self.permit:
            self.paused_next = kind
            self.changed()
            return False
        self.permit, self.paused_next = False, None
        with tracer.start_as_current_span("dry.step") as span:
            self.busy = kind  # set before any await: words said from now on are held
            self.changed()
            started = time.monotonic()
            asked: Prompt | None = None
            try:
                if kind == "model":
                    await self.list_servers()
                    asked = await self.prompt_with_artifacts()
                    heard: Heard = await self.ask_model(asked)
                else:
                    assert call is not None
                    heard = await self.run_tool(call)
                moment = self.hear(heard, int((time.monotonic() - started) * 1000), asked)
            except (ModelFailure, ServerFailure, Refused) as why:
                return self.failed(str(why))
            finally:
                self.busy = None
                self.set_growing(None)
            span.set_attributes(
                {
                    "dry.want": moment.before,
                    "dry.heard": heard.kind,
                    "dry.phase": moment.phase or "",
                    "dry.turns": moment.turns_after,
                    "dry.moment": moment.seq,
                }
            )
        self.changed()
        return True

    async def list_servers(self) -> None:
        """Before the model is asked: start and list each server it needs a list of (CONTRACT 17.4)."""
        needed = self.agent.servers_needed(self.run)
        if not needed:
            return
        await self.servers.ensure_listed(needed)
        self.agent = replace(self.agent, listed=self.servers.cards())

    async def prompt_with_artifacts(self) -> Prompt:
        """The prompt, with the artifacts as they are on disk right now (notes carry none)."""
        waits, _ = self.agent.waits(self.run)
        artifacts = ""
        if waits == "model":
            found = await asyncio.to_thread(gather, self.folder, datetime.now().astimezone())
            artifacts = laid_out(found)
        want = self.agent.want(self.run, artifacts)
        assert isinstance(want, WantModel)
        return want.prompt

    async def ask_model(self, prompt: Prompt) -> Replied:
        endpoint = self.agent.endpoint
        with tracer.start_as_current_span(
            "dry.model.ask", kind=SpanKind.CLIENT, attributes={"gen_ai.request.model": endpoint.model}
        ) as span:
            try:
                asked = await ask(self.client, endpoint, prompt, self.set_growing)
            except ModelFailure as why:
                span.set_status(Status(StatusCode.ERROR, str(why)))
                raise
            if asked.replied.used:
                span.set_attributes(
                    {
                        "gen_ai.usage.input_tokens": asked.replied.used.read,
                        "gen_ai.usage.output_tokens": asked.replied.used.wrote,
                    }
                )
            if asked.first_piece_ms is not None:
                span.set_attribute("dry.first_piece_ms", asked.first_piece_ms)
            if not asked.replied.words.strip() and not asked.replied.calls:
                span.set_status(Status(StatusCode.ERROR, "The model answered with nothing."))
            return asked.replied

    async def run_tool(self, call: Any) -> CameBackHeard:
        with tracer.start_as_current_span("dry.tool.run", attributes={"dry.tool": call.name}) as span:
            served = self.agent.served(call.name)
            if served is None:
                heard = await tools.do(call, self.folder)
            else:
                heard = await self.run_served(call, served[0].name, served[1])
            span.set_attribute(
                "dry.failed", heard.failed
            )  # a failed tool is a result the model reads, not a failed span
            return heard

    async def run_served(self, call: Call, server: str, tool: str) -> CameBackHeard:
        """A call of a server's tool (CONTRACT 17.5): the yes is looked up in the run once more."""
        said_yes = self.run.servers.get(server) is True
        turn = sum(isinstance(one, PersonTurn) for one in self.run.turns)
        words, failed = await self.servers.call(server, tool, call.with_, said_yes, turn)
        return CameBackHeard(kind="came_back", words=cut_to_most(words), failed=failed)

    def failed(self, why: str) -> bool:
        self.failure = why
        self.changed()
        return False

    # ------------------------------------------------------------ the turn: step until there is nothing to do

    def go(self) -> None:
        """Start the background task, or tell the running one to look again. Call it inside the request."""
        if self.task and not self.task.done():
            self.poked = True
        elif not self.failure:
            self.task = asyncio.create_task(self.turn(), name=f"turn-{self.id}")  # copies the request's trace context

    async def turn(self) -> None:
        try:
            with tracer.start_as_current_span(
                "dry.turn", attributes={"dry.instance": self.id, "dry.engine": self.run.engine}
            ):
                for _ in range(MOST_STEPS):
                    self.hear_held()
                    if await self.step():
                        continue
                    if not self.poked:
                        break
                    self.poked = False
                else:
                    self.failed(f"The turn took more than {MOST_STEPS} steps without an answer, so it was stopped.")
        except Exception as why:  # a bug of ours: say so on the instance, and in the log
            logging.getLogger("dry_lane").exception("the turn of %s broke", self.id)
            self.failed(f"The host broke: {why!r}")
        finally:
            self.task, self.poked = None, False

    def hear_held(self) -> None:
        """Words said while a step was done are heard, oldest first, as soon as the engine can hear them."""
        while self.held and (waiting_step(self.run) is None or self.run.stopped):
            self.hear(Said(kind="said", words=self.held.pop(0)))
            self.changed()

    # ------------------------------------------------------------ hearing, and the moment it makes

    def hear(self, heard: Heard, ms: int = 0, asked: Prompt | None = None) -> Moment:
        """Hear something, or raise Refused. Every success is one Moment."""
        before_run = self.run
        before = self.kind_of(before_run)
        self.run = self.agent.hear(before_run, heard)
        context = trace.get_current_span().get_span_context()
        phases = self.agent.engine.phases
        moment = Moment(
            seq=self.next_seq,
            at=datetime.now(UTC).isoformat(timespec="milliseconds").replace("+00:00", "Z"),
            heard=heard,
            before=before,
            after=self.kind_of(self.run),
            turns_before=len(before_run.turns),
            turns_after=len(self.run.turns),
            phase=phases[phase_index(phases, self.run.turns)].name if phases else None,
            ms=ms,
            trace_id=f"{context.trace_id:032x}",
            span_id=f"{context.span_id:016x}",
        )
        self.next_seq += 1
        self.moments = [
            *self.moments,
            MomentShown(moment=moment, run_before=before_run, run_after=self.run, asked=asked),
        ][-MOST_MOMENTS:]
        self.bus.publish("moment", {"id": self.id, "moment": moment})
        print(self.log_line(moment), flush=True)
        return moment

    def kind_of(self, run: Run) -> Kind:
        waits, _ = self.agent.waits(run)
        return "model" if waits == "notes" else waits

    def log_line(self, moment: Moment) -> str:
        heard = moment.heard
        what = heard.kind
        if isinstance(heard, Replied) and heard.calls:
            what += f" (calls {', '.join(call.name for call in heard.calls)})"
        return (
            f"{self.id} #{moment.seq}  {moment.before} → {what}  → {moment.after}   phase {moment.phase or '-'}  "
            f"turns {moment.turns_before}→{moment.turns_after}  {moment.ms} ms  trace {moment.trace_id[:4]}…"
        )

    # ------------------------------------------------------------ what the API asks for

    async def say(self, words: str) -> str:
        if not words.strip():
            raise bad_request("Say something first.")
        waits, _ = self.agent.waits(self.run)
        # Held: the model is asked, or a tool is wanted (running, done by the page, or paused before it).
        # While the person is asked, the engine refuses with its own sentence (below).
        if (self.busy or waits == "tool") and not self.run.stopped:
            self.held.append(words)
            self.changed()
            return "Held until this step is done."
        self.hear_or_not_now(Said(kind="said", words=words))
        self.failure = None
        self.changed()
        self.go()
        return "Said."

    def hear_or_not_now(self, heard: Heard) -> Moment:
        try:
            return self.hear(heard)
        except Refused as why:
            raise not_now(str(why)) from None

    async def allow(self, call_id: str, yes: bool) -> None:
        _, call = self.agent.waits(self.run)  # the call a person or a tool waits for
        if call is None or call.id != call_id:
            raise stale()
        self.hear_or_not_now(Allowed(kind="allowed", yes=yes))  # not asked: the engine says what it waits for
        self.changed()
        self.go()

    async def halt(self) -> None:
        """Cancel the task: kills a running command's process group, drops a request in flight; forgets what was held."""
        task = self.task
        if task and not task.done():
            task.cancel()
            await asyncio.gather(task, return_exceptions=True)
        self.task, self.busy, self.paused_next, self.permit, self.failure = None, None, None, False, None
        await self.servers.end_all()  # a stop ends every server: what it listed is asked for again
        self.agent = replace(self.agent, listed={})
        self.held.clear()
        self.set_growing(None)

    async def stop(self) -> None:
        await self.halt()
        self.hear(StoppedHeard(kind="stopped"))
        self.changed()

    async def again(self) -> None:
        if not self.failure:
            raise not_now("Nothing failed, so there is nothing to try again.")
        self.failure = None
        self.changed()
        self.go()

    async def shorten(self) -> None:
        if self.busy == "model":
            raise not_now("The model is answering. Shorten the run once that is done.")
        self.hear_or_not_now(ShortenHeard(kind="shorten"))
        self.changed()
        self.go()

    async def step_once(self) -> None:
        if self.paused_next is None or self.failure:
            raise not_now("The instance is not paused, so there is no step to take.")
        self.permit = True
        self.go()

    async def set_pace(self, pace: Pacing) -> None:
        self.pace = pace
        if pace == "run":
            self.paused_next, self.permit = None, False
        self.changed()
        self.go()

    async def came_back(self, body: CameBack) -> None:
        """Embedded mode: the page did the command or the listing and gives back what it made."""
        waiting = waiting_step(self.run)
        if self.mode != "embedded":
            raise not_now("This instance does its tools here; only an embedded one is answered by the page.")
        if waiting is None or waiting.call.id != body.call:
            raise stale()
        if waiting.call.name not in EMBEDDED_TOOLS or self.busy:
            raise not_now("The page does not do this tool: this host does.")
        if body.files is not None:
            try:
                await asyncio.to_thread(self.folder.replace_text_files, body.files)
            except Failed as why:
                raise bad_request(str(why)) from None
        self.hear_or_not_now(CameBackHeard(kind="came_back", words=body.words, failed=body.failed))
        self.changed()
        self.go()

    # ------------------------------------------------------------ changes: version, events, disk

    def changed(self) -> None:
        """Call after anything the Summary or the run shows has changed: new version, event, `instance.json`."""
        if self.removed:
            return
        self.version += 1
        self.bus.publish("instance", self.summary())
        kept = {"id": self.id, "name": self.name, "engine": self.run.engine, "mode": self.mode, "pace": self.pace}
        # a small file, written on the loop's thread: no second write can overtake this one
        write_atomically(self.directory / "instance.json", to_json({**kept, "created": self.created, "run": self.run}))

    def set_growing(self, growing: Growing | None) -> None:
        """What the model has written so far; sent at most 20 times a second, the last one always (None when done)."""
        if growing is None and self.growing is None:
            return
        self.growing = growing
        if self.growing_flush:
            self.growing_flush.cancel()
            self.growing_flush = None
        wait = self.last_growing_at + GROWING_EVERY - time.monotonic()
        if growing is None or wait <= 0:
            self.send_growing()
        else:
            self.growing_flush = asyncio.get_running_loop().call_later(wait, self.send_growing)

    def send_growing(self) -> None:
        self.growing_flush, self.last_growing_at = None, time.monotonic()
        self.bus.publish("growing", {"id": self.id, "growing": self.growing})

    async def remove(self) -> None:
        self.removed = True
        await self.halt()
        await asyncio.to_thread(shutil.rmtree, self.directory, ignore_errors=True)
