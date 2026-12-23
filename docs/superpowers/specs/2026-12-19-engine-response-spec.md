# Engine and response, as Markdown objects read into typed code

Spec, 2026-12-19. Written from the owner's decisions on the model page (`lanes/model`, Engine and
Response tabs) and the throwaway prototype `lanes/model/prototype/engine_prototype.py`. The Python
replica is `lanes/engine-py`: one Python file per Rust file of the crate this spec describes, so the
Rust can be written by reading the Python line by line.

## Problem Statement

The owner wants an application defined in readable Markdown, with code that only turns those files into
typed objects and runs a small, fixed life around them. The last build grew too big and duplicated, and
its behaviour was spread across many files, so a mistake could come from anywhere. Parsing and ordering
were where most bugs came from. The owner wants to understand every line of the engine, have a mistake
in a file found when it is read (not halfway through a run), and move the design to Rust without
guessing.

## Solution

Everything the engine is made of is a Markdown file whose values are either plain data (text, a number,
a list of text) or a pointer, by name, to another object that is its own file. Code reads a file into a
typed domain object, checks it, and the engine runs a fixed loop around those objects.

- An **engine** is one file, `engines/{name}.md`: metadata between `---` lines, then its instructions.
  Every engine is an instance of the one `ReactEngine`; no engine has code of its own.
- A **response** is one file, `responses/{name}.md`: its keys, each with a description. The file's name
  is the object's name. An engine points to it with `response: Standard`.
- Reading is abstract. A Markdown reader reads a folder of files; a SQLite reader reads the row of that
  name from the table named after the object's class. Both give back the same object.
- The run-time messages are kept apart from the instructions, inferred from the engine's name:
  `history/{engine}.jsonl`, made when absent, one line per message holding only its role, its words
  and when it was said.
- A tool is a name, a description and a call. Tools come singly, or grouped as an artifact: an instance
  holding tools and other artifacts, so tools nest. An engine points to either by name.
- Asking the model and reading its answer is the response's job; what happens when the answer cannot
  be read is the engine's flow.

## User Stories

1. As the owner, I want each engine to be one Markdown file, so that I can read and change an engine without code.
2. As the owner, I want every engine to be an instance of one ReactEngine, so that there is one loop to understand, not one per engine.
3. As the owner, I want an engine file's metadata keys to be the fields of a typed object, so that a typo in a key is an error and not ignored.
4. As the owner, I want every value in a file to be plain data or a pointer to another file by name, so that a file never holds behaviour.
5. As the owner, I want an engine to point to its response by name, so that the response is its own file and can be shared by engines.
6. As the owner, I want a response's file name to be its object's name, so that `responses/Standard.md` is plainly the object Standard.
7. As the owner, I want a response file to hold only its keys and their descriptions, in order, so that the object is as plain as it can be.
8. As the owner, I want every response key to hold a list of values, so that one value and many values are read the same way.
9. As the owner, I want the same response to be asked for in JSON or TOON, so that I can pick the format that suits the model.
10. As the owner, I want TOON to write each key as `key [a, "b, c"]` with no colon, so that each key is on its own line and easy to find.
11. As the owner, I want a value holding a comma to be written in quotes, so that a comma inside a value never splits it.
12. As the owner, I want an engine's format to be written in its file, so that each engine says how it is asked.
13. As the owner, I want parse to give back either the object or an error and nothing else, so that the response stays a helper.
14. As the owner, I want a failed parse sent back to the model with the error, so that the model can correct itself.
15. As the owner, I want a second failed parse to stop the engine, so that a broken model cannot loop forever.
16. As the owner, I want the number of retries set per engine, so that a weak model can be given more chances.
17. As the owner, I want answering the person to be a tool called reply, so that there is no repeated response field and reply is the stop.
18. As the owner, I want the loop to stop when the engine sees reply, so that the end of a task is explicit.
19. As the owner, I want a tool's result and a tool's error to go into the history, so that the model sees what happened.
19a. As the owner, I want a tool to be only a name, a description and a call, so that every tool is the same simple object.
19b. As the owner, I want a macro to write a tool from a function, so that writing a tool is writing a function.
19c. As the owner, I want tools grouped as an artifact, an instance holding several tools, so that tools sharing state live together.
19d. As the owner, I want an artifact to hold other artifacts, so that tools nest and a big set stays simple.
19e. As the owner, I want an engine file to point to a single tool or a whole artifact by name, so that giving an engine a set of tools is one word.
19f. As the owner, I want a nested tool called by its path (notes.tags.add), so that the model names exactly the tool it means.
20. As the owner, I want a step limit per engine, so that a task that never replies still ends.
21. As the owner, I want the prompt to follow one template of titled sections, # Instructions, # Tools, # Quest, # Context, # History, # Response Format, so that I can see what the model is given and where.
21e. As the owner, I want skills listed after the tools, each with its description, and the content of only the open ones, so that the model knows what it can learn without paying for all of it.
21f. As the owner, I want the model to open and close a skill with a tool, so that it decides when it needs one and closes it to save room.
21g. As the owner, I want which skills are open read back from the history, so that the next request's new engine has the same ones open and nothing is kept in a server.
21h. As the owner, I want the prompt's length, counted by the model's own tokenizer, written in # Context, so that the model and I both see how much room is used.
21i. As the owner, I want every engine to have the reply tool and the React response (think, act) unless its file says otherwise, so that a chat needs nothing but instructions.
21j. As the owner, I want a chat page that shows the system prompt, the inference, the tools, the template and the rendered prompt before it is sent, so that I see exactly what the model gets.
21k. As the owner, I want a settings page that starts a default chat with a model, glimmer on the local oMLX server by default, so that I can talk to the model before adding tools.
21l. As the owner, I want each chat's history in a file named after it, and a name that could leave its folder refused, so that chats never mix and no file outside the app is touched.
21a. As the owner, I want the quest, the goal of this request, in its own section, so that the model sees what it is working toward apart from what already happened.
21b. As the owner, I want an artifact able to say something about itself in # Context, so that the model knows its state without calling a tool.
21c. As the owner, I want each tool listed on one line as name(args): description, an artifact's tools grouped under it with a leading dot, so that the list is short and its nesting plain.
21d. As the owner, I want a tool called the way it is listed, name(input), so that the model copies what it sees.
22. As the owner, I want each element to write its own part of the prompt, so that a new kind of element needs no change to the engine.
23. As the owner, I want the run-time messages kept in `history/{engine}.jsonl`, apart from `engines/`, so that the skeleton and what happened at run time never mix.
23a. As the owner, I want one line per message holding only its role, its words and its time, so that the history has no wasted lines and each line stands alone.
24. As the owner, I want the history file made when it is absent, so that a new engine needs only its engine file.
25. As the owner, I want each message written the moment it comes, so that nothing is lost if the process stops.
26. As the owner, I want a new ReactEngine made for each request and its history read back, so that nothing lives between requests.
27. As the owner, I want reading to be abstract, so that engines can come from Markdown files or a SQLite table.
28. As the owner, I want a SQLite object stored in the table named after its class, so that where an object lives follows from its type.
29. As the owner, I want a pointer read through the same reader as the object that holds it, so that a Markdown engine points to a Markdown response and a SQLite engine to a SQLite one.
30. As the owner, I want every file error to say the file and the line, so that I can fix it at once.
31. As the owner, I want an engine that names a tool the app does not have refused when it is made, so that the mistake is not found in the middle of a task.
32. As the owner, I want an engine whose response has no act key refused when it is made, so that the loop never meets an answer it cannot act on.
33. As the owner, I want the inference passed in when the engine is made, so that the same engine can be asked through a real model or a scripted one.
34. As the owner, I want a scripted inference, so that every flow can be run and tested without a model.
35. As the owner, I want the Python to have one file per Rust file, with the same names, so that I can port it line by line.
36. As a Rust porter, I want every trait in Python to be an abstract class with the same methods, so that each becomes a trait with no guesswork.
37. As a Rust porter, I want every domain object to be a typed record with plain fields, so that each becomes a struct.
38. As a Rust porter, I want errors to be one family with three kinds (file, parse, stopped), so that they become one enum.

## Implementation Decisions

**Two layers, and nothing else.** Objects read from files (records), and the fixed code around them
(traits and the one engine). No record holds behaviour; no code holds an engine's data.

**The crate and its replica.** One Rust crate, `engine`, with these modules. The Python package of the
same name has one file per module, with the same name and the same contents:

| Module | Holds |
|---|---|
| `lib` | the module list and what is exported |
| `error` | `Error`: `File { place, message }`, `Parse(message)`, `Stopped(message)` |
| `record` | trait `Record`: a domain object read from somewhere. Knows its folder (Markdown) and table (SQLite, the class's name) and which field, if any, takes the body of a file |
| `read` | trait `Reader` with `read(kind, name)`. Shared by all readers: a list field written `a, b` becomes a list; a field whose type is another record is a pointer, read by name through the same reader; errors carry the place |
| `read::markdown` | `MarkdownReader`: `{root}/{folder}/{name}.md`. Optional metadata between `---` lines, one `key: value` a line, then the body |
| `read::sqlite` | `SqliteReader`: the row whose `name` is the name, from the table named after the record's class. Columns are the fields; a list is written `a, b` |
| `format` | trait `Format`: `instructions(fields)`, `parse(keys, words) -> values`, `write(values)`. Values are an ordered map of key to list of text |
| `format::json` | `Json`: one object, each key an array; the first object in the words counts |
| `format::toon` | `Toon`: `key [a, "b, c"]`, one key a line, no colon; quotes keep a comma inside a value |
| `response` | `ResponseSpec` (record: name, ordered keys with descriptions) and `Answer` (the values read back: one list of text per key). `instructions(format)`, `parse(format, words)`, `write(format)` |
| `message` | `Role` (person, model, tool, engine) and `Message` (role, words, at: when, ISO 8601) |
| `history` | trait `MessageStore`: `load(engine)`, `append(engine, message)` |
| `history::jsonl` | `JsonlMessages`: `{folder}/{engine}.jsonl`, made when absent; one message a line |
| `element` | trait `Element`: a `TITLE` and `write() -> text`, its section's body; the engine writes `# {TITLE}` above it |
| `element::{instructions, tools, skills, quest, context, history, response}` | the seven sections, in the template's order; each has a `HINT`, shown in the template where its body goes |
| `skill` | `Skill` (name, description, content): `skills/{name}.md` |
| `element::skills` | `Skills`: the section, and an artifact with `open(name)` and `close(name)`; `replay(history)` opens again what the history opened |
| `tool` | `Tool` (name, description, call: text → text); `Artifact` (name, description, parts: tools and artifacts); `Part` = Tool or Artifact; `Toolbox` (the app's parts by name). Macros `#[tool]` (a function → a Tool) and `#[artifact]` (a struct → an Artifact: its tool methods, its artifact fields). `reply` is a tool |
| `inference` | trait `Inference`: `ask(prompt) -> words` |
| `inference::{scripted, local}` | `Scripted` (fixed answers in order) and `Local` (an OpenAI-compatible server, LM Studio by default) |
| `react` | `EngineSpec` (record), trait `Engine` (`loop(said) -> reply`, `exit()`), `ReactEngine` and its `new` |

**The Markdown shapes.** Every value is text, a whole number, a list of text, or the name of another
record. Two files from the prototype, kept as they are:

```
engines/counter.md                         responses/Standard.md
---                                        - think: one short sentence on what you do in this answer
description: Counts down, one number …     - act: the tools to call, in order; call reply to answer
tools: count_down, reply                     the person and end the task
response: Standard
format: toon
retries: 1
max_steps: 8
---
You count down, one number in each answer …
```

`EngineSpec`: `name` (the file's name), `description`, `tools` (list of names), `response` (pointer to
`ResponseSpec`), `format` (`json` or `toon`), `retries` (default 1), `max_steps` (default 8),
`instructions` (the body). A key that is not a field is an error. `ResponseSpec`: `name`, and `keys`
read from the body, one `- key: description` line each, in order.

**The TOON form** (decided). Instructions end with each key and empty brackets; the answer fills them:

```
think []                     think ["17 given, so step down once"]
act []                       act [count_down(17)]
```

A comma outside quotes and outside `( )` separates values, so a call such as `reply(16, then 15)` stays one value. A value with quotes only inside it (`reply "16, then 15"`) is
kept whole. Writing puts quotes around a value only when it would not read back as one value without them.

**Tools and artifacts.** A tool is a name, a description, its arguments' names, and a call that takes
text and gives back text. The `#[tool]` macro writes it from a function: the function's name, the first
line of its doc comment, its parameters' names, a call that runs it (a tool that takes nothing ignores
its input). An artifact is an instance that groups tools that share it (its tool
methods), other artifacts (its artifact fields), and what it says in # Context (its `context()` method,
if it has one); the `#[artifact]` macro writes it. An engine file names single tools and artifacts alike
(`tools: count_down, reply, notes`). The model calls a tool the way it is listed, by its path:
`notes.tags.add(home)`. A value in `act` not written `name(input)` is an error in the history, for the
model to see.

**Skills.** `skills/{name}.md`: a `description` in its metadata, its content after. An engine file names
its skills (`skills: brief`), a list of pointers. The # Skills section lists every skill and writes the
content of the open ones; the engine's tools gain a `skills` artifact with `.open(name)` and
`.close(name)`. Which are open is read back from the history's `skills.open(…)` and `skills.close(…)`
tool lines when the engine is made.

```
# Skills
## Available skills
[
	brief: Answers in as few words as will do.
]
## Open skills
### brief
Answer in one short sentence. …
```

**Prompt length.** `Inference` has `count(text)` and `window()`, by the model's own tokenizer (the oMLX
`/v1/tokenize` endpoint for glimmer; one token a word for the scripted model). The engine writes the
prompt, counts it, writes `Prompt length: 410 tokens of 1048576` in # Context, and counts again until
the number holds.

**Defaults.** An engine file may leave out `tools` (only reply), `skills` (none), `response` (`React`:
think, act), `format` (TOON). `Record` has `DEFAULTS`, raw values used for a key left out, so a pointer
default is read like a written one. Reply is always a tool.

**The chat app** (the app, not the engine crate). `app/settings.md` names the model: `base`
(`http://127.0.0.1:8873/v1`, oMLX), `model` (`Muse-Glimmer-1.5-30B-oQ4e-q4q8`), `reasoning`
(glimmer's `reasoning_effort`, low by default), `max_tokens`, `context` (the context length the
prompt is measured against: one of 32K, 64K, 128K, 256K, 1M, picked from a dropdown; 64K when nothing
is said; any other value is refused at `settings.md`). The settings page writes it and starts a
chat: `engines/{name}.md` with only a description and instructions. The chat page shows the history, and
beside it the rendered prompt (as it would be sent now, following what is typed), the template, the
system prompt and response, the inference, and the tools and skills. Each request makes a new
ReactEngine from the files; nothing is held in the server. A name is letters, digits, `-` and `_`.

The chat app is Rust (`lanes/chat`); the UI is picked when it is built, by cargo feature:
`--features topcoat` (HTML from a server, :8170) or `--features gpui` (a window). The GPUI build also
compiles to wasm (`trunk serve`, :8171): the whole app, engine included, runs in the browser tab and asks
oMLX with the page's fetch. The engine reads and writes through one seam, `Files`: the app folder on
disk, or in a browser the shipped files with the page's storage (localStorage) over them.

**The prompt** (the owner's template; text only, images and sound are sent apart):

```
# Instructions
You count down, one number in each answer, using the count_down tool. …

# Tools
The following are the list of tools
[
	count_down(number): Gives back the number one below the given number.
	reply(words): Answers the person with these words. Ends the task.
	notes: Keeps short notes for the person.
		.add(note): Adds a note.
		.show(): Shows every note.
		tags: The tags on the notes.
			.add(tag): Adds a tag.
]

# Skills
## Available skills
[
	brief: Answers in as few words as will do.
]
## Open skills
(none open)

# Quest
And the next one?

# Context
Now: 2026-12-19 17:52 EST
Prompt length: 410 tokens of 1048576
notes: 0 notes

# History
[person] Count down from 17 and tell me the two numbers after it.
[model] think ["17 given, so step down once"]
act [count_down(17)]
[tool] count_down(17) → 16
…

# Response Format
Answer with every key, in this order, each on a line of its own, written key [] … The keys:
- think: one short sentence on what you do in this answer
- act: the tools to call, in order, each written name(input); call reply(words) to answer the person …
Like this:
think []
act []
```

The quest is what the person said that started this request. It is also kept in the history, for the
requests after it, but not written twice in one prompt.

**Making an engine.** `ReactEngine::new(spec, inference, store, toolbox)` checks, then holds:
every tool or artifact the spec names is in the toolbox; the response has an `act` key. Its sections, in the
template's order: instructions (the spec's body), tools, quest (set by each `loop`), context (the time,
and each artifact's own words), history (the engine's messages, loaded from the store), response format
(the response's keys, written by the spec's format).

**The loop** (`loop(said)`), from the prototype:

```
quest = said; add said to history as person (written to the store; not repeated in this prompt)
for step in 1..=max_steps:
    ask:  prompt = the elements' parts, joined; words = inference.ask(prompt)
          parse(words) → answer, or ParseError
          on ParseError: if failures ≤ retries, add the words (model) and the error (engine) to history, ask again
                         else Stopped
    add the answer, written in the format, to history as model
    for each call in answer.act:      a call is written path(input): notes.tags.add(home)
        reply → return its input
        other → run it; its result or its error goes to history as tool
Stopped: no reply after max_steps
```

**The history file**, one message a line, written the moment it comes. A line holds only the role,
the words and when:

```
{"role":"person","words":"Count down from 17 and tell me the two numbers after it.","at":"2026-12-19T17:25:33-05:00"}
{"role":"model","words":"think [\"17 given, so step down once\"]\nact [count_down(17)]","at":"2026-12-19T17:25:33-05:00"}
{"role":"tool","words":"count_down(17) → 16","at":"2026-12-19T17:25:33-05:00"}
```

A broken line is refused with its file and line (`counter.jsonl:2: Input should be 'person', …`).

**Python to Rust.** Abstract class → trait. Pydantic model → struct (a field default → a `Default`).
`Literal[...]` → enum. Raising an error → returning `Err(Error::…)`. A record's class name → the
SQLite table name. The response's `Answer` is read by key name in Python; in Rust the build writes one
struct per response file (`Standard { think: Vec<String>, act: Vec<String> }`), so a key name is
checked when compiling. Python 3.14 and pydantic only; the rest is the standard library.

## Testing Decisions

- A good test drives the engine as the app will: files on disk, a scripted model, a said line in, a reply
  or a stop out, and the history file afterwards. It does not look inside the engine's fields.
- **Seam 1, the engine:** `ReactEngine::new(…)` then `loop(said)`, with `Scripted` inference and a
  temporary copy of an app folder. Covers: a reply ends the run; a tool's result is in the history; a
  bad answer is sent back once and then answered; two bad answers stop it; JSON and TOON give the same
  reply; a second engine made with the same name reads the history back; the history file is made when
  absent; each message is one line of role, words and time; a broken history line says its line; an
  artifact's tool and a nested tool are called by their paths.
- **Seam 2, reading:** `Reader::read(kind, name)`. Covers: a broken file is refused with its file and
  line (a value of the wrong kind, a key that is not a field, a pointer to a missing file, a tool the app
  does not have); the SQLite reader gives back the same `EngineSpec`, response included, as the
  Markdown reader.
- The format round trip (every format reads back what it writes, a comma in quotes stays one value) is
  tested at the `Format` trait, since a response is only ever as good as that round trip.
- Prior art: the archive's `every_format_reads_back_what_it_writes` test (`dry-learn-arch`
  `response.rs`) and engine-rs's `only_the_first_of_several_answers_counts`. Python tests use the
  standard library's `unittest`, so the only package stays pydantic.

## Out of Scope

- A server, channels, a queue or listeners: the engine is run once per request by whoever calls it.
- Images, sound and other inputs that are not text: sent to the model apart from the prompt's text.
- Memory, examples and task state as sections of their own.
- Tools written in Markdown (the 2026-12-15 engine-files spec): tools here are code, written by macros.
- Keeping an artifact's state between requests: an artifact lives as long as the app's toolbox.
- Tools that take more than one text input.
- Writing to SQLite; only reading is abstract. Storing messages in SQLite.
- Values other than text (numbers or yes/no inside a response).
- Removing a failed answer from the history once the retry works (12-factor factor 9).
- Answers in the other format than asked.

## Further Notes

- The owner's words for each decision are on the model page, `lanes/model/imagined.js`, under
  `engine` and `response`.
- A tool the app does not have is refused with the file only, not the line: tools are checked when the engine is made, after reading.
- Choices made while writing, not yet confirmed by the owner: the metadata uses `---` front matter; a
  tool call is written name(input); a failed answer and the engine's note stay in
  the history; the response file has no front matter, its whole text being its keys.
- The issue tracker is not set up for this project, so this spec is a file here rather than an issue.

### The first built-in tools: theme

The app's state holds its themes and the one it shows. The artifact `theme` reads them and picks
another: `theme.current()`, `theme.list()` (each theme with its variations), `theme.apply(name)`
(keeps the variation when the theme has it, else its first) and
`theme.apply_specific(name, variation)`. A name not there is refused with the names that are. The
tools change only a plain `Themes` object, filled from the look shown before each request; once
the request is over the app shows what was picked with `set_preferences`, so it is kept and stays
at the next start. The prompt's # Context says the theme shown. The shipped `chat` engine names
`tools: theme`, and so does every chat started from the strip.
