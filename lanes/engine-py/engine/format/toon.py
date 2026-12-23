"""format/toon.rs: each key on a line of its own, no colon, its values in brackets.

    think ["17 given, so step down once"]
    act [count_down "17"]

A comma outside quotes and outside ( ) separates values. A value with quotes only inside it is kept whole.
"""

import re

from engine.error import ParseError
from engine.format import Format, Values, key_lines


class Toon(Format):
    def instructions(self, keys: dict[str, str]) -> str:
        like = "\n".join(f"{key} []" for key in keys)
        return (
            "Answer with every key, in this order, each on a line of its own, "
            "written key [] with its values inside the brackets, separated by commas. "
            "A value that holds a comma goes in quotes. One value or many. Nothing else. The keys:\n"
            f"{key_lines(keys)}\nLike this:\n{like}"
        )

    def parse(self, keys: list[str], words: str) -> Values:
        values: Values = {}
        for key in keys:
            found = re.search(rf"^[ \t]*{re.escape(key)}[ \t]*\[", words, re.MULTILINE)
            if not found:
                raise ParseError(f"missing key: {key} []")
            values[key] = split_list(words, found.end())
        return values

    def write(self, values: Values) -> str:
        return "\n".join(f"{key} [{', '.join(quote(v) for v in vs)}]" for key, vs in values.items())


def split_list(text: str, at: int) -> list[str]:
    """The values from just after a '[' to its ']'. A comma inside quotes or inside ( ) does not split,
    so a call like reply(16, then 15) stays one value."""
    items, item, quoted, depth = [], "", False, 0
    for ch in text[at:]:
        if ch == '"':
            quoted = not quoted
        elif quoted:
            pass
        elif ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
        elif ch == "," and depth == 0:
            items.append(item)
            item = ""
            continue
        elif ch == "]" and depth == 0:
            items.append(item)
            return [unquote(x) for x in items if x.strip()]
        item += ch
    raise ParseError("a [ is never closed with ]")


def unquote(value: str) -> str:
    """'"17, then 16"' → '17, then 16'. A value with quotes only inside it is kept as it is."""
    value = value.strip()
    if len(value) >= 2 and value[0] == value[-1] == '"' and '"' not in value[1:-1]:
        return value[1:-1]
    return value


def quote(value: str) -> str:
    """Quotes around a value only when it would not read back as one value without them."""
    return value if split_list(value + "]", 0) == [value] else f'"{value}"'
