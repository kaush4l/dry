"""The pure engine: `want` and `hear` (CONTRACT sections 3 to 7). No disk, no network."""

from pathlib import Path
from typing import Any

import pytest

from dry_lane.agent import Agent, Refused
from dry_lane.domain import (
    Allowed,
    Call,
    CameBackHeard,
    ModelTurn,
    NotesTurn,
    PersonTurn,
    Replied,
    Run,
    Said,
    ShortenHeard,
    StoppedHeard,
    ToolTurn,
    Turn,
    Used,
    WantModel,
)
from dry_lane.engine_files import Endpoint, card_of, load_shared, read_endpoint
from dry_lane.phases import card as goto_card
from dry_lane.prompts import guess

SHARED_FOLDER = Path(__file__).parents[2] / "shared"
SHARED = load_shared(SHARED_FOLDER)
MOCK = read_endpoint("mock.md", (SHARED_FOLDER / "models" / "mock.md").read_text(encoding="utf-8"))
SMALL = MOCK.model_copy(update={"holds": 1000, "limit": 256})  # too long above 744 tokens


def agent_of(engine: str, mode: Any = "native", endpoint: Endpoint = MOCK) -> Agent:
    """Made as `Instances.agent` makes it."""
    file = SHARED.engines[engine]
    cards = {spec["name"]: card_of(spec, mode) for spec in SHARED.tool_specs}
    goto = goto_card(file.phases)
    return Agent(
        engine=file,
        cards=[*[cards[name] for name in file.tools if name in cards], *([goto] if goto else [])],
        lacks=[name for name in file.tools if name not in cards],
        endpoint=endpoint,
        ask_for_notes=SHARED.ask_for_notes,
        read_the_notes=SHARED.read_the_notes,
    )


def run_of(engine: str = "helper", *turns: Turn) -> Run:
    return Run(engine=engine, turns=list(turns), stopped=False, shorten=False, servers={})


def call(name: str, values: Any = None, id: str = "c1") -> Call:
    return Call(id=id, name=name, with_={} if values is None else values)


def reply(words: str = "", *calls: Call, used: Used | None = None) -> Replied:
    return Replied(kind="replied", words=words, thought="", calls=list(calls), used=used)


def say(words: str) -> Said:
    return Said(kind="said", words=words)


def hear_all(agent: Agent, run: Run, *all: Any) -> Run:
    for heard in all:
        run = agent.hear(run, heard)
    return run


def refusal(agent: Agent, run: Run, heard: Any) -> str:
    with pytest.raises(Refused) as why:
        agent.hear(run, heard)
    return str(why.value)


def failed_step(agent: Agent, run: Run, name: str, values: Any = None, engine: str = "helper") -> str:
    """The reason a single call to `name` fails at once."""
    run = hear_all(agent, run_of(engine), say("go"), reply("", call(name, values)))
    step = run.turns[-1]
    assert isinstance(step, ToolTurn) and step.failed
    return step.came_back or ""


HELPER = agent_of("helper")
BUILDER = agent_of("builder")
ASKED = HELPER.hear(run_of(), say("go"))  # the model is wanted


# ---------------------------------------------------------------- want


def test_nothing_is_wanted_of_a_new_run_and_after_a_model_only_talked() -> None:
    assert HELPER.want(run_of()).kind == "nothing"
    assert HELPER.want(hear_all(HELPER, run_of(), say("hi"), reply("hello"))).kind == "nothing"


def test_a_person_turn_last_wants_the_model() -> None:
    assert HELPER.want(ASKED).kind == "model"


def test_rule_1_a_stopped_run_wants_nothing_even_with_words_last() -> None:
    stopped = ASKED.model_copy(update={"stopped": True})
    assert HELPER.want(stopped).kind == "nothing"


def test_rule_2_a_waiting_step_wants_a_tool() -> None:
    run = HELPER.hear(ASKED, reply("", call("read")))
    assert HELPER.want(run).kind == "tool"


def test_rule_2_run_command_in_native_asks_the_person_first() -> None:
    run = HELPER.hear(ASKED, reply("", call("run-command", {"command": "ls"})))
    assert HELPER.want(run).kind == "person"
    assert HELPER.want(HELPER.hear(run, Allowed(kind="allowed", yes=True))).kind == "tool"


def test_rule_2_run_command_embedded_does_not_ask() -> None:
    embedded = agent_of("helper", "embedded")
    run = embedded.hear(ASKED, reply("", call("run-command", {"command": "ls"})))
    assert embedded.want(run).kind == "tool"


def test_rule_3_shorten_wants_the_model_for_notes_and_no_tool_is_forced() -> None:
    run = hear_all(HELPER, run_of(), say("a"), reply("b"), ShortenHeard(kind="shorten"))
    want = HELPER.want(run)
    assert isinstance(want, WantModel)
    assert want.prompt.messages[-1].content == SHARED.ask_for_notes.strip()
    assert not want.prompt.must_call


def test_rule_4_too_long_wants_notes_first() -> None:
    used = Used(read=700, wrote=100)  # 800 tokens, above 744
    run = hear_all(HELPER, run_of(), say("a"), reply("b", used=used), say("c"))
    small = agent_of("helper", endpoint=SMALL)
    assert small.too_long(run)
    want = small.want(run)
    assert isinstance(want, WantModel)
    assert want.prompt.messages[-1].content == SHARED.ask_for_notes.strip()


def test_not_too_long_without_holds_or_below_the_limit() -> None:
    run = hear_all(HELPER, run_of(), say("a"), reply("b", used=Used(read=100, wrote=10)), say("c"))
    assert not agent_of("helper", endpoint=SMALL).too_long(run)
    no_holds = agent_of("helper", endpoint=SMALL.model_copy(update={"holds": None}))
    assert not no_holds.too_long(run.model_copy())
    assert no_holds.full(run) is None


def test_size_without_a_count_is_a_guess_of_everything_sent() -> None:
    empty, one = run_of(), run_of("helper", PersonTurn(kind="person", words="hello"))
    assert HELPER.size(one) - HELPER.size(empty) == guess(one.turns)


def test_size_with_a_count_adds_a_guess_of_what_came_after() -> None:
    run = hear_all(HELPER, run_of(), say("a"), reply("b", used=Used(read=30, wrote=12)), say("c"))
    assert HELPER.size(run) == 42 + guess(run.turns[2:])
    assert HELPER.full(run) == HELPER.size(run) * 100 // 100000


# ---------------------------------------------------------------- hear: refusals


def test_said_while_a_step_waits_is_refused() -> None:
    run = HELPER.hear(ASKED, reply("", call("read")))
    assert refusal(HELPER, run, say("x")) == ("A tool is in the middle. Say it once that is done, or stop the run.")


def test_said_blank_is_refused() -> None:
    assert refusal(HELPER, run_of(), say("  ")) == "Say something first."


def test_said_after_a_stop_clears_the_stop() -> None:
    run = hear_all(HELPER, ASKED, StoppedHeard(kind="stopped"), say("again"))
    assert not run.stopped


def test_replied_with_nothing_is_refused() -> None:
    assert refusal(HELPER, ASKED, reply("  ")) == ("The model answered with nothing: no words and no tool. Ask again.")


@pytest.mark.parametrize(
    ("heard", "waits", "what"),
    [
        (reply("x"), "the person to say something", "a model's reply"),
        (Allowed(kind="allowed", yes=True), "the model's reply", "a yes or no"),
        (CameBackHeard(kind="came_back", words="x", failed=False), "the model's reply", "a tool's result"),
    ],
)
def test_what_was_not_waited_for_is_refused(heard: Any, waits: str, what: str) -> None:
    run = ASKED if waits == "the model's reply" else run_of()
    sentence = f"The run did not wait for that: it waits for {waits}, and heard {what}."
    assert refusal(HELPER, run, heard) == sentence


def test_a_yes_when_a_tool_is_wanted_says_it_waits_for_a_result() -> None:
    run = HELPER.hear(ASKED, reply("", call("read")))
    assert "it waits for a tool's result, and heard a yes or no." in refusal(
        HELPER, run, Allowed(kind="allowed", yes=True)
    )


def test_shorten_refusals() -> None:
    waiting = HELPER.hear(ASKED, reply("", call("read")))
    shorten = ShortenHeard(kind="shorten")
    assert refusal(HELPER, waiting, shorten) == "A tool is in the middle. Shorten the run once that is done."
    stopped = HELPER.hear(waiting, StoppedHeard(kind="stopped"))
    assert refusal(HELPER, stopped, shorten) == "The run is stopped. Say something to it first."
    assert refusal(HELPER, run_of(), shorten) == "There is nothing to shorten yet."


def test_a_no_comes_back_failed_and_never_runs() -> None:
    run = HELPER.hear(ASKED, reply("", call("run-command", {"command": "ls"})))
    step = HELPER.hear(run, Allowed(kind="allowed", yes=False)).turns[-1]
    assert isinstance(step, ToolTurn)
    assert (step.allowed, step.came_back, step.failed) == (False, "The person said no to this call.", True)


def test_hear_never_changes_the_old_run() -> None:
    run = ASKED.model_copy(deep=True)
    before = run.model_copy(deep=True)
    HELPER.hear(run, reply("", call("read")))
    assert run == before


def test_stopped_fills_every_open_step_and_drops_shorten() -> None:
    run = HELPER.hear(ASKED, reply("", call("read", id="a"), call("write", {"path": "p", "text": "t"}, "b")))
    stopped = HELPER.hear(run, StoppedHeard(kind="stopped"))
    steps = [turn for turn in stopped.turns if isinstance(turn, ToolTurn)]
    assert stopped.stopped and not stopped.shorten
    assert {step.came_back for step in steps} == {"The person stopped the run before this answered. It may have run."}
    assert all(step.failed for step in steps)


# ---------------------------------------------------------------- hear: calls become steps


def test_a_reply_with_calls_is_a_model_turn_then_a_tool_turn_for_each_call() -> None:
    run = HELPER.hear(ASKED, reply("looking", call("read", id="a"), call("list-files", id="b")))
    kinds = [turn.kind for turn in run.turns]
    assert kinds == ["person", "model", "tool", "tool"]
    assert [t.call.id for t in run.turns if isinstance(t, ToolTurn)] == ["a", "b"]


def test_words_and_thought_are_trimmed() -> None:
    heard = Replied(kind="replied", words=" hi \n", thought=" hmm ", calls=[], used=None)
    model = HELPER.hear(ASKED, heard).turns[-1]
    assert isinstance(model, ModelTurn) and (model.words, model.thought) == ("hi", "hmm")


def test_empty_and_repeated_ids_become_call_n() -> None:
    first = HELPER.hear(ASKED, reply("", call("read", id="")))
    assert [t.call.id for t in first.turns if isinstance(t, ToolTurn)] == ["call-1"]
    # one id is taken (call-1), so the repeat of it and the empty one start at 2 and 3
    both = hear_all(HELPER, first, CameBackHeard(kind="came_back", words="x", failed=False))
    more = HELPER.hear(both, reply("", call("read", id="call-1"), call("read", id="")))
    ids = [t.call.id for t in more.turns if isinstance(t, ToolTurn)]
    assert ids == ["call-1", "call-2", "call-3"]


def test_the_kept_model_turn_has_the_replaced_ids() -> None:
    run = HELPER.hear(ASKED, reply("", call("read", id="x"), call("read", id="x")))
    model = next(t for t in run.turns if isinstance(t, ModelTurn))
    assert [c.id for c in model.calls] == ["x", "call-2"]


# ---------------------------------------------------------------- failed steps (section 5)

TOOLS = "read, write, edit, list-files, run-command, artifact"


def test_an_unknown_tool() -> None:
    assert failed_step(HELPER, run_of(), "nope") == f"There is no tool named nope. The tools are: {TOOLS}."


def test_a_tool_the_engine_names_but_the_host_lacks() -> None:
    assert HELPER.lacks == ["terminal"]
    assert failed_step(HELPER, run_of(), "terminal") == "terminal is not available on this host."


def test_values_that_are_not_an_object() -> None:
    assert failed_step(HELPER, run_of(), "read", "path: a") == (
        "read: its values must be a JSON object, a value for each name."
    )


def test_missing_and_null_values() -> None:
    assert failed_step(HELPER, run_of(), "edit", {"path": "a", "old": None}) == "edit: it needs old, new."


def test_a_tool_outside_the_phase() -> None:
    reason = failed_step(BUILDER, run_of("builder"), "write", {"path": "a", "text": "b"}, "builder")
    assert reason == "write is not a tool of the plan phase. Its tools are: read, artifact, goto-phase."


def test_goto_phase_is_unknown_when_there_is_only_one_phase() -> None:
    assert "There is no tool named goto-phase." in failed_step(HELPER, run_of(), "goto-phase", {"name": "x"})


@pytest.mark.parametrize(
    ("values", "reason"),
    [
        ({}, "goto-phase: it needs name."),
        ({"name": "ship"}, "There is no phase named ship. The phases are: plan, build, prove."),
        ({"name": "PLAN"}, "You are already in plan."),
    ],
)
def test_goto_phase_that_fails(values: Any, reason: str) -> None:
    assert failed_step(BUILDER, run_of("builder"), "goto-phase", values, "builder") == reason


def test_goto_phase_works_whatever_the_capitals_and_moves_the_phase() -> None:
    run = hear_all(BUILDER, run_of("builder"), say("go"), reply("", call("goto-phase", {"name": "BUILD"})))
    step = run.turns[-1]
    assert isinstance(step, ToolTurn)
    assert (step.came_back, step.failed) == ("Left plan. You are now in build.", False)
    assert BUILDER.phase_now(run) == 1


def test_a_later_call_in_the_same_answer_is_judged_in_the_new_phase() -> None:
    to_build = call("goto-phase", {"name": "build"}, "a")
    write = call("write", {"path": "p", "text": "t"}, "b")
    again = call("goto-phase", {"name": "build"}, "c")
    run = hear_all(BUILDER, run_of("builder"), say("go"), reply("", to_build, write, again))
    steps = [t for t in run.turns if isinstance(t, ToolTurn)]
    assert steps[1].came_back is None  # write is not refused: build has no tools line
    assert steps[2].came_back == "You are already in build."


# ---------------------------------------------------------------- phases


def test_a_person_after_a_reply_goes_back_to_the_first_phase() -> None:
    moved = hear_all(BUILDER, run_of("builder"), say("go"), reply("", call("goto-phase", {"name": "prove"})))
    assert BUILDER.phase_now(moved) == 2
    replied = BUILDER.hear(moved, reply("done"))
    assert BUILDER.phase_now(replied) == 2  # the reply alone changes nothing
    assert BUILDER.phase_now(BUILDER.hear(replied, say("more"))) == 0


def test_the_phase_section_of_the_system_text() -> None:
    engine = BUILDER.engine
    plan, build, prove = engine.phases
    expected = f"""## Phases

The plan:
1. **plan** ← now
2. build — {build.goal.split(chr(10))[0]}
3. prove — {prove.goal.split(chr(10))[0]}

Now, plan:
{plan.goal}

Only these tools are yours in this phase: read, artifact, goto-phase.
When it is done (or the work needs another phase), call goto-phase: {{"name": "..."}}. What was done so far is in the history. Reply when the whole work is done."""
    assert BUILDER.system(run_of("builder")) == f"{engine.instructions}\n\n{expected}"


def test_a_call_phase_must_call_and_has_its_own_last_line() -> None:
    run = hear_all(BUILDER, run_of("builder"), say("go"), reply("", call("goto-phase", {"name": "build"})))
    want = BUILDER.want(run)
    assert isinstance(want, WantModel)
    assert want.prompt.must_call
    assert want.prompt.system.endswith(
        "In this phase every answer must call a tool. When it is done (or the work needs another phase), "
        'call goto-phase: {"name": "..."}. What was done so far is in the history.'
    )
    assert "Only these tools" not in want.prompt.system


def test_an_engine_without_phases_has_no_section_and_forces_no_call() -> None:
    want = HELPER.want(ASKED)
    assert isinstance(want, WantModel)
    assert want.prompt.system == HELPER.engine.instructions
    assert not want.prompt.must_call


# ---------------------------------------------------------------- notes


def noted_run() -> Run:
    return hear_all(
        HELPER, run_of(), say("first"), reply("hi"), say("second"), say("third"), ShortenHeard(kind="shorten")
    )


def test_the_notes_turn_keeps_what_the_person_said_since_the_last_reply() -> None:
    run = HELPER.hear(noted_run(), reply("N", used=Used(read=5, wrote=6)))
    notes = run.turns[-1]
    assert isinstance(notes, NotesTurn)
    assert (notes.words, notes.asked, notes.used) == ("N", "second\n\nthird", Used(read=5, wrote=6))
    assert not run.shorten


def test_a_second_notes_turn_keeps_what_the_first_was_asked() -> None:
    # a model turn with calls is not a reply, so the person's older words still count
    step = CameBackHeard(kind="came_back", words="x", failed=False)
    run = hear_all(HELPER, noted_run(), reply("N1"), say("fourth"), reply("", call("read")), step)
    run = hear_all(HELPER, run, ShortenHeard(kind="shorten"), reply("N2"))
    notes = run.turns[-1]
    assert isinstance(notes, NotesTurn) and notes.asked == "second\n\nthird\n\nfourth"


def test_notes_without_words_are_refused_and_calls_in_them_are_ignored() -> None:
    assert refusal(HELPER, noted_run(), reply(" ", call("read"))) == (
        "The model wrote no notes to shorten the run with. Try again."
    )
    run = HELPER.hear(noted_run(), reply("N", call("read")))
    assert [t.kind for t in run.turns][-1] == "notes" and len(run.turns) == len(noted_run().turns) + 1


def test_the_notes_turn_shows_only_from_the_notes_on() -> None:
    run = HELPER.hear(noted_run(), reply("N"))
    want = HELPER.want(run)
    assert isinstance(want, WantModel)
    assert len(want.prompt.messages) == 1  # only the notes: what came before them is gone
    assert "\nN\n" in want.prompt.messages[0].content
    assert want.prompt.messages[0].content.endswith("second\n\nthird")


def test_results_are_cut_for_notes_only_when_the_run_no_longer_fits() -> None:
    big = "x" * 5000
    steps = [reply("", call("read")), CameBackHeard(kind="came_back", words=big, failed=False)]
    for endpoint, cut in ((SMALL, True), (MOCK, False)):
        agent = agent_of("helper", endpoint=endpoint)
        run = hear_all(agent, run_of(), say("a"), *steps, ShortenHeard(kind="shorten"))
        want = agent.want(run)
        assert isinstance(want, WantModel)
        result = next(m for m in want.prompt.messages if m.role == "tool")
        assert result.content.endswith("\n[The rest is left out here.]") == cut
        assert (len(result.content) < 2100) == cut
