"""The words of Anthropic Messages (CONTRACT section 16.3): the request, and the stream put together."""

from typing import Any

from .domain import Call, Growing, Message, Prompt, Replied, Used
from .engine_files import Endpoint
from .errors import UNFINISHED, ModelFailure, cut_off
from .mcp import from_wire, to_wire
from .prompts import FAILED, apart
from .values import call_values, fields, whole

PATH = "/messages"


def headers(key: str | None) -> dict[str, str]:
    return {"anthropic-version": "2023-06-01", **({"x-api-key": key} if key else {})}


def wire_messages(messages: list[Message], artifacts: str) -> list[dict[str, Any]]:
    """Messages take turns. What the user's side says (words, tool results, the artifacts) gathers into one message."""
    wire: list[dict[str, Any]] = []
    user: list[dict[str, Any]] = []
    for message in messages:
        if message.role == "user":
            user.append({"type": "text", "text": message.content})
        elif message.role == "tool":
            failed = message.content.startswith(FAILED)
            text = message.content.removeprefix(FAILED) if failed else message.content
            user.append({"type": "tool_result", "tool_use_id": message.call_id, "content": text, "is_error": failed})
        else:
            if user:
                wire.append({"role": "user", "content": user})
                user = []
            blocks: list[dict[str, Any]] = [{"type": "text", "text": message.content}] if message.content else []
            for call in message.calls:
                values = call.with_ if isinstance(call.with_, dict) else {}
                blocks.append({"type": "tool_use", "id": call.id, "name": to_wire(call.name), "input": values})
            wire.append({"role": "assistant", "content": blocks})
    if artifacts:
        user.append({"type": "text", "text": artifacts})
    if user:
        wire.append({"role": "user", "content": user})
    return wire


def request_body(endpoint: Endpoint, prompt: Prompt) -> dict[str, Any]:
    messages, artifacts = apart(prompt)
    body: dict[str, Any] = {
        "model": endpoint.model,
        "system": prompt.system,
        "messages": wire_messages(messages, artifacts),
        "stream": True,
        endpoint.limit_key: endpoint.limit,
    }
    if prompt.tools:
        body["tools"] = [
            {"name": to_wire(card.name), "description": card.about, "input_schema": card.takes} for card in prompt.tools
        ]
        if prompt.must_call:
            body["tool_choice"] = {"type": "any"}
    return body


class Reader:
    """The events of one answer. Blocks come one after another; a delta always adds to the newest."""

    def __init__(self) -> None:
        self.blocks: list[dict[str, Any]] = []  # type, id, name and what has been added: text, thinking, json
        self.usage: dict[str, Any] = {}
        self.started = self.stopped = self.stranded = False  # stranded: a delta came before any block
        self.stop_reason: Any = None

    def add(self, event: dict[str, Any]) -> bool:
        """Take one event; True when it carried something to show."""
        delta = fields(event.get("delta"))
        match event.get("type"):
            case "message_start":
                self.started = True
                self.usage = dict(fields(fields(event.get("message")).get("usage")))
            case "content_block_start":
                block = {**fields(event.get("content_block")), "text": "", "thinking": "", "json": ""}
                self.blocks.append(block)
                return block.get("type") == "tool_use" and bool(block.get("name"))
            case "content_block_delta":
                if not self.blocks:
                    self.stranded = True
                    return False
                return self.add_to(self.blocks[-1], delta)
            case "message_delta":
                self.stop_reason = delta.get("stop_reason")
                self.usage.update(fields(event.get("usage")))
            case "message_stop":
                self.stopped = True
        return False

    def add_to(self, block: dict[str, Any], delta: dict[str, Any]) -> bool:
        """Add a delta to a block; True when it is words or thought to show."""
        match delta.get("type"):
            case "text_delta":
                field, piece = "text", delta.get("text")
            case "thinking_delta":
                field, piece = "thinking", delta.get("thinking")
            case "input_json_delta":
                field, piece = "json", delta.get("partial_json")
            case _:  # a signature, or anything else
                return False
        if not isinstance(piece, str):
            return False
        block[field] += piece
        return field != "json" and bool(piece)

    def growing(self) -> Growing:
        return Growing(words=self.joined("text"), thought=self.joined("thinking"), calls=self.call_names())

    def joined(self, kind: str) -> str:
        return "".join(block[kind] for block in self.blocks if block.get("type") == kind)

    def call_names(self) -> list[str]:
        return [from_wire(str(block.get("name"))) for block in self.blocks if block.get("type") == "tool_use"]

    def replied(self, done: bool) -> Replied:
        if not (self.started and self.stopped) or self.stranded:
            raise ModelFailure(UNFINISHED)
        if self.stop_reason == "max_tokens":
            raise cut_off("`max_tokens`")
        calls = [
            Call(id=str(block.get("id")), name=from_wire(str(block.get("name"))), with_=call_values(block["json"]))
            for block in self.blocks
            if block.get("type") == "tool_use"
        ]
        return Replied(
            kind="replied", words=self.joined("text"), thought=self.joined("thinking"), calls=calls, used=self.used()
        )

    def used(self) -> Used | None:
        read, wrote = self.usage.get("input_tokens"), self.usage.get("output_tokens")
        if not (whole(read) and whole(wrote)):
            return None
        cached = [self.usage.get(name) for name in ("cache_read_input_tokens", "cache_creation_input_tokens")]
        return Used(read=read + sum(count for count in cached if whole(count)), wrote=wrote)
