"""main.rs: the app. Its tools, its settings (app/settings.md) and a chat page (web/index.html).

    uv run main.py            the chat page at http://127.0.0.1:8160
    uv run demo.py            every flow of the counter engine, scripted

Its files are in app/: engines/ (the skeletons), responses/, skills/, settings.md, and history/
(made at run time, one line per message). Nothing is kept in the server: every request reads the
files, makes a new ReactEngine, and lets it go.
"""

import json
import re
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from engine import (
    EngineSpec,
    FileError,
    Inference,
    JsonlMessages,
    Local,
    MarkdownReader,
    ParseError,
    ReactEngine,
    Record,
    Stopped,
    Toolbox,
    artifact,
    tool,
)
from engine.inference.local import GLIMMER
from engine.tool import flatten, split_call

APP = Path(__file__).parent / "app"
PAGE = Path(__file__).parent / "web" / "index.html"
PORT = 8160


# ═══ The app's tools. A single tool, and an artifact holding tools and another artifact ═══


@tool
def count_down(number: str) -> str:
    """Gives back the number one below the given number."""
    return str(int(number) - 1)


@artifact
class Tags:
    """The tags on the notes."""

    def __init__(self) -> None:
        self.tags: list[str] = []

    @tool
    def add(self, tag: str) -> str:
        """Adds a tag."""
        self.tags.append(tag)
        return f"tagged {tag}"


@artifact
class Notes:
    """Keeps short notes for the person."""

    def __init__(self) -> None:
        self.notes: list[str] = []
        self.tags = Tags()  # an artifact inside an artifact: its tools are notes.tags.*

    @tool
    def add(self, note: str) -> str:
        """Adds a note."""
        self.notes.append(note)
        return f"noted {note}"

    @tool
    def show(self) -> str:
        """Shows every note."""
        return "; ".join(self.notes) or "no notes"

    def context(self) -> str:
        """What the notes artifact says in # Context."""
        return f"{len(self.notes)} notes"


TOOLBOX = Toolbox.of(count_down, Notes())


# ═══ Settings and chats: Markdown files, read by the same reader as everything else ═══


class Settings(Record):
    """app/settings.md: which model the app asks. Glimmer, served by oMLX on this Mac, by default."""

    base: str = "http://127.0.0.1:8873/v1"
    model: str = GLIMMER
    reasoning: str = "low"
    max_tokens: int = 4096


NAME = re.compile(r"[A-Za-z0-9_-]{1,40}")  # an engine's name is a file's name: nothing that leaves its folder
CHAT = "You are a helpful assistant. Talk with the person plainly."


def checked(name: str) -> str:
    if not NAME.fullmatch(name):
        raise ValueError(f"{name!r} is not a name: letters, digits, - and _ only, at most 40")
    return name


def settings_of(root: Path) -> Settings:
    if not (root / "settings.md").exists():
        return Settings(name="settings")
    return MarkdownReader(root).read(Settings, "settings")


def write_markdown(path: Path, meta: dict[str, object], body: str = "") -> None:
    lines = ["---", *(f"{key}: {value}" for key, value in meta.items()), "---"]
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(lines) + "\n" + (body.strip() + "\n" if body.strip() else ""))


def save_settings(root: Path, settings: Settings) -> None:
    write_markdown(root / "settings.md", settings.model_dump(exclude={"name"}))


def new_chat(root: Path, name: str, instructions: str = CHAT) -> bool:
    """engines/{name}.md, a default chat: no tools but reply, the React response. False if it is there already."""
    path = root / "engines" / f"{checked(name)}.md"
    if path.exists():
        return False
    write_markdown(path, {"description": "A chat with the model. No tools but reply."}, instructions or CHAT)
    return True


def inference_from(root: Path) -> Local:
    s = settings_of(root)
    return Local(base=s.base, model=s.model, reasoning=s.reasoning, max_tokens=s.max_tokens)


def engine_for(root: Path, name: str, inference: Inference, watch=None) -> ReactEngine:
    spec = MarkdownReader(root).read(EngineSpec, checked(name))
    return ReactEngine.new(spec, inference, JsonlMessages(root / "history"), TOOLBOX, watch=watch)


def read_answer(engine: ReactEngine, words: str) -> dict[str, object]:
    """A model message, read for a person: its think, and the words of its reply call if it made one."""
    try:
        answer = engine.response.spec.parse(engine.response.format, words)
    except ParseError:
        return {}
    calls = [found for found in map(split_call, answer.get("act")) if found]
    return {
        "think": " ".join(answer.values.get("think", [])),
        "reply": next((given for name, given in calls if name == "reply"), None),
    }


def view(root: Path, name: str, inference: Inference, said: str = "") -> dict[str, object]:
    """Everything the chat page shows: the engine's parts, the template, and the prompt as it would be sent now."""
    engine = engine_for(root, name, inference)
    engine.quest.text = said
    rendered = engine.prompt()
    spec = engine.response.spec
    return {
        "name": engine.name,
        "instructions": engine.instructions.text,
        "inference": {**inference.about(), "window": inference.window()},
        "length": engine.context.length,
        "tools": [{"name": t.name, "args": t.args, "description": t.description} for p in engine.tools.parts for t in flatten(p)],
        "tools_section": engine.tools.write(),
        "skills": [{"name": s.name, "description": s.description, "open": s.name in engine.skills.opened} for s in engine.skills.skills],
        "response": {"name": spec.name, "keys": spec.keys, "format": type(engine.response.format).__name__},
        "template": engine.template(),
        "rendered": rendered,
        "history": [{**m.model_dump(), **(read_answer(engine, m.words) if m.role == "model" else {})} for m in engine.history.messages],
    }


def send(root: Path, name: str, inference: Inference, said: str) -> dict[str, object]:
    """One request: a new ReactEngine runs its loop once. Every step is kept for the page to show."""
    steps: list[dict[str, str]] = []
    engine = engine_for(root, name, inference, watch=lambda what, text: steps.append({"what": what, "text": text}))
    try:
        return {"reply": engine.loop(said), "steps": steps}
    except Stopped as stop:
        return {"stopped": str(stop), "steps": steps}
    finally:
        engine.exit()


def models(base: str) -> list[str]:
    try:
        with urllib.request.urlopen(f"{base}/models", timeout=5) as answer:
            return [m["id"] for m in json.load(answer)["data"]]
    except (OSError, ValueError, KeyError):
        return []


# ═══ The page and its JSON. Bound to this machine only ═══


class Handler(BaseHTTPRequestHandler):
    root = APP

    def reply_json(self, status: int, body: object) -> None:
        data = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def body(self) -> dict:
        length = int(self.headers.get("Content-Length") or 0)
        return json.loads(self.rfile.read(length) or b"{}")

    def do_GET(self) -> None:
        if self.path in ("/", "/index.html"):
            data = PAGE.read_bytes()
            self.send_response(200)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)
        elif self.path == "/api/settings":
            s = settings_of(self.root)
            engines = sorted(p.stem for p in (self.root / "engines").glob("*.md"))
            self.reply_json(200, {"settings": s.model_dump(exclude={"name"}), "models": models(s.base), "engines": engines, "chat": CHAT})
        elif self.path.startswith("/api/chat/"):
            self.answer(lambda: view(self.root, self.path.removeprefix("/api/chat/"), inference_from(self.root)))
        else:
            self.reply_json(404, {"error": "no such page"})

    def do_POST(self) -> None:
        given = self.body()
        if self.path == "/api/settings":

            def save() -> dict:
                save_settings(self.root, Settings(name="settings", **given["settings"]))
                chat = given.get("chat")
                return {"made": new_chat(self.root, chat, given.get("instructions") or CHAT) if chat else False}

            self.answer(save)
        elif self.path.startswith("/api/preview/"):
            name = self.path.removeprefix("/api/preview/")
            self.answer(lambda: view(self.root, name, inference_from(self.root), given.get("said", "")))
        elif self.path.startswith("/api/send/"):
            name = self.path.removeprefix("/api/send/")
            self.answer(lambda: send(self.root, name, inference_from(self.root), given["said"]))
        else:
            self.reply_json(404, {"error": "no such page"})

    def answer(self, make) -> None:
        try:
            self.reply_json(200, make())
        except (FileError, ValueError, KeyError) as error:
            self.reply_json(400, {"error": str(error)})
        except OSError as error:
            self.reply_json(502, {"error": f"the model could not be reached: {error}"})

    def log_message(self, format: str, *args: object) -> None:
        print(f"  {self.command} {self.path} {args[1] if len(args) > 1 else ''}")


def main() -> None:
    server = ThreadingHTTPServer(("127.0.0.1", PORT), Handler)
    print(f"dry chat: http://127.0.0.1:{PORT}   (model: {settings_of(APP).model})")
    server.serve_forever()


if __name__ == "__main__":
    main()
