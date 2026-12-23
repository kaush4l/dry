"""The words of OpenAI Responses (CONTRACT section 16.4): the request, and the last event read for the answer."""

from typing import Any

from .domain import Call, Growing, Prompt, Replied, Used
from .engine_files import Endpoint
from .errors import UNFINISHED, ModelFailure, cut_off
from .mcp import from_wire, to_wire
from .prompts import apart
from .values import call_values, compact, fields, whole

PATH = "/responses"


def headers(key: str | None) -> dict[str, str]:
    return {"authorization": f"Bearer {key}"} if key else {}


def request_body(endpoint: Endpoint, prompt: Prompt) -> dict[str, Any]:
    messages, artifacts = apart(prompt)
    items: list[dict[str, Any]] = []
    for message in messages:
        if message.role == "user":
            items.append({"role": "user", "content": message.content})
        elif message.role == "tool":
            items.append({"type": "function_call_output", "call_id": message.call_id, "output": message.content})
        else:
            if message.content:
                items.append({"role": "assistant", "content": message.content})
            for call in message.calls:
                items.append(
                    {
                        "type": "function_call",
                        "call_id": call.id,
                        "name": to_wire(call.name),
                        "arguments": compact(call.with_),
                    }
                )
    if artifacts:
        items.append({"role": "user", "content": artifacts})  # always apart, as the last item
    body: dict[str, Any] = {
        "model": endpoint.model,
        "instructions": prompt.system,
        "input": items,
        "store": False,
        "stream": True,
        "include": ["reasoning.encrypted_content"],
        endpoint.limit_key: endpoint.limit,
    }
    if prompt.tools:
        body["tools"] = [
            {"type": "function", "name": to_wire(card.name), "description": card.about, "parameters": card.takes}
            for card in prompt.tools
        ]
        if prompt.must_call:
            body["tool_choice"] = "required"
    return body


def texts(parts: Any, key: str) -> str:
    return "".join(text for part in parts or [] if isinstance(text := fields(part).get(key), str))


class Reader:
    """Only the newest `response.completed` or `response.incomplete` is the answer. The deltas before it are to watch."""

    def __init__(self) -> None:
        self.last: dict[str, Any] | None = None
        self.words, self.thought = "", ""
        self.call_names: list[str] = []

    def add(self, event: dict[str, Any]) -> bool:
        """Take one event; True when it carried something to show."""
        kind, delta = event.get("type"), event.get("delta")
        name = fields(event.get("item")).get("name")
        if kind in ("response.completed", "response.incomplete"):
            self.last = fields(event.get("response"))
        elif kind == "response.output_text.delta" and isinstance(delta, str) and delta:
            self.words += delta
            return True
        elif kind == "response.reasoning_summary_text.delta" and isinstance(delta, str) and delta:
            self.thought += delta
            return True
        elif kind == "response.output_item.added" and isinstance(name, str) and name:
            self.call_names.append(from_wire(name))
            return True
        return False

    def growing(self) -> Growing:
        return Growing(words=self.words, thought=self.thought, calls=self.call_names)

    def replied(self, done: bool) -> Replied:
        if self.last is None:
            raise ModelFailure(UNFINISHED)
        if self.last.get("status") == "incomplete":
            raise cut_off("`max_output_tokens`")
        words, thought, calls = "", "", []
        for item in self.last.get("output") or []:
            item = fields(item)
            match item.get("type"):
                case "message":
                    words += texts(item.get("content"), "text")
                case "reasoning":
                    thought += texts(item.get("summary"), "text")
                case "function_call":
                    calls.append(
                        Call(
                            id=str(item.get("call_id")),
                            name=from_wire(str(item.get("name"))),
                            with_=call_values(item.get("arguments")),
                        )
                    )
        usage = fields(self.last.get("usage"))
        read, wrote = usage.get("input_tokens"), usage.get("output_tokens")
        used = Used(read=read, wrote=wrote) if whole(read) and whole(wrote) else None
        return Replied(kind="replied", words=words, thought=thought, calls=calls, used=used)
