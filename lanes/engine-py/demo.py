"""examples/demo.rs: every flow of the counter engine, a scripted model standing in.

    uv run demo.py            scripted
    uv run demo.py --live     ask the model in app/settings.md (glimmer by default)
"""

import sys
from pathlib import Path

from engine import EngineSpec, JsonlMessages, MarkdownReader, ReactEngine, Scripted, Stopped
from main import APP, TOOLBOX, inference_from


# ═══ Running it ═══


def show(what: str, text: str) -> None:
    print(f"\n── {what} " + "─" * max(0, 70 - len(what)))
    print("\n".join("   " + line for line in text.splitlines()))


def request(said: str, answers: list[dict | str] | None = None) -> None:
    """One request: read the engine, make a new ReactEngine, run its loop once, let it go."""
    spec = MarkdownReader(APP).read(EngineSpec, "counter")
    inference = inference_from(APP) if answers is None else Scripted(answers=[])
    engine = ReactEngine.new(spec, inference, JsonlMessages(APP / "history"), TOOLBOX, watch=show)
    if answers is not None:  # a dict is a good answer, written in the engine's format; a string is sent as it is
        fmt = engine.response.format
        inference.answers = [a if isinstance(a, str) else fmt.write(a) for a in answers]
    show("the person", said)
    try:
        show("REPLY", engine.loop(said))
    except Stopped as stop:
        show("STOPPED", str(stop))
    engine.exit()


def main() -> None:
    history = JsonlMessages(APP / "history").path("counter")
    history.unlink(missing_ok=True)  # each run of main starts the counter's history afresh

    if "--live" in sys.argv:
        request(input("Say something to the local model: "))
        return

    print("\n═══ 1 · two tool calls, then reply")
    request(
        "Count down from 17 and tell me the two numbers after it.",
        [
            {"think": ["17 given, so step down once"], "act": ['count_down(17)']},
            {"think": ["16 now, one more step"], "act": ['count_down(16)']},
            {"think": ["16 and 15 are the two after 17"], "act": ['reply(16, then 15)']},
        ],
    )
    print("\n═══ 2 · the next request: a new ReactEngine reads history/counter.jsonl back")
    request(
        "And the next one?",
        [
            {"think": ["15 was the last, so step down from 15"], "act": ['count_down(15)']},
            {"think": ["got 14"], "act": ['reply(14)']},
        ],
    )
    print("\n═══ 3 · an artifact's tools, one of them nested")
    request(
        "Note that I need to buy milk, and tag it home.",
        [
            {"think": ["add the note, then its tag"], "act": ['notes.add(buy milk)', 'notes.tags.add(home)']},
            {"think": ["both done"], "act": ['reply(Noted: buy milk, tagged home)']},
        ],
    )
    print("\n═══ 4 · a bad answer, sent back once, then answered")
    request("Count down one from 9.", ["Sure! It is 8.", {"think": ["9 given"], "act": ['reply(8)']}])
    print("\n═══ 5 · a bad answer twice: the engine stops")
    request("Count down one from 9.", ["Sure! It is 8.", "think: 9. act: reply(8)"])

    show("app/history/counter.jsonl", history.read_text())


if __name__ == "__main__":
    main()
