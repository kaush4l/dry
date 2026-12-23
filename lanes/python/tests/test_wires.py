"""The model APIs (CONTRACT section 16): the request each is sent for one Prompt, and how its stream is read."""

import json
from pathlib import Path
from typing import Any

import httpx
import pytest

from dry_lane import wire_command, wire_messages, wire_responses
from dry_lane.domain import Call, Card, Message, Prompt
from dry_lane.engine_files import Endpoint, read_endpoint
from dry_lane.errors import ModelFailure
from dry_lane.model import ask

FILE = Path(__file__).parents[2] / "shared" / "models"
ARTIFACTS = "Your artifacts now:\n\nclock: noon"
CARD = Card(name="read", about="Reads.", takes={"type": "object"}, asks=False)


@pytest.fixture(autouse=True)
def the_key(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("DRY_MOCK_KEY", "secret-key")


def endpoint(api: str) -> Endpoint:
    name = "mock.md" if api == "chat" else f"mock-{api}.md"
    return read_endpoint(name, (FILE / name).read_text(encoding="utf-8"))


def message(role: Any, content: str, calls: list[Call] | None = None, call_id: str | None = None) -> Message:
    return Message(role=role, content=content, calls=calls or [], call_id=call_id)


def prompt_with_a_call() -> Prompt:
    read = Call(id="c1", name="read", with_={"path": "a.txt"})
    messages = [
        message("user", "Look."),
        message("assistant", "Looking.", [read]),
        message("tool", "Failed: no such file", call_id="c1"),
        message("user", f"Again.\n\n{ARTIFACTS}"),
    ]
    return Prompt(system="Be brief.", messages=messages, tools=[CARD], must_call=True)


def test_messages_request() -> None:
    body = wire_messages.request_body(endpoint("messages"), prompt_with_a_call())
    assert body["system"] == "Be brief." and body["max_tokens"] == 4096 and "stream_options" not in body
    assert body["tools"] == [{"name": "read", "description": "Reads.", "input_schema": {"type": "object"}}]
    assert body["tool_choice"] == {"type": "any"}
    user, assistant, results = body["messages"]
    assert user == {"role": "user", "content": [{"type": "text", "text": "Look."}]}
    assert assistant["content"][1] == {"type": "tool_use", "id": "c1", "name": "read", "input": {"path": "a.txt"}}
    # a failed tool is a flag, not words; what the user says next and the artifacts are in the same message
    assert results["content"] == [
        {"type": "tool_result", "tool_use_id": "c1", "content": "no such file", "is_error": True},
        {"type": "text", "text": "Again."},
        {"type": "text", "text": ARTIFACTS},
    ]


def test_responses_request() -> None:
    body = wire_responses.request_body(endpoint("responses"), prompt_with_a_call())
    assert body["instructions"] == "Be brief." and body["store"] is False and body["max_output_tokens"] == 4096
    assert body["tool_choice"] == "required"
    assert body["input"] == [
        {"role": "user", "content": "Look."},
        {"role": "assistant", "content": "Looking."},
        {"type": "function_call", "call_id": "c1", "name": "read", "arguments": '{"path":"a.txt"}'},
        {"type": "function_call_output", "call_id": "c1", "output": "Failed: no such file"},
        {"role": "user", "content": "Again."},
        {"role": "user", "content": ARTIFACTS},  # always apart, last
    ]


def test_command_text() -> None:
    text = wire_command.program_text(prompt_with_a_call())
    assert (
        text
        == f"Be brief.\n\nPerson: Look.\n\nYou: Looking.\n\nTool read: no such file\n\nPerson: Again.\n\n{ARTIFACTS}"
    )


def sse(*events: dict[str, Any] | str) -> str:
    return "".join(f"data: {event if isinstance(event, str) else json.dumps(event)}\n\n" for event in events)


async def asked(api: str, stream: str, status: int = 200) -> Any:
    seen: list[httpx.Request] = []

    def serve(request: httpx.Request) -> httpx.Response:
        seen.append(request)
        return httpx.Response(status, content=stream.encode())

    async with httpx.AsyncClient(transport=httpx.MockTransport(serve)) as client:
        answer = await ask(client, endpoint(api), Prompt(system="s", messages=[], tools=[], must_call=False), print)
    return answer.replied


async def test_chat_stream_joins_the_pieces_of_a_call() -> None:
    piece = {"index": 0, "id": "c1", "function": {"name": "read", "arguments": '{"pa'}}
    rest = {"index": 0, "function": {"arguments": 'th":"a"}'}}
    events: list[Any] = [{"choices": [{"delta": {"tool_calls": [p]}}]} for p in (piece, rest)]
    events.append(
        {
            "choices": [{"delta": {}, "finish_reason": "tool_calls"}],
            "usage": {"prompt_tokens": 5, "completion_tokens": 2},
        }
    )
    replied = await asked("chat", sse(*events))
    assert [(c.id, c.name, c.with_) for c in replied.calls] == [("c1", "read", {"path": "a"})]
    assert replied.used is not None and (replied.used.read, replied.used.wrote) == (5, 2)


async def test_messages_stream() -> None:
    events: list[Any] = [
        {"type": "message_start", "message": {"usage": {"input_tokens": 10, "cache_read_input_tokens": 4}}},
        {"type": "content_block_start", "content_block": {"type": "thinking"}},
        {"type": "content_block_delta", "delta": {"type": "thinking_delta", "thinking": " hm "}},
        {"type": "content_block_start", "content_block": {"type": "text"}},
        {"type": "content_block_delta", "delta": {"type": "text_delta", "text": "Hi"}},
        {"type": "content_block_start", "content_block": {"type": "tool_use", "id": "t1", "name": "read", "input": {}}},
        {"type": "content_block_delta", "delta": {"type": "input_json_delta", "partial_json": '{"path":'}},
        {"type": "content_block_delta", "delta": {"type": "input_json_delta", "partial_json": '"a"}'}},
        {"type": "message_delta", "delta": {"stop_reason": "tool_use"}, "usage": {"output_tokens": 7}},
        {"type": "message_stop"},
    ]
    replied = await asked("messages", sse(*events))
    assert (replied.words, replied.thought) == ("Hi", " hm ")
    assert [(c.id, c.with_) for c in replied.calls] == [("t1", {"path": "a"})]
    assert replied.used is not None and (replied.used.read, replied.used.wrote) == (14, 7)


async def test_messages_without_its_end_is_unfinished() -> None:
    events = [{"type": "message_start", "message": {}}]
    with pytest.raises(ModelFailure, match="ended before it was finished"):
        await asked("messages", sse(*events))


async def test_messages_cut_off() -> None:
    events = [
        {"type": "message_start"},
        {"type": "message_delta", "delta": {"stop_reason": "max_tokens"}},
        {"type": "message_stop"},
    ]
    with pytest.raises(ModelFailure, match="Raise `max_tokens` in the endpoint's file"):
        await asked("messages", sse(*events))


async def test_responses_reads_only_the_last_whole_event() -> None:
    whole = {
        "output": [
            {"type": "reasoning", "summary": [{"text": "think"}]},
            {"type": "message", "content": [{"text": "Hel"}, {"text": "lo"}]},
            {"type": "function_call", "call_id": "c1", "name": "read", "arguments": '{"path":"a"}'},
        ],
        "usage": {"input_tokens": 3, "output_tokens": 4},
    }
    events = [
        {"type": "response.output_text.delta", "delta": "ignored"},
        {"type": "response.completed", "response": whole},
    ]
    replied = await asked("responses", sse(*events))
    assert (replied.words, replied.thought, replied.calls[0].with_) == ("Hello", "think", {"path": "a"})
    with pytest.raises(ModelFailure, match="Raise `max_output_tokens`"):
        await asked("responses", sse({"type": "response.incomplete", "response": {"status": "incomplete"}}))


async def test_an_error_event_wins_over_a_whole_answer() -> None:
    done = {"type": "response.completed", "response": {"output": []}}
    with pytest.raises(ModelFailure, match="stopped in the middle of its answer: overloaded"):
        await asked("responses", sse(done, {"type": "error", "message": "overloaded"}))


async def test_a_status_and_a_body_that_is_not_json() -> None:
    with pytest.raises(ModelFailure, match="answered 503: busy"):
        await asked("messages", "busy", status=503)
    with pytest.raises(ModelFailure, match="not JSON"):
        await asked("responses", "data: {oops\n\n")


async def test_the_key_is_read_when_asked(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.delenv("DRY_MOCK_KEY", raising=False)
    with pytest.raises(ModelFailure, match="environment variable DRY_MOCK_KEY, which is not set"):
        await asked("messages", "")


async def test_a_command_answers_in_words_and_fails_with_its_errors() -> None:
    said = endpoint("command").model_copy(update={"command": "cat >/dev/null; echo ' Hi '"})
    replied = await wire_command.ask(said, Prompt(system="s", messages=[], tools=[], must_call=False))
    assert (replied.words, replied.calls, replied.used) == ("Hi", [], None)
    broken = said.model_copy(update={"command": "echo no key >&2; exit 3"})
    with pytest.raises(ModelFailure, match="`echo no key >&2; exit 3` ended with exit 3: no key"):
        await wire_command.ask(broken, Prompt(system="s", messages=[], tools=[], must_call=False))


def refused(text: str) -> str:
    with pytest.raises(ValueError) as why:
        read_endpoint("m.md", f"x\n\n## endpoint\n{text}\n")
    return str(why.value)


def test_a_model_file_that_breaks_a_rule_says_where() -> None:
    assert (
        refused("- api: telepathy")
        == "m.md: `telepathy` is not an API this app speaks (chat, responses, messages, command)"
    )
    assert refused("- api: messages\n- max_tokens: 5\n- max_tokens: 6").startswith(
        "m.md, line 6: the answer limit is written once"
    )
    assert "`max_output_tokens` is the answer limit of another API; `chat` takes" in refused(
        "- api: chat\n- address: http://x\n- model: m\n- max_output_tokens: 5"
    )
    assert (
        read_endpoint("m.md", "x\n\n## endpoint\n- api: command\n- command: x\n- holds: 1\n").holds == 1
    )  # not compared
