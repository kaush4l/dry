"""tool.rs: what an engine can call. A tool is a name, a description and a call.

Tools come one by one, or grouped as an artifact: an instance holding tools and other artifacts,
so tools nest. An engine file points to either by name; a nested tool is called by its path: notes.tags.add(home).

    pub struct Tool { pub name: String, pub description: String, pub args: Vec<String>,
                      pub call: Box<dyn Fn(&str) -> Result<String, String>> }
    pub struct Artifact { pub name: String, pub description: String, pub parts: Vec<Part>,
                          pub context: Option<Box<dyn Fn() -> String>> }   // what it says in # Context
    pub enum Part { Tool(Tool), Artifact(Artifact) }
    pub struct Toolbox { pub parts: IndexMap<String, Part> }   // the app's, by name

The #[tool] macro writes a Tool from a function: its name, the first line of its doc comment, its parameters'
names, a call that runs it. The #[artifact] macro does it for a struct: each #[tool] method a Tool, each
artifact field a nested Artifact, and its context() method, if it has one.
Python's @tool and @artifact decorators stand in for those macros.
"""

import inspect
import re
from typing import Callable

from pydantic import BaseModel

from engine.format.toon import unquote


def tool[F: Callable](fn: F) -> F:
    """#[tool]: marks a function or a method as a tool."""
    fn.__tool__ = True
    return fn


def artifact[C: type](cls: C) -> C:
    """#[artifact]: marks a class whose instances group tools (its @tool methods) and artifacts (its fields)."""
    cls.__artifact__ = True
    return cls


def first_line(thing: object) -> str:
    doc = (thing.__doc__ or "").strip()
    return doc.splitlines()[0] if doc else ""


class Tool(BaseModel):
    name: str
    description: str
    args: list[str]
    call: Callable[[str], str]

    @classmethod
    def of(cls, fn: Callable[[str], str], name: str | None = None) -> Tool:
        """What #[tool] writes."""
        args = list(inspect.signature(fn).parameters)
        call = fn if args else (lambda _input: fn())  # a tool that takes nothing ignores its input
        return cls(name=name or fn.__name__, description=first_line(fn), args=args, call=call)


class Artifact(BaseModel):
    name: str
    description: str
    parts: list[Tool | Artifact]
    context: Callable[[], str] | None = None

    @classmethod
    def of(cls, instance: object, name: str | None = None) -> Artifact:
        """What #[artifact] writes: its @tool methods, in the order written, then its artifact fields."""
        kind = type(instance)
        parts: list[Tool | Artifact] = [
            Tool.of(getattr(instance, key), key) for key, value in vars(kind).items() if getattr(value, "__tool__", False)
        ]
        parts += [Artifact.of(value, key) for key, value in vars(instance).items() if is_artifact(value)]
        context = getattr(instance, "context", None)
        return cls(name=name or kind.__name__.lower(), description=first_line(kind), parts=parts, context=context)


type Part = Tool | Artifact


def is_artifact(thing: object) -> bool:
    return getattr(type(thing), "__artifact__", False)


def part(thing: object) -> Part:
    """A @tool function becomes a Tool; an @artifact instance becomes an Artifact; a Tool or Artifact stays."""
    if isinstance(thing, Tool | Artifact):
        return thing
    if getattr(thing, "__tool__", False):
        return Tool.of(thing)
    if is_artifact(thing):
        return Artifact.of(thing)
    raise TypeError(f"{thing!r} is neither a @tool nor an @artifact")


def artifacts(part: Part, path: str = "") -> list[tuple[str, Artifact]]:
    """Every artifact inside a part, itself first, each with its path: notes, notes.tags."""
    if isinstance(part, Tool):
        return []
    here = path + part.name
    return [(here, part), *(found for inner in part.parts for found in artifacts(inner, here + "."))]


def flatten(part: Part, path: str = "") -> list[Tool]:
    """Every tool inside a part, named by its path: notes.add, notes.tags.add."""
    if isinstance(part, Tool):
        return [part.model_copy(update={"name": path + part.name})]
    return [t for inner in part.parts for t in flatten(inner, f"{path}{part.name}.")]


class Toolbox(BaseModel):
    """Every tool and artifact the app has, by name. An engine file names the ones it may use."""

    parts: dict[str, Part]

    @classmethod
    def of(cls, *things: object) -> Toolbox:
        made = [part(thing) for thing in things]
        return cls(parts={p.name: p for p in made})

    def get(self, name: str) -> Part | None:
        return self.parts.get(name)


@tool
def reply(words: str) -> str:
    """Answers the person with these words. Ends the task."""
    return words


def split_call(call: str) -> tuple[str, str] | None:
    """'notes.tags.add(home)' → ('notes.tags.add', 'home'): a tool's path, then its input. None if not a call."""
    found = re.fullmatch(r"([\w.]+)\((.*)\)", call.strip(), re.DOTALL)
    if not found:
        return None
    return found[1], unquote(found[2])
