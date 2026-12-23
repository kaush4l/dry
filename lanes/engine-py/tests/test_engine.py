"""tests/engine.rs: the engine driven as the app drives it. Files on disk, a scripted model,
a said line in, a reply or a stop out, and the history file afterwards.

    uv run python -m unittest
"""

import json
import shutil
import sqlite3
import tempfile
import unittest
from pathlib import Path

from engine import (
    Artifact,
    EngineSpec,
    FileError,
    Json,
    JsonlMessages,
    Message,
    MarkdownReader,
    ReactEngine,
    Record,
    ResponseSpec,
    Scripted,
    SqliteReader,
    Stopped,
    Toolbox,
    Toon,
    artifact,
    reply,
    tool,
)
import main
from engine.element.tools import Tools
from engine.tool import flatten

APP = Path(__file__).parent.parent / "app"
@tool
def count_down(number: str) -> str:
    """One below the given number."""
    return str(int(number) - 1)


@artifact
class Tags:
    """Tags."""

    def __init__(self) -> None:
        self.tags: list[str] = []

    @tool
    def add(self, tag: str) -> str:
        """Adds a tag."""
        self.tags.append(tag)
        return f"tagged {tag}"


@artifact
class Notes:
    """Notes."""

    def __init__(self) -> None:
        self.notes: list[str] = []
        self.tags = Tags()

    @tool
    def add(self, note: str) -> str:
        """Adds a note."""
        self.notes.append(note)
        return f"noted {note}"

    def context(self) -> str:
        return f"{len(self.notes)} notes"


def count_down_tool():
    from engine import Tool

    return Tool.of(count_down)


def toolbox() -> Toolbox:
    return Toolbox.of(count_down, reply, Notes())


class AppFolder(unittest.TestCase):
    """Each test gets its own copy of app/, without history."""

    def setUp(self) -> None:
        self.root = Path(tempfile.mkdtemp())
        shutil.copytree(APP / "engines", self.root / "engines")
        shutil.copytree(APP / "responses", self.root / "responses")
        shutil.copytree(APP / "skills", self.root / "skills")
        self.toolbox = toolbox()

    def tearDown(self) -> None:
        shutil.rmtree(self.root)

    def write(self, path: str, text: str) -> None:
        (self.root / path).write_text(text)

    def set_format(self, name: str) -> None:
        path = self.root / "engines" / "counter.md"
        path.write_text(path.read_text().replace("format: toon", f"format: {name}"))

    def engine(self, answers: list[dict | str]) -> ReactEngine:
        spec = MarkdownReader(self.root).read(EngineSpec, "counter")
        engine = ReactEngine.new(spec, Scripted(answers=[]), JsonlMessages(self.root / "history"), self.toolbox)
        fmt = engine.response.format
        engine.inference.answers = [a if isinstance(a, str) else fmt.write(a) for a in answers]
        return engine

    def history_file(self) -> Path:
        return self.root / "history" / "counter.jsonl"

    def history(self) -> list[Message]:
        return [Message.model_validate_json(line) for line in self.history_file().read_text().splitlines()]

    def said(self, role: str) -> list[str]:
        return [m.words for m in self.history() if m.role == role]


TWO_STEPS = [
    {"think": ["17 given"], "act": ['count_down(17)']},
    {"think": ["16 now"], "act": ['count_down(16)']},
    {"think": ["done"], "act": ['reply(16, then 15)']},
]


class TheEngine(AppFolder):
    def test_reply_ends_the_loop_with_its_words(self) -> None:
        self.assertEqual(self.engine(TWO_STEPS).loop("Count down from 17."), "16, then 15")

    def test_json_and_toon_give_the_same_reply(self) -> None:
        self.set_format("json")
        self.assertEqual(self.engine(TWO_STEPS).loop("Count down from 17."), "16, then 15")

    def test_a_tool_result_is_in_the_history_file(self) -> None:
        self.engine(TWO_STEPS).loop("Count down from 17.")
        self.assertEqual(self.said("tool"), ["count_down(17) → 16", "count_down(16) → 15"])

    def test_a_bad_answer_is_sent_back_once_then_answered(self) -> None:
        reply = self.engine(["Sure, 8.", {"think": ["9"], "act": ['reply(8)']}]).loop("One down from 9.")
        self.assertEqual(reply, "8")
        self.assertTrue(self.said("engine")[0].startswith("Your answer could not be read: missing key: think []"))

    def test_two_bad_answers_stop_the_engine(self) -> None:
        with self.assertRaisesRegex(Stopped, "parse failed 2 times"):
            self.engine(["Sure, 8.", "Still 8."]).loop("One down from 9.")

    def test_no_reply_within_max_steps_stops_the_engine(self) -> None:
        steps = [{"think": ["again"], "act": ['count_down(9)']}] * 8
        with self.assertRaisesRegex(Stopped, "no reply after 8 steps"):
            self.engine(steps).loop("Never stop.")

    def test_the_history_file_is_made_when_absent(self) -> None:
        self.engine([])
        self.assertTrue(self.history_file().exists())

    def test_each_message_is_one_line_holding_role_words_and_time(self) -> None:
        self.engine(TWO_STEPS).loop("Count down from 17.")
        lines = self.history_file().read_text().splitlines()
        self.assertEqual(len(lines), 6)  # person, then model and tool twice, then model
        self.assertEqual(list(json.loads(lines[0])), ["role", "words", "at"])

    def test_a_broken_history_line_says_its_line(self) -> None:
        self.history_file().parent.mkdir()
        self.history_file().write_text('{"role": "person", "words": "hi"}\n{"role": "boss", "words": "x"}\n')
        with self.assertRaisesRegex(FileError, "counter.jsonl:2: Input should be 'person', 'model', 'tool' or 'engine'"):
            self.engine([])

    def test_an_artifact_tool_and_a_nested_one_are_called_by_path(self) -> None:
        answers = [{"think": ["note"], "act": ['notes.add(buy milk)', 'notes.tags.add(home)']}, {"think": ["ok"], "act": ["reply(done)"]}]
        self.assertEqual(self.engine(answers).loop("Note milk, tag home."), "done")
        self.assertEqual(self.said("tool"), ["notes.add(buy milk) → noted buy milk", "notes.tags.add(home) → tagged home"])
        notes = self.toolbox.get("notes")
        self.assertEqual([t.name for t in flatten(notes)], ["notes.add", "notes.tags.add"])

    def test_the_prompt_follows_the_template(self) -> None:
        engine = self.engine([])
        engine.quest.text = "Count down from 17."
        titles = [line for line in engine.prompt().splitlines() if line.startswith("# ")]
        self.assertEqual(titles, ["# Instructions", "# Tools", "# Skills", "# Quest", "# Context", "# History", "# Response Format"])

    def test_the_template_shows_each_section_with_what_goes_in_it(self) -> None:
        lines = self.engine([]).template().splitlines()
        self.assertEqual(lines[lines.index("# Skills") + 1], "<!-- every skill with its description; then the content of the open ones -->")
        self.assertNotIn("count_down", self.engine([]).template())

    def test_the_context_says_how_long_the_prompt_is(self) -> None:
        engine = self.engine([])
        prompt = engine.prompt()  # the scripted tokenizer counts one token a word
        self.assertIn(f"Prompt length: {len(prompt.split())} tokens", prompt)

    def test_the_quest_is_not_written_again_in_the_history(self) -> None:
        engine = self.engine([{"think": ["ok"], "act": ["reply(done)"]}])
        engine.loop("Count down from 17.")
        prompt = engine.prompt()
        self.assertEqual(prompt.count("Count down from 17."), 1)
        self.assertIn("# Quest\nCount down from 17.", prompt)

    def test_a_call_not_written_as_a_call_is_an_error_in_the_history(self) -> None:
        self.engine([{"think": ["x"], "act": ["count_down 9"]}, {"think": ["ok"], "act": ["reply(8)"]}]).loop("9")
        self.assertEqual(self.said("tool"), ["count_down 9 → error: a call is written name(input)"])

    def test_an_artifact_says_its_context(self) -> None:
        self.assertIn("notes: 0 notes", self.engine([]).context.write())

    def test_the_next_engine_reads_the_history_back(self) -> None:
        self.engine(TWO_STEPS).loop("Count down from 17.")
        later = self.engine([])
        self.assertEqual(later.history.messages[0].words, "Count down from 17.")
        self.assertIn("count_down(16) → 15", later.prompt())


class Reading(AppFolder):
    def refused(self, kind: type[Record] = EngineSpec, name: str = "counter") -> str:
        with self.assertRaises(FileError) as caught:
            spec = MarkdownReader(self.root).read(kind, name)
            ReactEngine.new(spec, Scripted(answers=[]), JsonlMessages(self.root / "history"), self.toolbox)
        return str(caught.exception)

    def test_a_value_of_the_wrong_kind_says_its_file_and_line(self) -> None:
        self.set_format("yaml")
        self.assertEqual(self.refused(), "counter.md:5: format: Input should be 'json' or 'toon'")

    def test_a_key_that_is_not_a_field_is_refused(self) -> None:
        self.write("engines/counter.md", self.history_free_engine("retires: 2\n"))
        self.assertIn("counter.md:7: retires: Extra inputs are not permitted", self.refused())

    def test_a_pointer_to_a_missing_file_is_refused(self) -> None:
        path = self.root / "engines" / "counter.md"
        path.write_text(path.read_text().replace("format: toon", "response: Missing"))
        self.assertEqual(self.refused(), "counter.md:5: response: responses/Missing.md: no such file")

    def test_a_skill_that_is_not_there_is_refused(self) -> None:
        path = self.root / "engines" / "counter.md"
        path.write_text(path.read_text().replace("skills: brief", "skills: brief, shouting"))
        self.assertEqual(self.refused(), "counter.md:4: skills: skills/shouting.md: no such file")

    def test_a_tool_the_app_does_not_have_is_refused(self) -> None:
        path = self.root / "engines" / "counter.md"
        path.write_text(path.read_text().replace("tools: count_down, notes", "tools: shout"))
        self.assertEqual(self.refused(), "counter.md: tools: no tool named shout")

    def test_a_bad_response_line_is_refused(self) -> None:
        self.write("responses/React.md", "- think: why\nact the tools\n")
        self.assertIn("React.md:1: keys: Value error, line 2", self.refused(ResponseSpec, "React"))

    def test_sqlite_gives_back_the_same_engine_as_markdown(self) -> None:
        from_md = MarkdownReader(self.root).read(EngineSpec, "counter")
        db = sqlite3.connect(":memory:")
        store(db, from_md.response, keys="\n".join(f"- {k}: {d}" for k, d in from_md.response.keys.items()))
        for skill in from_md.skills:
            store(db, skill)
        store(db, from_md, response=from_md.response.name, skills=", ".join(s.name for s in from_md.skills))
        self.assertEqual(SqliteReader(db).read(EngineSpec, "counter"), from_md)

    def history_free_engine(self, extra: str) -> str:
        return (
            "---\ndescription: d\ntools: reply\nresponse: React\nformat: toon\nmax_steps: 3\n"
            f"{extra}---\nAnswer.\n"
        )


def store(db: sqlite3.Connection, record: Record, **written: str) -> None:
    """Only for the test: one row in the table named after the record's class. A list is written 'a, b'."""
    table, columns = record.table(), list(type(record).model_fields)
    values = {k: ", ".join(v) if isinstance(v, list) and all(isinstance(x, str) for x in v) else v
              for k, v in record.model_dump().items()} | written
    db.execute(f'CREATE TABLE "{table}" ({", ".join(f'"{c}" TEXT' for c in columns)})')
    db.execute(f'INSERT INTO "{table}" VALUES ({", ".join("?" * len(columns))})', [values[c] for c in columns])


class Formats(unittest.TestCase):
    VALUES = {"think": ["17 was last, so 16"], "act": ["reply(16, then 15)", 'reply("a, b")', "count_down(3)"]}

    def test_every_format_reads_back_what_it_writes(self) -> None:
        for fmt in (Json(), Toon()):
            with self.subTest(fmt=type(fmt).__name__):
                self.assertEqual(fmt.parse(list(self.VALUES), fmt.write(self.VALUES)), self.VALUES)

    def test_toon_keeps_a_comma_in_quotes_as_one_value(self) -> None:
        self.assertEqual(Toon().write(self.VALUES).splitlines()[0], 'think ["17 was last, so 16"]')
        self.assertEqual(Toon().parse(["say"], 'say ["a, b", c]'), {"say": ["a, b", "c"]})

    def test_only_the_first_json_object_counts(self) -> None:
        words = 'Sure.\n{"think": ["one"], "act": ["reply(1)"]}\n{"think": ["two"], "act": ["reply(2)"]}'
        self.assertEqual(Json().parse(["think", "act"], words)["think"], ["one"])


class ToolsListed(unittest.TestCase):
    def test_an_artifact_lists_its_tools_under_it_by_path(self) -> None:
        notes = Toolbox.of(Notes()).get("notes")
        self.assertIsInstance(notes, Artifact)
        self.assertEqual(
            Tools(parts=[count_down_tool(), notes]).write().splitlines(),
            [
                "The following are the list of tools",
                "[",
                "\tcount_down(number): One below the given number.",
                "\tnotes: Notes.",
                "\t\t.add(note): Adds a note.",
                "\t\ttags: Tags.",
                "\t\t\t.add(tag): Adds a tag.",
                "]",
            ],
        )

    def test_a_call_inside_a_toon_list_keeps_its_commas(self) -> None:
        self.assertEqual(Toon().parse(["act"], "act [reply(16, then 15), count_down(3)]"), {"act": ["reply(16, then 15)", "count_down(3)"]})


# ═══ Skills: described always, their content only while open ═══


class SkillsOpenAndClose(AppFolder):
    def test_a_skill_is_described_but_closed_at_first(self) -> None:
        prompt = self.engine([]).prompt()
        self.assertIn("\tbrief: Answers in as few words as will do.", prompt)
        self.assertIn("## Open skills\n(none open)", prompt)

    def test_the_model_opens_a_skill_and_the_next_prompt_holds_its_content(self) -> None:
        engine = self.engine([{"think": ["open it"], "act": ["skills.open(brief)"]}, {"think": ["ok"], "act": ["reply(8)"]}])
        engine.loop("9?")
        self.assertIn("### brief\nAnswer in one short sentence.", engine.prompt())

    def test_the_next_engine_opens_what_the_history_opened(self) -> None:
        self.engine([{"think": ["x"], "act": ["skills.open(brief)", "reply(8)"]}]).loop("9?")
        self.assertEqual(self.engine([]).skills.opened, ["brief"])

    def test_a_closed_skill_leaves_the_prompt_and_stays_closed(self) -> None:
        self.engine([{"think": ["x"], "act": ["skills.open(brief)", "skills.close(brief)", "reply(8)"]}]).loop("9?")
        later = self.engine([])
        self.assertEqual(later.skills.opened, [])
        self.assertNotIn("### brief", later.prompt())

    def test_opening_a_skill_that_is_not_there_is_an_error_for_the_model(self) -> None:
        self.engine([{"think": ["x"], "act": ["skills.open(shouting)", "reply(8)"]}]).loop("9?")
        self.assertEqual(self.said("tool"), ["skills.open(shouting) → error: no skill named shouting"])


# ═══ Defaults, names and history, as the chat page uses them ═══


class Chats(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(tempfile.mkdtemp())
        shutil.copytree(APP / "responses", self.root / "responses")
        self.addCleanup(shutil.rmtree, self.root)

    def history(self, name: str) -> list[Message]:
        path = self.root / "history" / f"{name}.jsonl"
        return [Message.model_validate_json(line) for line in path.read_text().splitlines()]

    def test_a_new_chat_is_an_engine_file_with_only_its_instructions(self) -> None:
        self.assertTrue(main.new_chat(self.root, "chat", "Be kind."))
        self.assertEqual((self.root / "engines" / "chat.md").read_text(), "---\ndescription: A chat with the model. No tools but reply.\n---\nBe kind.\n")

    def test_a_chat_has_reply_and_the_react_response_by_default(self) -> None:
        main.new_chat(self.root, "chat")
        engine = main.engine_for(self.root, "chat", Scripted(answers=[]))
        self.assertEqual([t.name for t in engine.tools.parts], ["reply"])
        self.assertEqual((engine.response.spec.name, list(engine.response.spec.keys)), ("React", ["think", "act"]))
        self.assertIsInstance(engine.response.format, Toon)

    def test_starting_a_chat_that_is_there_keeps_its_file(self) -> None:
        main.new_chat(self.root, "chat", "First.")
        self.assertFalse(main.new_chat(self.root, "chat", "Second."))
        self.assertIn("First.", (self.root / "engines" / "chat.md").read_text())

    def test_a_name_that_could_leave_its_folder_is_refused(self) -> None:
        for name in ["../settings", "a b", "", "x/y", "chat.md"]:
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "is not a name"):
                main.new_chat(self.root, name)
        with self.assertRaisesRegex(ValueError, "is not a name"):
            main.engine_for(self.root, "../engines/chat", Scripted(answers=[]))

    def test_each_chat_keeps_its_own_history_named_after_it(self) -> None:
        for name in ("alpha", "beta"):
            main.new_chat(self.root, name)
        main.send(self.root, "alpha", Scripted(answers=['think [hi]\nact [reply(Hello, alpha)]']), "hi alpha")
        main.send(self.root, "beta", Scripted(answers=["think [hi]\nact [reply(Hello beta)]"]), "hi beta")
        self.assertEqual([m.words for m in self.history("alpha")], ["hi alpha", "think [hi]\nact [reply(Hello, alpha)]"])
        self.assertEqual([m.role for m in self.history("beta")], ["person", "model"])
        self.assertNotIn("alpha", (self.root / "history" / "beta.jsonl").read_text())

    def test_the_page_sees_the_reply_and_the_history_in_order(self) -> None:
        main.new_chat(self.root, "chat")
        result = main.send(self.root, "chat", Scripted(answers=["think [greet]\nact [reply(Hello, there)]"]), "hi")
        self.assertEqual(result["reply"], "Hello, there")
        seen = main.view(self.root, "chat", Scripted(answers=[]), said="and now?")
        self.assertEqual([(m["role"], m.get("reply")) for m in seen["history"]], [("person", None), ("model", "Hello, there")])
        self.assertIn("# Quest\nand now?", seen["rendered"])
        self.assertIn("[person] hi", seen["rendered"])
        self.assertIn("<!-- the goal: what the person said that started this request -->", seen["template"])

    def test_settings_point_to_glimmer_until_written(self) -> None:
        self.assertEqual(main.settings_of(self.root).base, "http://127.0.0.1:8873/v1")
        main.save_settings(self.root, main.Settings(name="settings", model="other", reasoning="high"))
        read = main.settings_of(self.root)
        self.assertEqual((read.model, read.reasoning, read.max_tokens), ("other", "high", 4096))


if __name__ == "__main__":
    unittest.main()
