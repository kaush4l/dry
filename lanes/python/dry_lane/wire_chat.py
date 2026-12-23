"""The words of OpenAI chat completions (CONTRACT section 16.2): the request, and the stream put together."""

from typing import Any

from .domain import Call, Growing, Message, Prompt, Replied, Used
from .engine_files import Endpoint
from .errors import UNFINISHED, ModelFailure, cut_off
from .mcp import from_wire, to_wire
from .values import call_values, compact, fields, whole

PATH = "/chat/completions"


def headers(key: str | None) -> dict[str, str]:
    return {"authorization": f"Bearer {key}"} if key else {}


def wire_message(message: Message) -> dict[str, Any]:
    if message.role == "tool":
        return {"role": "tool", "tool_call_id": message.call_id, "content": message.content}
    wire: dict[str, Any] = {"role": message.role, "content": message.content}
    if message.calls:
        wire["tool_calls"] = [
            {
                "id": call.id,
                "type": "function",
                "function": {"name": to_wire(call.name), "arguments": compact(call.with_)},
            }
            for call in message.calls
        ]
    return wire


def request_body(endpoint: Endpoint, prompt: Prompt) -> dict[str, Any]:
    messages = [{"role": "system", "content": prompt.system}, *map(wire_message, prompt.messages)]
    body: dict[str, Any] = {"model": endpoint.model, "messages": messages, "stream": True}
    body[endpoint.limit_key] = endpoint.limit
    body["stream_options"] = {"include_usage": True}  # a streamed answer counts its tokens only when asked
    if prompt.tools:
        body["tools"] = [
            {
                "type": "function",
                "function": {"name": to_wire(card.name), "description": card.about, "parameters": card.takes},
            }
            for card in prompt.tools
        ]
        if prompt.must_call:
            body["tool_choice"] = "required"
    return body


class Reader:
    """The events of one answer, put together. Calls are joined by their `index`."""

    def __init__(self) -> None:
        self.words = ""
        self.thought = ""
        self.calls: list[dict[str, Any]] = []
        self.finish: str | None = None
        self.used: Used | None = None

    def add(self, event: dict[str, Any]) -> bool:
        """Take one event; True when it carried something to show."""
        usage = fields(event.get("usage"))
        if whole(usage.get("prompt_tokens")) and whole(usage.get("completion_tokens")):
            self.used = Used(read=usage["prompt_tokens"], wrote=usage["completion_tokens"])
        choices = event.get("choices")
        if not isinstance(choices, list) or not choices:
            return False
        choice = fields(choices[0])
        delta = fields(choice.get("delta"))
        content, thought = delta.get("content"), delta.get("reasoning_content")
        self.words += content if isinstance(content, str) else ""
        self.thought += thought if isinstance(thought, str) else ""
        parts = delta.get("tool_calls") or []
        for part in parts:
            self.add_call_part(fields(part))
        if isinstance(choice.get("finish_reason"), str):
            self.finish = choice["finish_reason"]
        return bool(content or thought or parts)

    def add_call_part(self, part: dict[str, Any]) -> None:
        index, named = part.get("index"), bool(part.get("id"))
        at = next((i for i, call in enumerate(self.calls) if index is not None and call["index"] == index), None)
        if at is None and index is None and self.calls and not named:
            at = len(self.calls) - 1
        if at is None:
            self.calls.append({"index": index, "id": "", "name": "", "arguments": ""})
            at = len(self.calls) - 1
        call, function = self.calls[at], fields(part.get("function"))
        call["id"] = part["id"] if named else call["id"]
        call["name"] += function.get("name") or ""
        more = function.get("arguments")
        call["arguments"] = more if isinstance(more, dict) else str(call["arguments"]) + (more or "")

    def growing(self) -> Growing:
        return Growing(words=self.words, thought=self.thought, calls=[from_wire(call["name"]) for call in self.calls])

    def replied(self, done: bool) -> Replied:
        """The answer; `done` is a `[DONE]` that came, which today's lanes take as an end when no `finish_reason` did."""
        if self.finish == "length":
            raise cut_off("`max_tokens` or `max_completion_tokens`")
        if self.finish is None and not done:
            raise ModelFailure(UNFINISHED)
        calls = [
            Call(id=call["id"], name=from_wire(call["name"]), with_=call_values(call["arguments"]))
            for call in self.calls
        ]
        return Replied(kind="replied", words=self.words, thought=self.thought, calls=calls, used=self.used)
