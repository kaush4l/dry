"""Small helpers every way of speaking to the model uses. Pure."""

import json
from typing import Any, TypeGuard


def compact(value: Any) -> str:
    return json.dumps(value, separators=(",", ":"), ensure_ascii=False)


def first(text: str, most: int) -> str:
    """The first `most` characters of the trimmed text."""
    return text.strip()[:most]


def fields(value: Any) -> dict[str, Any]:
    """The value when it is an object, else an empty one: a server's event may hold anything."""
    return value if isinstance(value, dict) else {}


def whole(value: Any) -> TypeGuard[int]:
    return isinstance(value, int) and not isinstance(value, bool)


def call_values(given: Any) -> Any:
    """null or blank text is `{}`; text holding JSON is that JSON; other text stays text; an object is itself."""
    if given is None or (isinstance(given, str) and not given.strip()):
        return {}
    if isinstance(given, str):
        try:
            return json.loads(given)
        except json.JSONDecodeError:
            return given
    return given
