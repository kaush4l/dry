"""The agent: `want` and `hear`, both pure (CONTRACT sections 3, 4, 5). No network, disk, clock or random.

`want(run)` says what the run waits for. `hear(run, heard)` returns a new run, or raises `Refused`
and changes nothing. If a bug is in the engine it is in one of these two (or in `Instance.step`).
"""

from dataclasses import dataclass, field
from typing import Any, Literal

from . import phases as ph
from .domain import (
    Allowed,
    Call,
    CameBackHeard,
    Card,
    Engine,
    Heard,
    Message,
    ModelTurn,
    NotesTurn,
    PersonTurn,
    Prompt,
    Replied,
    Run,
    Said,
    Server,
    ShortenHeard,
    StoppedHeard,
    ToolTurn,
    Turn,
    Want,
    WantModel,
    WantNothing,
    WantPerson,
    WantTool,
)
from .engine_files import Endpoint
from .mcp import said_no
from .prompts import BYTES_IN_A_TOKEN, guess, in_view, message_of, not_replied_to, with_artifacts, with_results_cut
from .values import fields

START = "mcp-server"  # the name of the call that asks the person whether a server may start (17.3)

type Waits = Literal["model", "notes", "person", "tool", "nothing"]


class Refused(Exception):
    """What was heard cannot be heard now. The message is the sentence for the person."""


@dataclass(frozen=True)
class Agent:
    engine: Engine
    cards: list[Card]  # the engine's tools this host has, in the file's order, then goto-phase
    lacks: list[str]  # the engine's tools this host has not got
    endpoint: Endpoint
    ask_for_notes: str
    read_the_notes: str
    serving: bool = True  # MCP servers run in this mode (CONTRACT 17.2)
    listed: dict[str, list[Card]] = field(default_factory=dict)  # the cards of the servers listed so far (17.4)

    # ------------------------------------------------------------ small readings of a run

    def card(self, name: str) -> Card | None:
        return next((card for card in self.cards if card.name == name), None)

    def offered(self, at: int) -> list[Card]:
        """The cards offered in phase `at`: dry's own as the phase says (goto-phase last), then each server's."""
        own = self.cards
        if self.engine.phases:
            own = [card for card in self.cards if self.engine.phases[at].has(card.name)]
        return [*own, *self.served_cards(at)]

    def phase_now(self, run: Run) -> int:
        return ph.now(self.engine.phases, run.turns)

    def system(self, run: Run) -> str:
        """The instructions, the phase section, and what the model is told about servers the person said no to."""
        at = self.phase_now(run)
        section = ph.section(self.engine.phases, at)
        text = f"{self.engine.instructions}\n\n{section}" if section else self.engine.instructions
        refused = "\n".join(
            said_no(server.name) for server in self.servers_in(at) if run.servers.get(server.name) is False
        )
        return f"{text}\n\n{refused}" if refused else text

    def size(self, run: Run) -> int:
        """About how many tokens the model would be sent: the server's count for its newest answer, plus a guess."""
        view = in_view(run.turns)
        for index in range(len(view) - 1, -1, -1):
            turn = view[index]
            if isinstance(turn, ModelTurn) and turn.used:
                return turn.used.read + turn.used.wrote + guess(view[index + 1 :])
        named = [card for cards in self.listed.values() for card in cards if self.names_served(card.name)]
        cards = "[" + ",".join(card.model_dump_json() for card in [*self.cards, *named]) + "]"
        section = ph.section(self.engine.phases, self.phase_now(run))
        prompt_bytes = sum(len(text.encode("utf-8")) for text in (self.engine.instructions, section, cards))
        return prompt_bytes // BYTES_IN_A_TOKEN + guess(view)

    def full(self, run: Run) -> int | None:
        holds = self.endpoint.holds
        return None if holds is None else self.size(run) * 100 // holds

    def too_long(self, run: Run) -> bool:
        holds = self.endpoint.holds
        if holds is None or not any(isinstance(turn, ModelTurn) for turn in in_view(run.turns)):
            return False
        return self.size(run) > min(holds // 4 * 3, holds - min(self.endpoint.limit, holds))

    # ------------------------------------------------------------ want

    def waits(self, run: Run) -> tuple[Waits, Call | None]:
        """What the run waits for, first match wins (section 3)."""
        if run.stopped:
            return "nothing", None
        step = waiting_step(run)
        if step is not None:
            question = self.question_for(run, step.call.name)
            if question is not None:
                return "person", question
            card = self.card(step.call.name)
            asks = card is not None and card.asks and step.allowed is None
            return ("person" if asks else "tool"), step.call
        if run.shorten:
            return "notes", None
        last = next((turn for turn in reversed(run.turns) if not isinstance(turn, NotesTurn)), None)
        if isinstance(last, (PersonTurn, ToolTurn)):
            if self.too_long(run):
                return "notes", None
            question = self.question_for(run, None)
            return ("person", question) if question is not None else ("model", None)
        return "nothing", None  # the model only talked, or nothing was said yet

    def want(self, run: Run, artifacts: str = "") -> Want:
        """What the run waits for. `artifacts` is the text of `laid_out`, put last in the model's prompt."""
        waits, call = self.waits(run)
        match waits, call:
            case (("model" | "notes"), _):
                return WantModel(kind="model", prompt=self.prompt(run, artifacts, for_notes=waits == "notes"))
            case "person", Call():
                return WantPerson(kind="person", call=call)
            case "tool", Call():
                return WantTool(kind="tool", call=call)
            case _:
                return WantNothing(kind="nothing")

    def prompt(self, run: Run, artifacts: str, for_notes: bool) -> Prompt:
        at = self.phase_now(run)
        turns = in_view(run.turns)
        if for_notes:
            fits = self.endpoint.holds is None or self.size(run) + self.endpoint.limit < self.endpoint.holds
            turns = turns if fits else with_results_cut(turns)
        messages = [message_of(turn, self.read_the_notes) for turn in turns]
        if for_notes:
            messages.append(Message(role="user", content=self.ask_for_notes.strip(), calls=[], call_id=None))
        else:
            messages = with_artifacts(messages, artifacts)
        cards = self.offered(at)
        calls_only = bool(self.engine.phases) and self.engine.phases[at].response == "call"
        return Prompt(
            system=self.system(run),
            messages=messages,
            tools=cards,
            must_call=calls_only and not for_notes and bool(cards),
        )

    # ------------------------------------------------------------ hear

    def hear(self, run: Run, heard: Heard) -> Run:
        waits, asked = self.waits(run)
        match heard:
            case Said():
                return self._said(run, heard)
            case Replied():
                if waits == "model":
                    return self._answered(run, heard)
                if waits == "notes":
                    return self._noted(run, heard)
                raise not_waited_for(waits, "a model's reply")
            case Allowed():
                if waits != "person":
                    raise not_waited_for(waits, "a yes or no")
                return self._allowed(run, heard, asked)
            case CameBackHeard():
                if waits != "tool":
                    raise not_waited_for(waits, "a tool's result")
                return self._came_back(run, heard)
            case ShortenHeard():
                return self._shorten(run)
            case StoppedHeard():
                return self._stopped(run)

    def _said(self, run: Run, heard: Said) -> Run:
        if waiting_step(run) is not None and not run.stopped:
            raise Refused("A tool is in the middle. Say it once that is done, or stop the run.")
        if not heard.words.strip():
            raise Refused("Say something first.")
        turn = PersonTurn(kind="person", words=heard.words)
        servers = {name: yes for name, yes in run.servers.items() if yes}  # every no is forgotten (17.3)
        return run.model_copy(update={"turns": [*run.turns, turn], "stopped": False, "servers": servers})

    def _allowed(self, run: Run, heard: Allowed, asked: Call | None) -> Run:
        if asked is not None and asked.name == START:
            return self._started(run, heard, str(fields(asked.with_).get("name")))
        if heard.yes:
            return with_step_changed(run, {"allowed": True})
        return with_step_changed(
            run, {"allowed": False, "came_back": "The person said no to this call.", "failed": True}
        )

    def _started(self, run: Run, heard: Allowed, server: str) -> Run:
        """The answer to a question about starting a server (17.3). A no closes every step waiting for its tools."""
        run = run.model_copy(update={"servers": {**run.servers, server: heard.yes}})
        if heard.yes:
            return run
        refused = {"came_back": said_no(server), "failed": True}  # `allowed` stays null
        turns: list[Turn] = [
            turn.model_copy(update=refused)
            if isinstance(turn, ToolTurn) and turn.came_back is None and self.served_by(turn.call.name) == server
            else turn
            for turn in run.turns
        ]
        return run.model_copy(update={"turns": turns})

    def _came_back(self, run: Run, heard: CameBackHeard) -> Run:
        return with_step_changed(run, {"came_back": heard.words, "failed": heard.failed})

    def _shorten(self, run: Run) -> Run:
        if waiting_step(run) is not None and not run.stopped:
            raise Refused("A tool is in the middle. Shorten the run once that is done.")
        if run.stopped:
            raise Refused("The run is stopped. Say something to it first.")
        if not any(isinstance(turn, ModelTurn) for turn in in_view(run.turns)):
            raise Refused("There is nothing to shorten yet.")
        return run.model_copy(update={"shorten": True})

    def _stopped(self, run: Run) -> Run:
        stopped = "The person stopped the run before this answered. It may have run."
        turns: list[Turn] = [
            turn.model_copy(update={"came_back": stopped, "failed": True})
            if isinstance(turn, ToolTurn) and turn.came_back is None
            else turn
            for turn in run.turns
        ]
        return run.model_copy(update={"turns": turns, "stopped": True, "shorten": False})

    def _noted(self, run: Run, heard: Replied) -> Run:
        words = heard.words.strip()
        if not words:
            raise Refused("The model wrote no notes to shorten the run with. Try again.")
        notes = NotesTurn(kind="notes", words=words, asked=not_replied_to(run), used=heard.used)
        return run.model_copy(update={"turns": [*run.turns, notes], "shorten": False})

    def _answered(self, run: Run, heard: Replied) -> Run:
        """The model's turn, then one tool turn per call, in order (section 5)."""
        words, thought = heard.words.strip(), heard.thought.strip()
        if not words and not heard.calls:
            raise Refused("The model answered with nothing: no words and no tool. Ask again.")
        calls = own_ids(run, heard.calls)
        at = self.phase_now(run)  # a worked goto-phase moves it for the calls after it
        steps: list[Turn] = []
        for call in calls:
            step, at = self.step_for(run, call, at)
            steps.append(step)
        model = ModelTurn(kind="model", words=words, thought=thought, calls=calls, used=heard.used)
        return run.model_copy(update={"turns": [*run.turns, model, *steps]})

    def step_for(self, run: Run, call: Call, at: int) -> tuple[ToolTurn, int]:
        """The tool turn of a call made in phase `at`, and the phase after it: waiting, or failed at once."""
        phases = self.engine.phases
        if call.name == ph.GOTO and len(phases) >= 2:
            why = self.values_refusal(call)
            words, failed, at = (why, True, at) if why else ph.go(phases, at, ph.name_of(call))
        else:
            served = self.served(call.name)
            why = self.refusal(call, at) if served is None else self.served_refusal(run, served[0], call, at)
            words, failed = why, why is not None
        return ToolTurn(kind="tool", call=call, allowed=None, came_back=words, failed=failed), at

    def values_refusal(self, call: Call) -> str | None:
        """Why a call's values cannot be given to its tool: not an object, or a needed value missing."""
        if not isinstance(call.with_, dict):
            return f"{call.name}: its values must be a JSON object, a value for each name."
        required = self.card(call.name).takes["required"]  # type: ignore[union-attr]
        missing = [name for name in required if call.with_.get(name) is None]
        return f"{call.name}: it needs {', '.join(missing)}." if missing else None

    def refusal(self, call: Call, at: int) -> str | None:
        """Why a call cannot be done in phase `at`, first match wins (section 5, rules 2 to 6)."""
        offered = self.names(at)
        if self.card(call.name) is None:
            if call.name in self.lacks:
                return f"{call.name} is not available on this host."
            return f"There is no tool named {call.name}. The tools are: {offered}."
        if self.engine.phases and not self.engine.phases[at].has(call.name):
            return f"{call.name} is not a tool of the {self.engine.phases[at].name} phase. Its tools are: {offered}."
        return self.values_refusal(call)

    # ------------------------------------------------------------ MCP servers (CONTRACT section 17)

    def served(self, called: str) -> tuple[Server, str] | None:
        """`calc.add` taken apart, when the engine names a server `calc`: the server, and the tool there."""
        name, dot, tool = called.partition(".")
        server = next((one for one in self.engine.mcp if one.name == name), None)
        return (server, tool) if dot and tool and server else None

    def served_by(self, called: str) -> str | None:
        found = self.served(called)
        return found[0].name if found else None

    def offers_served(self, at: int, called: str) -> bool:
        """Whether the model is offered the server tool `calc.add` in phase `at`: the phase's line, else the server's."""
        found = self.served(called)
        if found is None:
            return False
        server, tool = found
        phase = self.engine.phases[at] if self.engine.phases else None
        if phase is not None and phase.tools is not None:
            return phase.has(called)
        return "*" in server.tools or tool in server.tools

    def names_served(self, called: str) -> bool:
        """Whether the file names the server tool anywhere: its server's line, or any phase's."""
        return any(self.offers_served(at, called) for at in range(max(1, len(self.engine.phases))))

    def servers_in(self, at: int) -> list[Server]:
        """The servers some tool of which phase `at` offers, in the file's order. None where no server runs."""
        if not self.serving:
            return []
        phase = self.engine.phases[at] if self.engine.phases else None
        if phase is not None and phase.tools is not None:
            return [server for server in self.engine.mcp if any(t.startswith(f"{server.name}.") for t in phase.tools)]
        return [server for server in self.engine.mcp if server.tools]

    def servers_needed(self, run: Run) -> list[Server]:
        """The servers whose lists the next request to the model needs: offered in this phase, and the person said yes."""
        return [server for server in self.servers_in(self.phase_now(run)) if run.servers.get(server.name) is True]

    def served_cards(self, at: int) -> list[Card]:
        """The cards of the listed servers' tools that phase `at` offers, server by server in the file's order."""
        cards = [card for server in self.engine.mcp for card in self.listed.get(server.name, [])]
        return [card for card in cards if self.offers_served(at, card.name)]

    def names(self, at: int) -> str:
        """What a refusal lists: the cards offered in phase `at`, then the server tools the file writes for it."""
        names = [card.name for card in self.offered(at)]
        phase = self.engine.phases[at] if self.engine.phases else None
        if phase is not None and phase.tools is not None:
            written = [tool for tool in phase.tools if self.served(tool)]
        else:
            written = [f"{server.name}.{tool}" for server in self.engine.mcp for tool in server.tools]
        return ", ".join([*names, *(name for name in written if name not in names)])

    def question_for(self, run: Run, called: str | None) -> Call | None:
        """The question to ask the person now about starting a server, if one is to be asked (17.3).

        `called`: the name of the call that waits; None when the model is next, and the phase's servers are looked at.
        """
        if not self.serving:
            return None
        if called is not None:
            found = self.served(called)
            unanswered = [found[0]] if found else []
        else:
            unanswered = self.servers_in(self.phase_now(run))
        server = next((one for one in unanswered if one.name not in run.servers), None)
        if server is None:
            return None
        with_: dict[str, Any] = {"name": server.name, "command": server.command}
        if server.passes:
            with_["passes"] = server.passes
        return Call(id=f"mcp-{server.name}-{len(run.turns)}", name=START, with_=with_)

    def served_refusal(self, run: Run, server: Server, call: Call, at: int) -> str | None:
        """Why a call of a server's tool cannot be done: no server runs here, the file does not offer it, or a no (17.5)."""
        if not self.serving:
            return f"{call.name}: MCP servers do not run inside a Linux machine yet."
        if not self.offers_served(at, call.name):
            phase = self.engine.phases[at] if self.engine.phases else None
            if phase is not None and phase.tools is not None:
                return f"{call.name} is not a tool of the {phase.name} phase. Its tools are: {self.names(at)}."
            return (
                f"{call.name} is not a tool this engine's file names of the MCP server {server.name}. "
                f"The tools are: {self.names(at)}."
            )
        return said_no(server.name) if run.servers.get(server.name) is False else None


# ---------------------------------------------------------------- helpers on a run


def waiting_step(run: Run) -> ToolTurn | None:
    """The first tool turn with no result yet."""
    return next((t for t in run.turns if isinstance(t, ToolTurn) and t.came_back is None), None)


def with_step_changed(run: Run, update: dict[str, Any]) -> Run:
    """The run with the waiting step changed (`hear` has made sure there is one)."""
    waiting = waiting_step(run)
    turns = [turn.model_copy(update=update) if turn is waiting else turn for turn in run.turns]
    return run.model_copy(update={"turns": turns})


def own_ids(run: Run, calls: list[Call]) -> list[Call]:
    """An id that is empty, or already in the run (or earlier in this answer), becomes `call-N`."""
    taken = [turn.call.id for turn in run.turns if isinstance(turn, ToolTurn)]
    owned: list[Call] = []
    for call in calls:
        number = len(taken) + 1
        while not call.id or call.id in taken:
            call = call.model_copy(update={"id": f"call-{number}"})
            number += 1
        taken.append(call.id)
        owned.append(call)
    return owned


WAITS_FOR = {
    "model": "the model's reply",
    "notes": "the model's notes",
    "person": "the person's yes or no",
    "tool": "a tool's result",
    "nothing": "the person to say something",
}


def not_waited_for(waits: Waits, heard: str) -> Refused:
    return Refused(f"The run did not wait for that: it waits for {WAITS_FOR[waits]}, and heard {heard}.")


def last_words(run: Run) -> str:
    """For `Summary.last`: the newest person words or non-blank model words, trimmed, at most 200 characters."""
    for turn in reversed(run.turns):
        words = turn.words.strip() if isinstance(turn, (PersonTurn, ModelTurn)) else ""
        if words:
            return words if len(words) <= 200 else words[:199] + "…"
    return ""
