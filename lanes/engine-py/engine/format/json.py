"""format/json.rs: one JSON object, every key an array. The first object in the words counts."""

import json

from engine.error import ParseError
from engine.format import Format, Values, key_lines


class Json(Format):
    def instructions(self, keys: dict[str, str]) -> str:
        like = ", ".join(f'"{key}": ["..."]' for key in keys)
        return (
            "Answer with one JSON object and nothing else. "
            "Every key holds a list of values, also when there is one. Its keys, in this order:\n"
            f"{key_lines(keys)}\nLike this:\n{{{like}}}"
        )

    def parse(self, keys: list[str], words: str) -> Values:
        start = words.find("{")
        if start < 0:
            raise ParseError("no JSON object found")
        try:
            data, _ = json.JSONDecoder().raw_decode(words[start:])
        except json.JSONDecodeError as e:
            raise ParseError(f"not valid JSON: {e.msg}") from None
        missing = [key for key in keys if key not in data]
        if missing:
            raise ParseError(f"missing keys: {', '.join(missing)}")
        return {key: data[key] for key in keys}

    def write(self, values: Values) -> str:
        return json.dumps(values, ensure_ascii=False)
