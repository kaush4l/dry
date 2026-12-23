"""read/markdown.rs: one .md file per record, {root}/{folder}/{name}.md.

Optional metadata between the first two --- lines, one 'key: value' a line.
The text after it, or the whole file when there is no metadata, goes to the record's body field.
"""

from pathlib import Path

from engine.error import FileError
from engine.read import Places, Raw, Reader
from engine.record import Record


class MarkdownReader(Reader):
    def __init__(self, root: Path):
        self.root = root

    def raw(self, kind: type[Record], name: str) -> tuple[Raw, Places]:
        path = self.root / kind.folder / f"{name}.md"
        if not path.exists():
            raise FileError(f"{kind.folder}/{name}.md", "no such file")
        lines = path.read_text().splitlines()
        raw: Raw = {"name": name}
        line_of: dict[str, int] = {}
        start = 0
        if lines and lines[0].strip() == "---":
            end = next((n for n in range(1, len(lines)) if lines[n].strip() == "---"), None)
            if end is None:
                raise FileError(path.name, "the metadata is never closed with ---")
            for n in range(1, end):
                if not lines[n].strip():
                    continue
                key, colon, value = lines[n].partition(":")
                if not colon:
                    raise FileError(f"{path.name}:{n + 1}", f"expected 'key: value', found {lines[n]!r}")
                raw[key.strip()] = value.strip()
                line_of[key.strip()] = n + 1
            start = end + 1
        if kind.body:
            raw[kind.body] = "\n".join(lines[start:]).strip()
            line_of[kind.body] = start + 1
        return raw, lambda key: f"{path.name}:{line_of.get(key, 1)}"
