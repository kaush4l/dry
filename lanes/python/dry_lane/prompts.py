"""Turns into what the model is sent, and how big that is (CONTRACT section 7). Pure."""

from .artifacts import LEAD
from .domain import Message, ModelTurn, NotesTurn, PersonTurn, Prompt, Run, ToolTurn, Turn

BYTES_IN_A_TOKEN = 3
MOST_OF_A_RESULT = 2000
FAILED = "Failed: "  # in front of a failed tool's text, for the APIs that have no flag for it


def in_view(turns: list[Turn]) -> list[Turn]:
    """The turns from the newest notes turn on, or all."""
    for index in range(len(turns) - 1, -1, -1):
        if isinstance(turns[index], NotesTurn):
            return turns[index:]
    return turns


def used_total(turns: list[Turn]) -> tuple[int, int]:
    read = wrote = 0
    for turn in turns:
        if isinstance(turn, (ModelTurn, NotesTurn)) and turn.used:
            read, wrote = read + turn.used.read, wrote + turn.used.wrote
    return read, wrote


def guess(turns: list[Turn]) -> int:
    """About how many tokens some turns are: their bytes as compact JSON, divided by 3."""
    return sum(len(turn.model_dump_json(by_alias=True).encode("utf-8")) for turn in turns) // BYTES_IN_A_TOKEN


def with_notes_filled_in(template: str, notes: NotesTurn) -> str:
    """The text of read-the-notes.md; `{asked}` inside the notes themselves is left as it is."""
    asked = notes.asked or "Nothing waits for an answer."
    before, found, after = template.strip().partition("{notes}")
    return before + notes.words + after.replace("{asked}", asked) if found else template


def message_of(turn: Turn, read_the_notes: str) -> Message:
    match turn:
        case PersonTurn():
            return Message(role="user", content=turn.words, calls=[], call_id=None)
        case NotesTurn():
            return Message(role="user", content=with_notes_filled_in(read_the_notes, turn), calls=[], call_id=None)
        case ToolTurn():
            words = turn.came_back or "No result."
            content = f"{FAILED}{words}" if turn.failed else words
            return Message(role="tool", content=content, calls=[], call_id=turn.call.id)
        case ModelTurn():
            return Message(role="assistant", content=turn.words, calls=turn.calls, call_id=None)


def with_artifacts(messages: list[Message], artifacts: str) -> list[Message]:
    """The artifacts go last: at the end of the last message when it is the user's, else on their own."""
    if not artifacts:
        return messages
    told = f"{LEAD}\n\n{artifacts}"
    if messages and messages[-1].role == "user":
        last = messages[-1]
        return [*messages[:-1], last.model_copy(update={"content": f"{last.content}\n\n{told}"})]
    return [*messages, Message(role="user", content=told, calls=[], call_id=None)]


def apart(prompt: Prompt) -> tuple[list[Message], str]:
    """The messages without the artifacts, and the artifacts: `with_artifacts` the other way round."""
    last = prompt.messages[-1] if prompt.messages else None
    if last is None or last.role != "user":
        return prompt.messages, ""
    told = f"{LEAD}\n\n"
    if last.content.startswith(told):
        return prompt.messages[:-1], last.content
    at = last.content.rfind(f"\n\n{told}")
    if at < 0:
        return prompt.messages, ""
    return [*prompt.messages[:-1], last.model_copy(update={"content": last.content[:at]})], last.content[at + 2 :]


def not_replied_to(run: Run) -> str:
    """Everything the person said since the model's last reply, oldest first (older notes' `asked` too)."""
    said: list[str] = []
    for turn in reversed(in_view(run.turns)):
        if isinstance(turn, ModelTurn) and not turn.calls:
            break
        if isinstance(turn, PersonTurn):
            said.append(turn.words)
        elif isinstance(turn, NotesTurn) and turn.asked:
            said.append(turn.asked)
    return "\n\n".join(reversed(said))


def cut_to(words: str, most: int) -> str:
    raw = words.encode("utf-8")
    if len(raw) <= most:
        return words
    return raw[:most].decode("utf-8", errors="ignore") + "\n[The rest is left out here.]"


def with_results_cut(turns: list[Turn]) -> list[Turn]:
    """When the run no longer fits beside the question for notes, each tool result is cut short."""
    cut: list[Turn] = []
    for turn in turns:
        if isinstance(turn, ToolTurn) and turn.came_back is not None:
            turn = turn.model_copy(update={"came_back": cut_to(turn.came_back, MOST_OF_A_RESULT)})
        cut.append(turn)
    return cut
