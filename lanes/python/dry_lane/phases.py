"""Phases (CONTRACT section 6). The phase now is worked out from the turns each time, never stored."""

from .domain import Call, Card, ModelTurn, NotesTurn, PersonTurn, Phase, ToolTurn, Turn

GOTO = "goto-phase"


def place(phases: list[Phase], name: str) -> int | None:
    """The index of the phase with this name, whatever its capitals."""
    wanted = name.strip().lower()
    return next((i for i, phase in enumerate(phases) if phase.name.lower() == wanted), None)


def name_of(call: Call) -> str:
    value = call.with_.get("name") if isinstance(call.with_, dict) else None
    return value if isinstance(value, str) else ""


def now(phases: list[Phase], turns: list[Turn]) -> int:
    """Start at 0; a person turn right after a reply goes back to 0; a worked goto-phase moves."""
    at = 0
    replied = False  # the newest turn (notes do not count) is a model turn with no calls
    for turn in turns:
        match turn:
            case PersonTurn():
                if replied:
                    at = 0
                replied = False
            case ModelTurn():
                replied = not turn.calls
            case ToolTurn():
                replied = False
                moved = place(phases, name_of(turn.call)) if turn.call.name == GOTO and not turn.failed else None
                at = at if moved is None else moved
            case NotesTurn():
                pass
    return at


def names(phases: list[Phase]) -> str:
    return ", ".join(phase.name for phase in phases)


def card(phases: list[Phase]) -> Card | None:
    """The card of goto-phase, when there is another phase to go to."""
    if len(phases) < 2:
        return None
    about = f"Moves the work to another of its phases, forward or back. The phases are: {names(phases)}."
    takes = {
        "type": "object",
        "properties": {"name": {"type": "string", "description": "The phase to go to"}},
        "required": ["name"],
    }
    return Card(name=GOTO, about=about, takes=takes, asks=False)


def go(phases: list[Phase], at: int, name: str) -> tuple[str, bool, int]:
    """What a goto-phase from phase `at` comes to: the words, whether it failed, and the phase after it."""
    to = place(phases, name)
    if to is None:
        return f"There is no phase named {name.strip()}. The phases are: {names(phases)}.", True, at
    if to == at:
        return f"You are already in {phases[to].name}.", True, at
    return f"Left {phases[at].name}. You are now in {phases[to].name}.", False, to


def section(phases: list[Phase], at: int) -> str:
    """What the model reads about its phases; empty for an engine without any."""
    if not phases:
        return ""
    now_in = phases[at]
    lines = ["## Phases", "", "The plan:"]
    for index, phase in enumerate(phases):
        first = phase.goal.split("\n")[0]
        lines.append(f"{index + 1}. **{phase.name}** ← now" if index == at else f"{index + 1}. {phase.name} — {first}")
    lines += ["", f"Now, {now_in.name}:", now_in.goal, ""]
    can_move = len(phases) > 1
    if now_in.tools is not None:
        lines.append(
            f"Only these tools are yours in this phase: {', '.join(now_in.tools + ([GOTO] if can_move else []))}."
        )
    moving = f'When it is done (or the work needs another phase), call {GOTO}: {{"name": "..."}}. What was done so far is in the history.'
    if not can_move:
        lines.append("Reply when the work is done.")
    elif now_in.response == "call":
        lines.append(f"In this phase every answer must call a tool. {moving}")
    else:
        lines.append(f"{moving} Reply when the whole work is done.")
    return "\n".join(lines)
