"""react.rs: the engine. Every engine is one ReactEngine, made from an EngineSpec; none has code of its own.

    pub struct EngineSpec { name, description, tools: Vec<String>, skills: Vec<Skill>, response: ResponseSpec,
                            format: FormatName, retries: u32, max_steps: u32, instructions: String }

Left out of an engine file: no tools but reply, no skills, the React response (think, act), TOON.
Every engine has the reply tool, named or not.
    pub trait Engine {
        fn r#loop(&mut self, said: &str) -> Result<String, Error>;   // one request: said in, a reply out
        fn exit(&mut self) {}                                        // the exit hook
    }
    pub struct ReactEngine { … }
    impl ReactEngine { pub fn new(spec, inference, store, toolbox) -> Result<Self, Error> }
"""

from abc import ABC, abstractmethod
from typing import Callable, ClassVar, Literal

from pydantic import BaseModel, ConfigDict

from engine.element import Element
from engine.element.context import Context
from engine.element.history import History
from engine.element.instructions import Instructions
from engine.element.quest import Quest
from engine.element.response import ResponseInstructions
from engine.element.skills import Skills
from engine.element.tools import Tools
from engine.error import FileError, ParseError, Stopped
from engine.format.json import Json
from engine.format.toon import Toon
from engine.history import MessageStore
from engine.inference import Inference
from engine.record import Record
from engine.response import Answer, ResponseSpec
from engine.skill import Skill
from engine.tool import Artifact, Toolbox, reply, split_call, Tool


class EngineSpec(Record):
    """engines/{name}.md: metadata between --- lines, then the instructions."""

    folder: ClassVar[str] = "engines"
    body: ClassVar[str | None] = "instructions"
    defaults: ClassVar[dict[str, str]] = {"response": "React"}

    description: str = ""
    tools: list[str] = []  # names of tools or artifacts, from the app's toolbox; reply is always there
    skills: list[Skill] = []  # pointers: skills/{name}.md
    response: ResponseSpec  # a pointer: responses/{response}.md
    format: Literal["json", "toon"] = "toon"
    retries: int = 1  # failed parses sent back before the engine stops
    max_steps: int = 8
    instructions: str


type Watch = Callable[[str, str], None]  # (what happened, its text): lets a caller see each step


class Engine(BaseModel, ABC):
    """Abstract. Made with new: everything it needs goes in, and is checked there."""

    model_config = ConfigDict(arbitrary_types_allowed=True)

    @abstractmethod
    def loop(self, said: str) -> str: ...

    def exit(self) -> None:
        """The exit hook. Nothing to do yet."""


class ReactEngine(Engine):
    name: str
    instructions: Instructions
    tools: Tools
    skills: Skills
    quest: Quest
    context: Context
    history: History
    response: ResponseInstructions
    inference: Inference
    retries: int
    max_steps: int
    watch: Watch = lambda what, text: None

    @classmethod
    def new(
        cls, spec: EngineSpec, inference: Inference, store: MessageStore, toolbox: Toolbox, watch: Watch | None = None
    ) -> ReactEngine:
        """For one request: the skeleton from the spec, the messages from the store, the tools from the app."""
        missing = [name for name in spec.tools if name != "reply" and toolbox.get(name) is None]
        if missing:
            raise FileError(f"{spec.name}.md", f"tools: no tool named {', '.join(missing)}")
        if "act" not in spec.response.keys:
            raise FileError(f"{spec.response.name}.md", "keys: a ReactEngine needs an act key")
        skills = Skills(skills=spec.skills)
        history = History(store=store, engine=spec.name)
        skills.replay(history.messages)
        parts: list[Tool | Artifact] = [toolbox.parts[name] for name in spec.tools if name != "reply"]
        parts.append(Tool.of(reply))
        if spec.skills:
            parts.append(Artifact.of(skills))
        return cls(
            name=spec.name,
            instructions=Instructions(text=spec.instructions),
            tools=Tools(parts=parts),
            skills=skills,
            quest=Quest(),
            context=Context(parts=parts),
            history=history,
            response=ResponseInstructions(spec=spec.response, format=Json() if spec.format == "json" else Toon()),
            inference=inference,
            retries=spec.retries,
            max_steps=spec.max_steps,
            **({"watch": watch} if watch else {}),
        )

    @property
    def elements(self) -> list[Element]:
        """The prompt's sections, in the owner's template's order. Text only; images and sound go apart."""
        return [self.instructions, self.tools, self.skills, self.quest, self.context, self.history, self.response]

    def template(self) -> str:
        """The prompt's shape: each section's title, and a hint where its body goes."""
        return "\n\n".join(element.placeholder() for element in self.elements)

    def prompt(self) -> str:
        """The prompt as it will be sent. Its length, counted by the model's tokenizer, is written in # Context;
        writing the number can change the count, so it is counted again until it holds (a few times at most)."""
        self.context.length = "unknown"
        text = self.write()
        for _ in range(3):
            counted = self.inference.count(text)
            if counted is None:
                return text
            window = self.inference.window()
            length = f"{counted} tokens" + (f" of {window}" if window else "")
            if length == self.context.length:
                return text
            self.context.length = length
            text = self.write()
        return text

    def write(self) -> str:
        return "\n\n".join(element.section() for element in self.elements)

    def ask(self) -> Answer:
        """One model call, parsed. A failed parse goes back to the model up to `retries` times; then stop."""
        failures = 0
        while True:
            prompt = self.prompt()
            self.watch("prompt", prompt)
            words = self.inference.ask(prompt)
            self.watch("the model's words", words)
            try:
                return self.response.spec.parse(self.response.format, words)
            except ParseError as error:
                failures += 1
                if failures > self.retries:
                    raise Stopped(f"parse failed {failures} times; last: {error}") from None
                self.watch("flow", f"parse failed: {error} → send it back ({failures} of {self.retries})")
                self.history.add("model", words)
                self.history.add("engine", f"Your answer could not be read: {error}. Answer again in the response format.")

    def loop(self, said: str) -> str:
        self.quest.text = said
        self.history.add("person", said)  # kept, for the requests after this one
        self.history.quest_at = len(self.history.messages) - 1
        for _step in range(self.max_steps):
            answer = self.ask()
            self.history.add("model", answer.write(self.response.format))
            for call in answer.get("act"):
                split = split_call(call)
                if split is None:
                    self.history.add("tool", f"{call} → error: a call is written name(input)")
                    continue
                name, given = split
                if name == "reply":
                    self.watch("flow", "reply → its words go to the person; the loop stops")
                    return given
                tool = self.tools.find(name)
                try:
                    result = tool.call(given) if tool else f"error: no tool named {name}"
                except Exception as e:  # a tool's error goes into the history, for the model to see
                    result = f"error: {e}"
                self.history.add("tool", f"{name}({given}) → {result}")
                self.watch("tool", f"{name}({given}) → {result}")
        raise Stopped(f"no reply after {self.max_steps} steps")
