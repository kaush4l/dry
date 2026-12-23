"""The tools (CONTRACT section 9). File tools are plain functions; `run-command` starts a process.

A tool never raises to the host: what goes wrong comes back as a failed result the model reads.
"""

import asyncio
import os
import signal
from collections.abc import Callable
from typing import Any

from .artifacts import ABOUT, check, file_of, is_name
from .domain import Call, CameBackHeard
from .folder import Failed, Folder, lines_of

MOST_BACK = 48 * 1024
MOST_OUTPUT = 48752  # a command's output keeps its last bytes; the rest of the 48 KiB is the notice
PASSED_ON = ("PATH", "HOME", "USER", "LANG", "TERM", "TMPDIR")
type Values = dict[str, Any]


def cut_to_most(words: str) -> str:
    """A result over 48 KiB is cut between characters, and says so."""
    raw = words.encode("utf-8")
    if len(raw) <= MOST_BACK:
        return words
    shown = raw[:MOST_BACK].decode("utf-8", errors="ignore")  # drops a character cut in half
    return f"{shown}\n[cut here: {len(raw)} bytes in all, the first {len(shown.encode('utf-8'))} shown]"


def _text(values: Values, name: str) -> str:
    value = values.get(name)
    return value if isinstance(value, str) else ""


def _number(values: Values, name: str) -> int | None:
    """A whole number given as a number or as text."""
    value = values.get(name)
    if isinstance(value, int) and not isinstance(value, bool) and value >= 0:
        return value
    if isinstance(value, str) and value.strip().isascii() and value.strip().isdigit():
        return int(value.strip())
    return None


# ---------------------------------------------------------------- file tools


def read(values: Values, folder: Folder) -> str:
    path = _text(values, "path")
    names = folder.names(path)
    if names is not None:
        return "\n".join(names) if names else "The folder is empty."
    lines = lines_of(folder.read(path))
    first, many = _number(values, "from"), _number(values, "lines")
    start = max(1, 1 if first is None else first)
    count = max(1, len(lines) + 1 if many is None else many)
    shown = [f"{index:>4}  {line}" for index, line in enumerate(lines, start=1) if start <= index < start + count]
    return "\n".join(shown) if shown else f"{path} has {len(lines)} lines; none from line {start}."


def write(values: Values, folder: Folder) -> str:
    path, text = _text(values, "path"), _text(values, "text")
    folder.write(path, text)
    return f"Wrote {path}: {len(lines_of(text))} lines."


def edit(values: Values, folder: Folder) -> str:
    path, old, new = _text(values, "path"), _text(values, "old"), _text(values, "new")
    if not old:
        raise Failed("edit: `old` is empty. Give the text to replace.")
    file = folder.read(path)
    times = file.count(old)
    if times == 0:
        raise Failed(f"edit: `old` is not in {path}. Read the file and copy the text exactly, spaces included.")
    if times > 1:
        raise Failed(f"edit: `old` is in {path} {times} times. Give more of the text around it, so it is there once.")
    folder.write(path, file.replace(old, new, 1))
    return f"Edited {path}."


def list_files(values: Values, folder: Folder) -> str:
    try:
        names = folder.list_folder(_text(values, "path"))
    except Failed as why:
        raise Failed(f"list-files: {why}") from None
    return "\n".join(names) if names else "(empty)"


def artifact(values: Values, folder: Folder) -> str:
    name, text = _text(values, "name").strip(), _text(values, "text")
    if not is_name(name):
        raise Failed(
            f"artifact: `{name}` cannot be an artifact's name. A name is lower-case letters, digits and dashes: plan, to-do."
        )
    file = file_of(name)
    if not text.strip():
        try:
            there = bool(folder.read(file).strip())
        except Failed:
            there = False
        if not there:
            raise Failed(f"artifact: there is no artifact named {name} to remove. To make one, give its text.")
        folder.write(file, "")
        return f"Removed the artifact {name}."
    kind = check(text)
    folder.write(file, text)
    if kind is None:
        return f"Saved the artifact {name} ({len(text.rstrip())} characters)."
    return f"Saved the artifact {name}. It shows {ABOUT[kind]}."


FILE_TOOLS: dict[str, Callable[[Values, Folder], str]] = {
    "read": read,
    "write": write,
    "edit": edit,
    "list-files": list_files,
    "artifact": artifact,
}

# ---------------------------------------------------------------- run-command


async def run_command(command: str, folder: Folder) -> tuple[str, bool]:
    """`sh -c` in the work folder: no input, a scrubbed environment, its own process group.

    The group is killed whole when the person stops the run (the task is cancelled), and when
    the command ends, so nothing it started outlives it. Output and errors come in one stream.
    """
    process = await asyncio.create_subprocess_exec(
        "sh",
        "-c",
        command,
        cwd=folder.top,
        env={name: os.environ[name] for name in PASSED_ON if name in os.environ},
        start_new_session=True,
        stdin=asyncio.subprocess.DEVNULL,
        stdout=asyncio.subprocess.PIPE,
        stderr=asyncio.subprocess.STDOUT,
    )
    kept = bytearray()
    total = 0
    try:
        assert process.stdout is not None
        while chunk := await process.stdout.read(65536):
            total += len(chunk)
            kept += chunk
            del kept[:-MOST_OUTPUT]
        code = await process.wait()
    finally:
        kill_group(process.pid)
    if total > MOST_OUTPUT:
        while kept and kept[0] & 0b11000000 == 0b10000000:
            del kept[0]  # a character cut in two at the start is left out
    shown = kept.decode("utf-8", errors="replace")
    if total > MOST_OUTPUT:
        shown = f"[cut here: {total} bytes in all, the last {len(kept)} shown]\n{shown}"
    if shown and not shown.endswith("\n"):
        shown += "\n"
    return shown + (f"[exit {code}]" if code >= 0 else "[stopped by a signal]"), code != 0


def kill_group(pid: int) -> None:
    try:
        os.killpg(pid, signal.SIGKILL)
    except ProcessLookupError, PermissionError:
        pass


# ---------------------------------------------------------------- the one door


async def do(call: Call, folder: Folder) -> CameBackHeard:
    """Do a call the engine accepted (its values are an object). Only blocking work leaves the loop's thread."""
    values: Values = call.with_
    try:
        if call.name == "run-command":
            command = _text(values, "command")
            if not command.strip():
                raise Failed("run-command: give the command to run.")
            words, failed = await run_command(command, folder)
        else:
            words, failed = await asyncio.to_thread(FILE_TOOLS[call.name], values, folder), False
    except Failed as why:
        words, failed = str(why), True
    return CameBackHeard(kind="came_back", words=cut_to_most(words), failed=failed)
