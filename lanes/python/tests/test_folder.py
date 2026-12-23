"""The work folder, the file tools and the artifacts text (CONTRACT sections 8 and 9)."""

import os
from datetime import UTC, datetime, timedelta, timezone
from pathlib import Path
from typing import Any

import pytest

from dry_lane import tools
from dry_lane.artifacts import Artifact, clock_text, laid_out
from dry_lane.domain import Call
from dry_lane.folder import Failed, Folder, lines_of


@pytest.fixture
def folder(tmp_path: Path) -> Folder:
    return Folder(tmp_path / "work")


def use(tool: str, folder: Folder, **values: Any) -> str:
    """Run a file tool; what fails raises Failed with the sentence the model reads."""
    return tools.FILE_TOOLS[tool](values, folder)


def why(tool: str, folder: Folder, **values: Any) -> str:
    with pytest.raises(Failed) as failed:
        use(tool, folder, **values)
    return str(failed.value)


# ---------------------------------------------------------------- paths stay inside


@pytest.mark.parametrize("path", ["/etc/passwd", "\\x", "C:/x", "c:\\x", "D:"])
def test_a_path_from_the_top_or_a_drive_is_refused(folder: Folder, path: str) -> None:
    assert why("read", folder, path=path) == (
        f"{path}: give a path inside the folder, such as notes.txt, not one from the top of the disk."
    )


def test_dot_dot_leads_out(folder: Folder) -> None:
    assert why("read", folder, path="a/../../x") == "a/../../x: `..` leads out of the folder."


def test_a_link_leading_out_is_refused_for_reading(folder: Folder, tmp_path: Path) -> None:
    outside = tmp_path / "outside"
    outside.mkdir()
    (outside / "secret.txt").write_text("secret")
    os.symlink(outside, folder.top / "link")
    assert why("read", folder, path="link/secret.txt") == "link/secret.txt: a link leads out of the folder."


def test_writing_through_a_link_is_refused_and_writes_nothing(folder: Folder, tmp_path: Path) -> None:
    outside = tmp_path / "outside"
    outside.mkdir()
    os.symlink(outside, folder.top / "link")
    assert why("write", folder, path="link/new.txt", text="x") == "link/new.txt: a link leads out of the folder."
    assert not (outside / "new.txt").exists()


def test_a_link_that_stays_inside_is_fine(folder: Folder) -> None:
    use("write", folder, path="real/a.txt", text="hi\n")
    os.symlink(folder.top / "real", folder.top / "alias")
    assert use("read", folder, path="alias/a.txt") == "   1  hi"


# ---------------------------------------------------------------- read, write, edit, list-files


def test_read_shows_numbers_in_four_columns_and_two_spaces(folder: Folder) -> None:
    use("write", folder, path="a.txt", text="one\ntwo\r\nthree\n")
    assert use("read", folder, path="a.txt") == "   1  one\n   2  two\n   3  three"


def test_read_from_and_lines_come_as_numbers_or_text(folder: Folder) -> None:
    use("write", folder, path="a.txt", text="1\n2\n3\n4\n")
    assert use("read", folder, path="a.txt", **{"from": 2, "lines": "2"}) == "   2  2\n   3  3"


def test_read_past_the_end(folder: Folder) -> None:
    use("write", folder, path="a.txt", text="1\n2\n")
    assert use("read", folder, path="a.txt", **{"from": 9}) == "a.txt has 2 lines; none from line 9."


def test_read_of_a_folder_lists_sorted_names_with_a_slash_on_folders(folder: Folder) -> None:
    assert use("read", folder, path="") == "The folder is empty."
    use("write", folder, path="b.txt", text="x")
    use("write", folder, path="sub/c.txt", text="x")
    assert use("read", folder, path=".") == "b.txt\nsub/"


def test_read_failures(folder: Folder) -> None:
    (folder.top / "binary.bin").write_bytes(b"\xff\xfe\x00")
    assert why("read", folder, path="nope.txt") == "nope.txt: no such file."
    assert why("read", folder, path="binary.bin") == "binary.bin is not a text file."


def test_write_counts_lines_and_makes_folders(folder: Folder) -> None:
    assert use("write", folder, path="x/y/a.txt", text="1\n2") == "Wrote x/y/a.txt: 2 lines."
    assert (folder.top / "x/y/a.txt").read_text() == "1\n2"


def test_write_failures(folder: Folder) -> None:
    use("write", folder, path="d/a.txt", text="x")
    assert why("write", folder, path="", text="x") == "write: give the file's path."
    assert why("write", folder, path="d", text="x") == "d is a folder."


def test_edit_replaces_one_place(folder: Folder) -> None:
    use("write", folder, path="a.txt", text="cat dog")
    assert use("edit", folder, path="a.txt", old="dog", new="cow") == "Edited a.txt."
    assert (folder.top / "a.txt").read_text() == "cat cow"


def test_edit_old_must_be_given_and_there_exactly_once(folder: Folder) -> None:
    use("write", folder, path="a.txt", text="ab ab")
    assert why("edit", folder, path="a.txt", old="", new="x") == "edit: `old` is empty. Give the text to replace."
    assert why("edit", folder, path="a.txt", old="zz", new="x") == (
        "edit: `old` is not in a.txt. Read the file and copy the text exactly, spaces included."
    )
    assert why("edit", folder, path="a.txt", old="ab", new="x") == (
        "edit: `old` is in a.txt 2 times. Give more of the text around it, so it is there once."
    )


def test_list_files(folder: Folder) -> None:
    assert use("list-files", folder, path="") == "(empty)"
    assert why("list-files", folder, path="nope") == "list-files: nope: no such folder."


# ---------------------------------------------------------------- lines and cuts


@pytest.mark.parametrize(
    ("text", "lines"), [("", []), ("a", ["a"]), ("a\n", ["a"]), ("a\n\n", ["a", ""]), ("a\r\nb\r\n", ["a", "b"])]
)
def test_lines_are_counted_as_rust_does(text: str, lines: list[str]) -> None:
    assert lines_of(text) == lines


def test_a_long_result_is_cut_between_characters() -> None:
    cut = tools.cut_to_most("a" + "€" * 20000)  # 60001 bytes; 49152 would fall inside a character
    assert cut.endswith("\n[cut here: 60001 bytes in all, the first 49150 shown]")
    assert cut.startswith("a€")


def test_a_short_result_is_not_cut() -> None:
    assert tools.cut_to_most("short") == "short"


async def test_a_failed_tool_comes_back_failed_not_raised(folder: Folder) -> None:
    heard = await tools.do(Call(id="c", name="read", with_={"path": "nope"}), folder)
    assert (heard.words, heard.failed) == ("nope: no such file.", True)


# ---------------------------------------------------------------- the artifact tool


def test_artifact_messages(folder: Folder) -> None:
    assert use("artifact", folder, name="to-do", text="1. read \n") == "Saved the artifact to-do (7 characters)."
    clock = use("artifact", folder, name="now", text="kind: clock")
    assert clock == "Saved the artifact now. It shows the date and time now."
    files = use("artifact", folder, name="src", text="kind: file\npath: a.txt")
    assert files == "Saved the artifact src. It shows these files as they are now."
    assert use("artifact", folder, name="to-do", text="") == "Removed the artifact to-do."
    assert (folder.top / "artifacts/to-do.md").read_text() == ""  # written empty, not deleted


def test_artifact_failures(folder: Folder) -> None:
    assert why("artifact", folder, name="Plan", text="x") == (
        "artifact: `Plan` cannot be an artifact's name. A name is lower-case letters, digits and dashes: plan, to-do."
    )
    assert why("artifact", folder, name="plan", text="") == (
        "artifact: there is no artifact named plan to remove. To make one, give its text."
    )
    assert why("artifact", folder, name="plan", text="kind: web") == (
        "artifact: `web` is not a kind of artifact. The kinds are: clock, file. "
        "For a plain text, leave the `kind:` line out."
    )


# ---------------------------------------------------------------- what the model reads of them


def plain(name: str, size: int) -> Artifact:
    return Artifact(name=name, kind=None, body="a" * size)


def test_a_short_artifact_is_shown_whole_with_its_size() -> None:
    assert laid_out([plain("plan", 7)]) == "### plan (7 characters)\n\n" + "a" * 7


def test_one_artifact_shows_at_most_4000_characters() -> None:
    text = laid_out([plain("plan", 5000)])
    assert text == (
        "### plan (5000 characters)\n\n"
        + "a" * 4000
        + '\n… cut: 4000 of 5000 characters shown; read: {"path": "artifacts/plan.md"} for all of it.'
    )


def test_all_together_show_at_most_16000_but_the_clock_is_always_shown() -> None:
    clock = Artifact(name="now", kind="clock", body="2026-12-17 Thursday 14:05 UTC")
    text = laid_out([*[plain(f"p{n}", 4000) for n in range(5)], clock])
    assert text.count("a" * 4000) == 4  # the fifth has no room left
    assert (
        '### p4 (4000 characters)\n\nNot shown (the artifacts are long); read: {"path": "artifacts/p4.md"} for it.'
        in text
    )
    assert text.endswith("### now — the date and time now\n\n2026-12-17 Thursday 14:05 UTC")


def test_clock_text_offsets() -> None:
    at = datetime(2026, 12, 17, 14, 5, tzinfo=UTC)
    assert clock_text(at) == "2026-12-17 Thursday 14:05 UTC"
    assert clock_text(at.astimezone(timezone(timedelta(hours=5, minutes=30)))) == (
        "2026-12-17 Thursday 19:35 UTC+05:30"
    )
    assert clock_text(at.astimezone(timezone(timedelta(hours=-3)))) == "2026-12-17 Thursday 11:05 UTC-03:00"


def test_a_pipe_is_never_opened(folder: Folder) -> None:
    os.mkfifo(folder.top / "pipe")  # reading it would wait for ever
    assert why("read", folder, path="pipe") == "pipe is not a text file."
    assert why("write", folder, path="pipe", text="x") == "pipe is not a plain file."
    assert folder.text_files() == {}


def test_read_numbers_are_whole_numbers_not_below_zero(folder: Folder) -> None:
    folder.write("a.txt", "one\ntwo\nthree\n")
    assert use("read", folder, path="a.txt", **{"from": "2", "lines": 1}) == "   2  two"
    assert use("read", folder, path="a.txt", **{"from": 0, "lines": 1}) == "   1  one"  # 0 is read as 1
    # 2.5 and -1 are as if not given
    assert use("read", folder, path="a.txt", **{"from": 2.5, "lines": "-1"}).startswith("   1  one")
