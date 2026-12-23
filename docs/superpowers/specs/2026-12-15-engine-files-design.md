# Engines and tools, written in Markdown

Proposed 2026-12-15. Nothing here is built. Branch `dev/glass`.

In the owner's words: "everything should be user configurable rather than
writing code. I would want to write it as an MD file, and the parsers around
to reflect that within the app."

## The design in five lines

- An **engine** is one Markdown file: what it is for, its prompt, and the
  names of its tools.
- A **tool** is one Markdown file: what it is for, what it takes, and what it
  runs.
- A **run** is what happened when an engine was asked something. It is plain
  data, saved as JSON after every step.
- Rust has one engine module with three functions: `read`, `want`, `hear`.
  No engine has Rust of its own.
- A new engine, a new prompt or a new tool needs no Rust and no rebuild. A
  new *way for a tool to run* does.

## Where things stand

| In the app today | Written in |
|---|---|
| themes, the frame, elements, objects, components, pages | files |
| a page's routes (`## api`): an app tool under a new name, some of it fixed | files |
| the 9 tools (`tools.rs`) | Rust |
| what fills a live place (`live.rs:21`) | Rust |
| an engine, a prompt, a model | nothing yet |

The archived app did have engines. Its spec was already a folder of files, but
23 of its core files, about 13,500 lines, sat around that folder: phases,
goals, alerts, artifact kinds, answer formats. Most new behaviour meant new
Rust. This design keeps the files and leaves those parts out until one is
needed.

## The files

```
engines/helper.md          ships with the app
tools/add-project.md       ships with the app
state/engines/<name>/      the person's own, read while the app runs
state/tools/<name>/
state/models/<name>.md     the person's own; no model ships
state/runs/<engine>/<id>.json
```

A file's name is its name. A tool may be used by any number of engines, so
tools are files of their own and an engine only names them.

### An engine

```markdown
Helps with whatever the person asks, with the tools it has.

## model
- local

## tools
- add-project
- run-tests
- ask-reviewer

## instructions
You are the helper. You do what the person asks, with your tools, and say
plainly what you did and what you did not.

## Scope
- Change only what the person names.
- Never claim what you did not see.

## Done
A reply: what was asked, what was done, what is not done.
```

- The first words say what it is for. The person sees them in a list, and
  another engine sees them when it may call this one.
- `## instructions` comes last. Everything under it, headings included, is the
  prompt exactly as written.
- `## model` may be left out: the engine then uses the one the preferences
  pick. With none picked, the app says so and runs nothing.

### A tool

```markdown
Keeps a project, so it shows on the home page.

## data
- title: text
  - hint: What it is called
- about: text, optional
  - hint: One line saying what it is
- uses: list
  - hint: What it is made with, commas between

## call
- app: save-data
  - place: projects
  - values
    - title: {title}
    - about: {about}
    - uses: {uses}
```

This is the grammar `ui/` has already: `## data` is an object's, word for
word, `{title}` a component's, and the fixed lines a page's `## api`.

A tool calls one of three things:

| `## call` | Does | Example |
|---|---|---|
| `- app: save-data` | calls one of the app's own tools, some of it fixed | above |
| `- command: cargo test {named}` | runs a program on this machine | run the tests |
| `- engine: reviewer` | asks another engine, gives back its reply | get a review |

One tool has three callers, all through `tools::call`: an engine, a button on
a page (`- call: add-project`), and the terminal (`dry --call add-project`).

### Against the Open Agent Specification

The owner's reading is right: that standard's `Agent` (26.3.1) is a system
prompt, a model and tools, and its files must not hold code. Ours map across:

| Open Agent Spec | Here |
|---|---|
| `name`, `description` | the file's name, its first words |
| `system_prompt` | `## instructions` |
| the model's configuration | `## model`, a name; the address is in `state/models/` |
| `tools` | `## tools`, names |
| a tool's `inputs` | `## data` |
| `requires_confirmation` | `- confirm: yes` |
| `human_in_the_loop`, `transforms`, `toolboxes`, `outputs` | not in the first version |

Their format is JSON or YAML. Reading or writing it can be added as a
conversion to the same `Engine` value, when there is a file to bring in.

## The engine module

In `crates/core`, so it knows no window, disk, network or clock.

```rust
impl Engine {
  /// An engine from its file, checked against the tools there are.
  pub fn read(name: &str, text: &str, tools: &Tools) -> Result<Engine, Vec<String>>;
  /// What the run waits for now.
  pub fn want(&self, run: &Run) -> Want;
  /// The run after it hears something.
  pub fn hear(&self, run: &Run, heard: Heard) -> Result<Run, String>;
}

pub struct Run   { engine: String, asked: String, steps: Vec<Step>, reply: Option<String> }
pub struct Step  { call: String, with: Value, allowed: Option<bool>, came_back: Option<String> }

pub enum Want  { Model(Prompt), Person(Call), App(Call), Command(Vec<String>), Engine(Call), Nothing }
pub enum Heard { Answer(Answer), Allowed(bool), CameBack(String) }
```

In Java terms: `Run` is a record, `Want` and `Heard` are sealed interfaces,
and `hear` returns a new `Run` instead of changing the old one.

**What a caller must know**, all of it:

1. Do what `want` says, give the result to `hear`, save the run, repeat until
   `Nothing`.
2. `hear` refuses anything that was not waited for, and the run stays as it
   was.
3. `want` only reads: asked twice, it says the same.

**What it hides:** building the prompt, checking that a tool is one of the
engine's and has what it needs, filling `{title}`, when the person is asked,
and what a wrong answer turns into.

**Wrong answers are steps, not errors.** An unknown tool or a missing value is
recorded with the reason as what came back, and the model is asked again. It
then sees its own mistake. There is no limit on steps (owner's rule); the
person can stop a run.

### One run, as it goes

```
the file ── read ──► Engine

asked ──► Run ── want ──► Model ............... its answer ──┐
           ▲              Person .............. yes or no    │
           │              App, Command, Engine  the result   │
           │              Nothing: done, the reply           │
           │                                                 │
           └── saved ◄── hear ◄──────────────────────────────┘
```

The prompt is built again from the run at every step: the instructions, the
tools, what happened so far, what was asked. Nothing else goes in, and the app
can show it word for word.

### What was checked

A throwaway program read the engine above (without `## model`), its three
tools, using the real `outline.rs`, then ran ten steps with a scripted model.
Before every step it turned the run into JSON and read it back. Its files said
`## takes`, `## runs` and `about` where this page now says `## data`, `## call`
and `hint`.

| Checked | Result |
|---|---|
| tool files through today's reader, unchanged | 3 of 3, no problems |
| the engine file through today's reader | 5 problems: it refuses prose in a section |
| the same file, cut at `## instructions` first | no problems, reader unchanged |
| a misspelt tool name | `engines/helper.md, line 5: run-test: no tool by that name (add-project, ...)` |
| an unknown tool, then a missing value, from the model | both came back as steps; the run went on |
| app, command and engine tools | each wanted the right call |
| the run read back from JSON | wanted the same thing every time |

It did not use a real model, run a real command, ask a person, or open a
window.

## Seams

A seam is real when at least two things plug into it.

| Seam | What plugs in | |
|---|---|---|
| where state is kept (`Store`) | files, a database, the browser | there today |
| what answers a prompt (`Model`) | a scripted one, a model server | new, real: both are in the plan of 12-06 |
| how a tool runs | a fixed list in Rust | not a seam; the compiler then finds every place a fourth way must be handled |
| an `Engine` trait, one type per engine | nothing | not built: engines differ only in data |

## Where Markdown stops

Markdown says **what**. It never gets `if`, loops or sums, because then it is
a programming language with no debugger. There are two places for logic:

- **Judgement goes to the model**, as words in `## instructions`.
- **Exact logic goes in a program**, run by a `command` tool. A script in any
  language, owned by the person, described by its tool file.

The second point keeps the owner's earlier rule (11-27) that a tool is a code
file that can be shared: the script is that file, and the Markdown is its
description.

## Commands run with the person's rights

A tool file can run any program, so a file that names a command is as powerful
as a script. The rules:

- **No shell.** The command is split at its spaces, and `{named}` is one whole
  argument. In the check, `records; rm -rf /` became one argument: the words
  of a test name, not a second command.
- **A value may not start with `-`.** Otherwise a "test name" of
  `--config=...` is read by `cargo` as an option, and can run other code. The
  throwaway program did not stop this; the real one must.
- **The person is asked before each call**, unless the file says `- confirm: no`.
- **An engine cannot give itself a tool.** An engine or tool saved while the
  app runs waits to be confirmed, as a changed page does now.
- **A run that was cut off does not repeat its tool.** On opening, a step with
  no result gets "stopped before it answered; it may have run", and the model
  decides. Without this, a restart would run the command twice. A step still
  waiting for the person is asked again.
- In the browser there are no commands. A tool that cannot run here is left
  out of the prompt, and the engine's page says which and why.

## What changes in today's code

| Where | Change |
|---|---|
| `core/src/ui/outline.rs` | moves up to `core/src/`: it is no longer only for the UI. Not edited |
| `core/src/ui/check.rs` | `called` and `sent` are shared with tool files |
| `core/build.rs` | checks and carries in `engines/` and `tools/`, as it does `ui/` |
| `app/src/describe.rs:16` | a tool's name is `&'static str`; one from a file needs `String` |
| `app/src/tools.rs:34` | `list` is desktop only; an engine in the browser needs it |
| `app/src/tools.rs:46` | `call` looks for a tool file too. Its interface stays the same |
| new `core/src/engine.rs`, `core/src/tool.rs` | the module above; a tool's file |
| new `app/src/runs.rs`, `app/src/model/` | does what `want` says; the two models |

A tool file may not take the name of an app tool, as a saved theme may not
take a shipped theme's.

## What was compared

1. **A Rust type per engine, behind a trait.** Each engine would repeat the
   loop, and a new one needs a build. Deleting the trait loses nothing: no two
   engines behave differently except by their prompt and tools.
2. **Everything in Markdown, steps and conditions too.** Most configurable,
   but every edge case of a language becomes ours, and a wrong file fails
   halfway through a run instead of when it is read.
3. **Engines as data, one loop, three ways to run.** Chosen. The cost: a
   fourth way to run, such as calling a web address without a program, needs
   Rust.

Pi makes the same cut, a small loop with everything else outside it, and also
has no step limit. It differs in two places: its new tools are TypeScript
extensions, where ours are Markdown over a program; and it never asks the
person, where we do for commands.

## Left out, and where each would go

| Later | Fits as |
|---|---|
| skills | a file the engine names; its first words go in the prompt, and a tool opens the rest |
| alerts ("every morning") | a file that says when, which engine, and the words it is asked |
| live views (open files, a page) | one more part of the prompt, read fresh at each step |
| shortening a long run | a change to how the prompt is built; `Run` keeps every step |
| phases | a second engine, called as a tool, until that proves too little |

As far as can be seen now, none of these changes how `read`, `want` and
`hear` are called.

## Calls Claude made (the owner can overturn any)

- dry's own section style for engines, not the `---` header other agent files
  use, so every file in the app reads one way.
- Commands ask by default; app tools do not.
- An engine that can reach itself through its tools is refused when read, as a
  component inside itself is.
- The three UI tools (`save_ui`, `confirm_ui`, `discard_ui`) take a kind
  already: object, component or page. Engine and tool become two more kinds,
  not six more tools.

## Open

- **How the model writes its call** (open since 12-06). Either the model
  server's own tool calls, or a text format of ours in the prompt. Claude
  recommends the server's: models are trained on it, and our tools are
  already described in its shape. The cost is that the server then words the
  tools part of the prompt, so that part is not seen exactly as sent. The
  choice sits behind `Model`, so it can change without touching the engine.

## Order, one cycle each

1. **A tool file that runs an app tool.** `dry --call add-project '{...}'`
   keeps a project, and `dry --tools` lists it. No model needed.
2. **An engine file, read and checked.** `dry --engine helper` prints the
   exact prompt.
3. **The loop with a scripted model**, the run saved after each step, carried
   on after the app is closed halfway.
4. **A real model** behind the same seam.
5. **Command tools**, with the person asked.
6. **Engine tools.**
7. **Saving engines and tools while the app runs**, with confirmation.
