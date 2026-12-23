"""Artifacts (CONTRACT section 8): named texts in `artifacts/<name>.md`, shown to the model at every ask.

Nothing here is written into the run. `gather` reads the folder, `laid_out` makes the text.
"""

import re
from datetime import datetime
from typing import Literal

from pydantic import BaseModel, ConfigDict

from .folder import Failed, Folder, path_parts

FOLDER = "artifacts"
LEAD = "Your artifacts now:"
MOST_OF_ONE = 4000
MOST_OF_ALL = 16000
WEEKDAYS = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"]
ABOUT = {"file": "these files as they are now", "clock": "the date and time now"}
KINDS = "clock, file"

type Kind = Literal["file", "clock"]


class Artifact(BaseModel):
    model_config = ConfigDict(frozen=True)
    name: str
    kind: Kind | None  # None: a plain text
    body: str


def is_name(name: str) -> bool:
    """Lower-case letters and digits, starting with a letter, words joined by single dashes."""
    return re.fullmatch(r"[a-z][a-z0-9]*(-[a-z0-9]+)*", name) is not None


def file_of(name: str) -> str:
    return f"{FOLDER}/{name}.md"


def written(text: str) -> tuple[str | None, str]:
    """The word after a first line `kind:` (None: a plain text), and the lines under it."""
    first, _, under = text.partition("\n")
    stripped = first.strip()
    return (stripped[len("kind:") :].strip() if stripped.startswith("kind:") else None), under


def paths_of(under: str) -> list[str]:
    """The `path: <file>` lines under `kind: file`. A line that is not one is a Failed."""
    paths: list[str] = []
    for line in (line.strip() for line in under.splitlines()):
        if line and not line.startswith("path:"):
            raise Failed(f"`{line}` is not `path: <file>`.")
        if line:
            paths.append(line[len("path:") :].strip())
    return paths


def check(text: str) -> Kind | None:
    """For the `artifact` tool: the kind the text is, or why it may not be saved."""
    word, under = written(text)
    if word is None:
        return None
    if word not in ("file", "clock"):
        raise Failed(
            f"artifact: `{word}` is not a kind of artifact. The kinds are: {KINDS}. For a plain text, leave the `kind:` line out."
        )
    if word == "clock":
        if under.strip():
            raise Failed(
                "artifact: a clock artifact is only the line `kind: clock`; what it shows is made anew each time."
            )
        return "clock"
    try:
        paths = paths_of(under)
    except Failed as why:
        raise Failed(
            f"artifact: {why} A file artifact is `kind: file`, then a line `path: <file>` for each file."
        ) from None
    if not paths:
        raise Failed("artifact: a file artifact names its files: after `kind: file`, a line `path: <file>` for each.")
    for path in paths:
        path_parts(path)  # a path that leads out of the folder is refused here, with its own sentence
    return "file"


# ---------------------------------------------------------------- gathering


def clock_text(now: datetime) -> str:
    """`2026-12-17 Thursday 14:05 UTC+05:30`; `UTC` alone at offset 0."""
    offset = now.utcoffset()
    seconds = int(offset.total_seconds()) if offset else 0
    zone = ""
    if seconds:
        sign, away = ("-" if seconds < 0 else "+"), abs(seconds)
        zone = f"{sign}{away // 3600:02}:{away % 3600 // 60:02}"
    return f"{now:%Y-%m-%d} {WEEKDAYS[now.weekday()]} {now:%H:%M} UTC{zone}"


def _files_now(under: str, folder: Folder) -> str:
    try:
        paths = paths_of(under)
    except Failed as why:
        return str(why)
    if not paths:
        return "It names no file: after `kind: file`, a line `path: <file>` for each."
    shown: list[str] = []
    for path in paths:
        try:
            text = folder.read(path)
        except Failed as why:
            text = str(why)
        shown.append(f"#### {path}\n{text.rstrip()}")
    return "\n\n".join(shown)


def gather(folder: Folder, now: datetime) -> list[Artifact]:
    """The artifacts as they are now: plain ones by name, then `file` ones, then `clock` ones."""
    found: list[Artifact] = []
    for file in folder.names(FOLDER) or []:
        name = file.removesuffix(".md")
        if name == file or not is_name(name):
            continue
        try:
            text = folder.read(file_of(name))
        except Failed as why:
            text = str(why)  # one that cannot be read is still shown, with why
        if not text.strip():
            continue
        word, under = written(text)
        if word == "clock":
            found.append(Artifact(name=name, kind="clock", body=clock_text(now)))
        elif word == "file":
            found.append(Artifact(name=name, kind="file", body=_files_now(under, folder)))
        else:
            found.append(Artifact(name=name, kind=None, body=text.rstrip()))
    order = {None: 0, "file": 1, "clock": 2}
    return sorted(found, key=lambda one: (order[one.kind], one.name))


# ---------------------------------------------------------------- laying out


def laid_out(artifacts: list[Artifact]) -> str:
    """The text the model reads: at most 4000 characters of one, 16000 together (the clock always)."""
    left = MOST_OF_ALL
    parts: list[str] = []
    for artifact in artifacts:
        size = len(artifact.body)
        room = size if artifact.kind == "clock" else min(left, MOST_OF_ONE)
        left = max(0, left - min(size, room))
        parts.append(_one(artifact, size, room))
    return "\n\n".join(parts)


def _one(artifact: Artifact, size: int, room: int) -> str:
    name = artifact.name
    heading = f"### {name} ({size} characters)" if artifact.kind is None else f"### {name} — {ABOUT[artifact.kind]}"
    read = f'read: {{"path": "{file_of(name)}"}}'
    if room == 0 and size > 0:
        tail = f'read: {{"path": "{file_of(name)}"}} for it.' if artifact.kind is None else ""
        return f"{heading}\n\nNot shown (the artifacts are long)" + (f"; {tail}" if tail else ".")
    if size <= room:
        return f"{heading}\n\n{artifact.body}"
    cut = f"… cut: {room} of {size} characters shown"
    shown = artifact.body[:room].rstrip()
    ending = {None: f"; {read} for all of it.", "file": "; read the file itself for all of it.", "clock": "."}[
        artifact.kind
    ]
    return f"{heading}\n\n{shown}\n{cut}{ending}"
