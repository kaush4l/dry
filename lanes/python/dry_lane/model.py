"""Asking the model (CONTRACT sections 10 and 16), the part every API shares.

`chat`, `messages` and `responses` are the same conversation of server-sent events; each `wire_*.py` says only what
differs: the path, the headers, the request body and how its events add up to an answer. `command` is a program
(`wire_command.py`). No retries anywhere. Every failure is a `ModelFailure` whose message is the sentence the person reads.
"""

import json
import os
import time
from collections.abc import AsyncIterator, Callable
from typing import Any, NamedTuple
from urllib.parse import urlparse

import httpx
from opentelemetry import propagate

from . import wire_chat, wire_command, wire_messages, wire_responses
from .domain import Growing, Prompt, Replied
from .engine_files import Endpoint
from .errors import ModelFailure
from .values import compact, fields, first

WIRES = {"chat": wire_chat, "messages": wire_messages, "responses": wire_responses}
MOST_BYTES = 64 * 1024 * 1024
THIS_MACHINE = ("localhost", "127.0.0.1", "::1")


class Asked(NamedTuple):
    replied: Replied
    first_piece_ms: int | None


def read_key(endpoint: Endpoint) -> str | None:
    """The key, read from the environment each time a request is sent. An empty one is no key."""
    name = endpoint.key_variable
    if name is None:
        return None
    key = os.environ.get(name)
    if key is None:
        raise ModelFailure(f"The model's key is read from the environment variable {name}, which is not set.")
    if key and not (endpoint.address.startswith("https://") or urlparse(endpoint.address).hostname in THIS_MACHINE):
        raise ModelFailure(f"{endpoint.address}: a key is only sent over https://, or to this machine.")
    return key or None


async def event_data(response: httpx.Response, address: str) -> AsyncIterator[str]:
    """The `data` of each server-sent event: lines `field: value`, a blank line ends an event, `:` starts a comment."""
    data: list[str] = []
    async for line in response.aiter_lines():
        if response.num_bytes_downloaded > MOST_BYTES:
            raise ModelFailure(
                f"The model server at {address} sent more than 64 MB without ending its reply, so the call was cut off."
            )
        if line == "" and data:
            yield "\n".join(data)
            data = []
        elif line and not line.startswith(":"):
            field, _, value = line.partition(":")
            if field == "data":
                data.append(value.removeprefix(" "))
    if data:  # a stream that ends without its last blank line
        yield "\n".join(data)


def error_text(event: dict[str, Any]) -> str | None:
    """The words of an event that is an error, wherever a server put them."""
    error, response = event.get("error"), fields(event.get("response"))
    inside = response.get("error")
    candidates = [
        fields(error).get("message") if isinstance(error, dict) else error,
        fields(inside).get("message") if isinstance(inside, dict) else None,
        event.get("message") if event.get("type") == "error" else None,
    ]
    return next((text for text in candidates if isinstance(text, str)), None)


async def ask(
    client: httpx.AsyncClient, endpoint: Endpoint, prompt: Prompt, on_growing: Callable[[Growing], None]
) -> Asked:
    """Ask once. `on_growing` is told the answer so far at every piece."""
    if endpoint.api == "command":
        return Asked(await wire_command.ask(endpoint, prompt), None)
    wire = WIRES[endpoint.api]
    key = read_key(endpoint)
    headers = {"content-type": "application/json", **wire.headers(key)}
    propagate.inject(headers)  # `traceparent`: the model server joins the trace
    started, first_piece = time.monotonic(), None
    reader, events, done, not_json = wire.Reader(), [], False, False
    try:
        async with client.stream(
            "POST", endpoint.address + wire.PATH, json=wire.request_body(endpoint, prompt), headers=headers
        ) as response:
            if not 200 <= response.status_code < 300:
                body = (await response.aread()).decode("utf-8", errors="replace")
                raise ModelFailure(f"The model server answered {response.status_code}: {first(hide(body, key), 400)}")
            async for data in event_data(response, endpoint.address):
                data = hide(data, key).strip()
                if data == "[DONE]":
                    done = True
                    continue
                try:
                    event = json.loads(data)
                except json.JSONDecodeError:
                    event = None
                if not isinstance(event, dict):
                    not_json = True  # told after the reply has ended, with the other failures in their order
                    continue
                events.append(event)
                if reader.add(event):
                    first_piece = first_piece if first_piece is not None else round((time.monotonic() - started) * 1000)
                    on_growing(reader.growing())
    except httpx.HTTPError as why:
        raise ModelFailure(f"The model's server could not be reached. {why!r}") from None
    if not_json:
        raise ModelFailure("The model's server sent something that is not JSON.")
    for event in events:
        if (why := error_text(event)) is not None:
            raise ModelFailure(f"The model server stopped in the middle of its answer: {why}")
    replied = reader.replied(done)  # unfinished, cut off
    shown = replied.words + replied.thought + "".join(compact(call.with_) for call in replied.calls)
    if key and key in shown:  # the key was cut over two pieces, so it was not hidden as it came
        raise ModelFailure("The model server's answer repeats the key, so it was not kept.")
    return Asked(replied, first_piece)


def hide(text: str, key: str | None) -> str:
    """Where the reply repeats the key whole, it reads `[the key]`."""
    return text.replace(key, "[the key]") if key else text
