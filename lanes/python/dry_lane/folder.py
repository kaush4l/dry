"""The work folder: every path is checked, links followed, before anything is touched.

Errors are `Failed` with the sentence the model reads (CONTRACT section 9).
"""

import os
import stat
from pathlib import Path

MOST_FILE = 1024 * 1024  # `/files` shows text files up to this size


class Failed(Exception):
    """A tool could not do it; the message is what comes back, failed."""


def lines_of(text: str) -> list[str]:
    """Lines as Rust's `lines()` counts them: a last line break starts no new line; `\\r\\n` is one break."""
    parts = text.split("\n")
    if parts and parts[-1] == "":
        parts.pop()
    return [part.removesuffix("\r") for part in parts]


def path_parts(path: str) -> list[str]:
    """The names in a path, or why it may not be used. Looks at the text only."""
    is_drive = (
        len(path) >= 2 and path[0].isascii() and path[0].isalpha() and path[1] == ":" and path[2:3] in ("", "/", "\\")
    )
    if path.startswith(("/", "\\")) or is_drive:
        raise Failed(f"{path}: give a path inside the folder, such as notes.txt, not one from the top of the disk.")
    parts = [part for part in path.replace("\\", "/").split("/") if part not in ("", ".")]
    if "\0" in path:
        raise Failed(f"{path}: that is not a name a file can have.")
    if ".." in parts:
        raise Failed(f"{path}: `..` leads out of the folder.")
    return parts


class Folder:
    def __init__(self, top: Path) -> None:
        top.mkdir(parents=True, exist_ok=True)
        self.top = top.resolve()

    def place(self, path: str) -> Path:
        """Where a path really is. The deepest part that exists is looked up with links followed."""
        place = self.top.joinpath(*path_parts(path))
        real = Path(os.path.realpath(place))  # follows links; a part that is not there stays as written
        if real != self.top and self.top not in real.parents:
            raise Failed(f"{path}: a link leads out of the folder.")
        return place

    def names(self, path: str) -> list[str] | None:
        """The names in a folder, sorted, a folder's ending in `/`. None: not a folder (or refused)."""
        try:
            place = self.place(path)
        except Failed:
            return None  # the read that follows says why
        if not place.is_dir():
            return None
        return sorted(f"{entry.name}/" if entry.is_dir() else entry.name for entry in place.iterdir())

    def read(self, path: str) -> str:
        place = self.place(path)
        if place.is_dir():
            raise Failed(f"{path} is a folder.")
        try:
            if not stat.S_ISREG(place.stat().st_mode):  # a pipe or a socket is never opened: it would wait for ever
                raise Failed(f"{path} is not a text file.")
            return place.read_bytes().decode("utf-8")
        except FileNotFoundError:
            raise Failed(f"{path}: no such file.") from None
        except UnicodeDecodeError:
            raise Failed(f"{path} is not a text file.") from None
        except OSError as why:
            raise Failed(f"{path}: cannot be read: {why}.") from None

    def write(self, path: str, text: str) -> None:
        place = self.place(path)
        if place == self.top:
            raise Failed("write: give the file's path.")
        if place.is_dir():
            raise Failed(f"{path} is a folder.")
        if place.exists() and not place.is_file():
            raise Failed(f"{path} is not a plain file.")
        try:
            place.parent.mkdir(parents=True, exist_ok=True)
            place.write_bytes(text.encode("utf-8"))
        except OSError as why:
            raise Failed(f"{path}: cannot be written: {why}.") from None

    def list_folder(self, path: str) -> list[str]:
        """For `list-files`: the names, or why not."""
        names = self.names(path)
        if names is not None:
            return names
        place = self.place(path)  # a refused path says why here
        raise Failed(f"{path} is not a folder." if place.exists() else f"{path}: no such folder.")

    def text_files(self) -> dict[str, str]:
        """Every text file in the folder (links are not followed), by path, up to 1 MiB each."""
        found: dict[str, str] = {}
        for here, _, names in os.walk(self.top):  # a link to a folder is not walked into
            for name in names:
                file = Path(here) / name
                info = file.lstat()  # a link is not a regular file here, so it is left out
                if not stat.S_ISREG(info.st_mode) or info.st_size > MOST_FILE:
                    continue
                try:
                    found[file.relative_to(self.top).as_posix()] = file.read_bytes().decode("utf-8")
                except UnicodeDecodeError:
                    continue
        return found

    def replace_text_files(self, files: dict[str, str]) -> None:
        """Embedded mode: the page's files are the truth. Text files not listed are removed, except under `.dry/`."""
        wanted = {self.place(path) for path in files}  # all paths are checked before any is written
        for path, text in files.items():
            self.write(path, text)
        for path in self.text_files():
            if not path.startswith(".dry/") and self.top / path not in wanted:
                (self.top / path).unlink()


def write_atomically(path: Path, text: str) -> None:
    """Every file the lane keeps for itself: a temporary file, then a rename."""
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_suffix(".tmp")
    temporary.write_text(text, encoding="utf-8")
    os.replace(temporary, path)
