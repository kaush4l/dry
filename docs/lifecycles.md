# Life cycles

How each thing in this app begins, changes and ends, and which file or line you edit to change that.

Three things to know first:

- **A record** is a text file. The lines between two `---` at its top are its settings, one `name: value` on a line; the text under them is for the model. A name the app does not know is refused.
- **Shipped and kept.** The app brings its own files, compiled into the program: after you edit one, build the app again. When you change such a thing inside the app, a copy of yours is kept and is read instead. From then on, editing the shipped file changes nothing for you until your copy is gone.
- **Where yours are kept.** On a computer, in `state/`, in the folder the app starts from (the agents in `state/chat/`). In a browser, in databases that the browser keeps: there you have no file to open, so use the app's pages, or edit the shipped file and build. A page served by your own computer, and paired as its remote control, is the exception: its agents and chats are that computer's, in its `state/chat/`, the same on every device, and the browser keeps no copy of them ([told.rs](../crates/engine/src/store/told.rs)).

## What you see of it

Every state is said in one way, wherever it is shown. Under the list of pages, on every page, stands the app's own state, and under that a line for each thing that runs, what needs you first. A press opens it where it is worked on.

| the app says | when | a press |
|---|---|---|
| **No model yet** | none is connected: nothing can answer | opens Models |
| **Ready: muse** | nothing runs, and this model would answer | |
| **At work** | a chat, a task, an engine or a program is at work | |
| **far needs its key**, **fm waits for your yes** | the model is picked, and cannot be asked until then | opens Models |
| **1 needs you** | something asked you, a task went wrong, or a model said nothing for long. (An engine or a program that failed is marked so on its own line, and not counted here.) | |

A thing that runs is in one of five states ([running.rs](../crates/app/src/running.rs)): needs you, at work, waits, failed, ended. While a model is asked, its line says which moment it is, with a clock that goes on ([moments.rs](../crates/app/src/moments.rs)). A chat and a task say it in the same words:

| it says | what goes on | what you can do |
|---|---|---|
| takes its next step | the app puts together what the model is sent, and asks its server how long that is (5 seconds at most) | stop it |
| in line for muse · 4 s | another request is answered first (section 2) | stop it, or set how many its server answers at once |
| waits for muse to answer · 9 s | it was sent, and nothing came back yet | stop it |
| muse is thinking · 12 s | thoughts come; the last of them stand under it | stop it |
| muse is writing · 3 s | words come; the last of them stand under it | stop it |
| runs terminal.run · 40 s | a tool runs; under it, what it was given | stop it |
| waits for you | a yes, or an answer, is needed | answer |
| nothing from muse · 2 min 5 s | for two minutes nothing was heard | try again, or stop |

All of it goes on while you look at another window: on a Mac, where the system slows down an app whose window is covered, this one asks not to be slowed (`keeps_its_pace` in [host.rs](../crates/app/src/host.rs)). The Mac itself may still go to sleep, and then the work waits.

What you do yourself shows at once: a change is on the page before anything is sent, one that is refused says why where you made it, and one that needs time (to connect, to start a machine, to fetch a model) says that it is at work until it is done.

## 1. An agent

An agent is a folder, `agents/{name}/`: `agent.md` (who it is), `memory/` (its notes: `MEMORY.md` about the work, `USER.md` about you), and `history.jsonl` (the chat, one message on a line).

```
 make or duplicate ──► there ──► answers requests ──► there
                       │  ▲
                       │  ├── change: agent.md is written again
                       │  └── clear: the chat goes, the rest stays
                       └── delete ──► gone
                                      (a shipped agent is back as shipped)
```

- **Starts:** you make or duplicate one on the Agents page. A duplicate has no chat and no notes. The app ships three: chat, builder and developer.
- **Changes:** a change is checked first, and a bad one is refused. It counts from the next request.
- **Kept:** all three parts, until you delete the agent. Clear removes only the chat, not the notes.
- **Ends:** with delete. Clear and delete are refused while the agent works, and delete while a mission has somebody of that role at work. An agent can make, change and remove another one too, and you are asked: section 8.

| to change this | edit this |
|---|---|
| what it is told | the text under the second `---` in [builder/agent.md](../crates/chat/shipped/agents/builder/agent.md), or the Agents page |
| what it can do | its line `skills:`; with `tools: by skill` each skill brings its own tools, by the line `tools:` in its file |
| whether it keeps notes | its line `memory: on` |
| how often it may retry an answer that cannot be read | "Second tries" on the Agents page, or its line `retries: 5` |
| what a new agent starts with | [agents.rs](../crates/chat/src/agents.rs) |

Delete leaves the agent's work folder in the Linux machine. A new agent whose folder already has files takes the next free one, `dev/ada-2`. That is looked at when the agent first works in the machine, or when you open its chat while the machine runs; no machine is started for it.

**Gap:** `max_steps`, `format` and `response` have no place on the Agents page; only the file sets them.

### One that is a program with its own tools

`engines/coder.md` has the one tool `its-own`: the person's own claude as in a terminal, with its tools, their settings and
their sign-in, in a folder they pick. The same run as any other; only who does the calls is another.

```text
  start: folder, mode (one of the program's own, asking is the first), its model
     └─► one process, open for the whole run (agent/src/session.rs)
  person's words ─► its input ─► thought, words, calls ─► the run's turns
  it wants leave for a call ─► the question, to the letter ─► yes or no ─► its input
  words in the middle ─► read after the call it is at        stop ─► the process and all it began are ended
  at rest: "Open in a terminal" ─► claude --resume <id> in the same folder ─► ended ─► the run goes on from there
```

Dry's folder limits do not hold it, so only the person or a remote control starts one or says anything to it. Its mode
that skips every question is not offered, and refused by name. The questions go through its input and output, not through
dry's server of tools: a person may answer after a day, and a call to a server is given up before.

## 2. A request

A request is all that happens between your message and the end of the answer. The prompt is everything the model is sent.

```
 you send ──► prompt built ──► model answers ──► calls tools ──► results kept
                   ▲                 │                               │
                   └─────────────────┼───────────────────────────────┘
                                     └──► replies ──► Replied
 at any point:  Stop ──► Stopped     an error ──► Failed
 an answer that cannot be read, after its retries ──► Unread
```

- **Starts:** you send words, or press a button in a reply that speaks for you. A model must be connected. The Chat page runs one request at a time.
- **Goes round:** the prompt is built new each time: who it is, its tools, its skills, what is open, how it answers, what was said before, what you asked, its goal, what is done so far, and what holds now. There is no limit on rounds unless the agent has one.
- **Asks you:** a tool that writes to the app waits for Allow or Refuse. Stop counts as no.
- **Stop** ends the waiting at once, and the command that runs in the Linux machine. A program that thinks for the agent ends too, with all it started. A program the agent started to run on its own goes on.
- **Waits in line** where more ask one server than it answers at once: 1 on this computer, 4 elsewhere, until you set it. First what you said, then the super agents, then whoever works for them in turn, an answer each. One that was passed over 8 times goes next. A request that was stopped keeps its place until the server is done with it, on a computer. Waiting is no sign that something is off, and no part of the ten minutes an answer may take. (Measured with a model of 30 billion on this computer: with two chats in turn, the server kept what it had read of each, so nothing is gained by letting one go on for several answers.)
- **Kept:** each message, as it comes, in the agent's history. How the request ended is its last line.
- **Ends** as one of the four states of `RequestState` ([state.rs](../crates/chat/src/state.rs)): Replied, Stopped, Unread, Failed. A request with none was cut off, for example by a closed page. It does not go on by itself.

**What the prompt holds, and what leaves it.** The model writes itself a goal, and opens and closes what it needs; the engine keeps its last calls, a line each, and lets the older ones leave. No prompt is longer than its share of what the model can read. How that is reckoned, and what was measured: [context.md](context.md).

```
 you ask ──► goal.write(what is to be there), skills.open(files) ──► works ──► reply
                │  # Goal stands in every prompt                        │         │
                │                              older calls leave ◄─────┘         ▼
                └─ written again with what must not be lost            goal cleared, all closed
```

- **The goal starts** in the model's first answer, with `goal.write`, beside the skill it opens. A question that needs no tool is answered at once, without one.
- **Its tools come with its skills,** and go with them: see section 4.
- **It stays** while a reply ends with a question. The next prompt then says that it is from before.
- **It ends** with the reply that reaches it: every open skill and file is closed, and what was done leaves the prompt. What was said stays there. The model cannot clear it by itself: one that did, and saw nothing of its work, did it all again. An agent that works for another ends its goal with each reply.
- **Compaction** (making the history short by asking the model for a summary) is only the last way: when much has left the prompt and the model wrote no goal though it was asked for one, or has no tools.
- **Kept:** nothing is erased from the kept history. The model reads any of it again with `history.read(number)`, of the skill `look-back`.

**Its numbers and sentences are a file,** `cycles/request.md`. Yours goes over the one that ships: on a computer `state/chat/cycles/request.md`, with only the lines you want otherwise. It counts from the next request on, without a restart. The tables are below.

| to change this | edit this |
|---|---|
| how much of what the model can read a prompt may fill | `prompt: 73` in [cycles/request.md](../crates/chat/shipped/cycles/request.md) |
| how many of its last actions the model sees at the most | `actions` in the same file |
| what the model is asked for a summary | the text under the second `---` in the same file |
| how many rounds are allowed | a line in the agent's file: `max_steps: 40` |
| the form of an answer | [React.md](../crates/chat/shipped/responses/React.md) |
| which model | the chip with its name, on the Chat page |
| how much it can read | the page Models, its Settings, "How much it holds" |
| how many requests its server is sent at once | the page Models, under Thinking, "Answers at once" |
| who goes first in the line | `Rank` in [line.rs](../crates/engine/src/inference/line.rs) |

The chat page says under the last message how the request ended, when it failed or was stopped.

### cycles/request.md

A key left out is as it ships. The whole file is refused when it has a key that is not here, a number out of its range, or a sentence that lost its `{…}`: then what ships is used, and the chat says so above the box, with the line.

| key | ships as | range | what it does |
|---|---|---|---|
| `prompt` | 73 | 40 to 90 | percent of what the model can read that a prompt may fill |
| `answer` | 24 | 5 to 50 | percent of it that an answer may take, where the model's own `max_tokens` is not less |
| `result` | 15 | 2 to 50 | percent of it that any one message may have in the prompt; a longer one is cut, and says how to read the rest |
| `history` | 20 | 5 to 80 | percent of it that what was done keeps, its calls and what they gave, whatever is open; it has all that nothing else takes |
| `goal` | 12 | 2 to 30 | percent of it that a goal may take; a longer one is not written |
| `actions` | 5, 10 from 32768, 15 from 131072 | 1 to 1000 | the most of the last calls that stand in the prompt as lines; what the model has not read yet stands there above it. By the size of the window: 10 from 32,768 on |
| `short` | 300 | 50 to 5000 | the most letters of a call in its line |
| `choice-at` | 50 | 0 to 100 | percent of what a prompt may have from which the model is told how long it is and what it could close |
| `shorten-at` | 80 | 50 to 95 | percent of it that is taken by what the history cannot take, from which the model is told to close something |
| `keep-last` | 6 | 2 to 50 | how many of the last messages are never summed up |
| `worth` | 10 | 1 to 50 | percent of what the model can read that has left the prompt with no goal for it, or no summary is asked for |
| `whole` | 12 | 1 to 100 | how many of the last messages stand whole in the prompt, where there is room |
| `long` | 800 | 100 to 20000 | the most letters of an older one that was said |
| `named` | 4 | 1 to 20 | how many of the things that could make room a refusal names |
| `same` | 3 | 2 to 20 | how often running a call gives the same before the model is told so; and how often running one answer with no call may come before the request ends |
| `looks` | 10 | 3 to 100 | after how many looks at files or at the app, with no change that worked in between, the next change is asked for; and again after as many more. It ends nothing |
| `renew-at` | 25 | 5 to 1000 | after how many answers of one session its goal is asked for anew; with that goal the next session begins. Not written after as many more, it is begun anew all the same |
| `renew-full` | 60 | 10 to 90 | the same, once the session fills so many percent of what the model can read |

| key | what it does | must have |
|---|---|---|
| `instructions` | how much of an agent's own instructions is sent: `whole`, `short` (the first sentence of each paragraph) or `bare` (only its description). By window, as `actions` | |
| `tools` | how much is told of a tool that stands in every prompt: `whole`, `short` (its first sentence) or `bare` (its name and arguments). What a skill brings is told whole | |
| `reply-alone` | `on`: a reply written beside other calls is sent back, so that the model reads what they gave first; not twice running. `off`: it goes to you | |
| `unread` | said when an answer could not be read | `{error}` |
| `no-tool` | said when an answer calls nothing | |
| `same-again` | said after "The same call gave this same result 3 times, and nothing new came in between." | |
| `change-now` | said after `looks` looks with no change | `{count}` |
| `not-read` | said when a reply is sent back since it stood beside other calls | `{calls}` |
| `own-result` | said when the model wrote a result of its own after a call: the call is made, what it wrote is left out | |
| `half-full` | under # Now from `choice-at` on, while something is open | `{tokens}` `{most}` `{open}` |
| `nearly-full` | the same, when what is open fills the prompt | |
| `first` | under # Now in the first prompt of a request, for an agent whose tools come by skill: what it can do | |
| `first-tools` | the same, for one whose tools always stand there | |
| `begins` | under # Now while there is a goal and nothing is open | |
| `is-open` | under # Now in the prompt after a skill was opened | `{opened}` |
| `goes-on` | under # Now after calls that gave something | |
| `old-goal` | under # Now while the goal is from before your last words | |
| `ask-goal` | under # Now when calls leave and there is no goal | |
| `leaving` | under # Now when the next answer lets a call leave that came after the goal was written | |
| `made-room` | under # Now, once, after the engine closed something for what was to be opened | `{closed}` |
| `needs-value` | said when a call lacks a value, or one is of the wrong kind; it is not made | `{what}` |
| `beside` | how to answer, where the model's server is given the tools as tools | |
| `talks` | how to work, for a model that is held open in a session | `{reply}` |
| `renew` | said in a session at `renew-at` or `renew-full` | |
| `direction` | said with what you say while the work goes on, until the goal is looked at with it | `{said}` |
| `not-heard` | said when a reply was written while you said more: it is sent back once | |
| `cut-off` | said when an answer was longer than it may be; none of it was done | `{most}` |
| `no-room` | said when what was to be opened does not fit | `{what}` `{needs}` `{free}` `{filled}` |
| `text` | under the second `---`: what the model is asked for a summary. `{summary-so-far}` is empty the first time | `{summary-so-far}` `{messages}` `{asked}` |

**What stays in code, and why:**

- The order of the steps. There is no line for it: one that could not be followed would only pretend.
- That there is no limit of steps. An agent may have one of its own, `max_steps`, and its `retries`.
- How a call is written and how its result is told, since the program reads that back. So do "In place of the first 42 messages" and "The same call gave this same result": how far a summary goes, and what a call really gave, are read from them.
- The order in which a prompt that is too long is made shorter: the history, then what is open, then what artifacts say, then the goal and your words. And the order in which something is closed for what is to be opened: the skill used longest ago, the file touched longest ago, then calls down to 5.
- That a kept file of yours may still have the keys `actions-least`, `think`, `no-goal`, `goal-before`, `goal-cleared`, `only-last`, `choice`, `leaves`, `hold-reply` and `held-back`: they say nothing any more.
- Three letters to a token where the model's server does not count: a guess that has to be on the safe side.
- The sandbox, and what you are asked.

Where the chat's data is a database (in a browser always), there is no file to open. There, as anywhere, one value is changed by its address, by an agent or by you: `--call set '{"address":"request#shorten-at","value":"70"}'` (section 8).

**The other engine.** Home, the command line and a phone's instances have an engine of their own (`engines/{name}.md`), which does not read this file. Where it has the same number, its own file says it with the same word:

    ## request
    - shorten-at: 75
    - long: 2000

These two are what counts when they are left out; the ranges are as above. An instance keeps the engine it was started with, so a change counts for the next one. This engine keeps no last messages beside its notes, so it has no `keep-last`. The most that any tool gives back (48 KB) is no number of an engine: tools and terminals on another machine keep to it too.

**All that is yours, in one folder.** On a computer, make a folder `personal/` where the app starts from. While it is there, what you write is read from it and written to it: `personal/engines/`, `models/`, `themes/`, `pages/`, `objects/`, `components/`, `words/`, `pets/`, `keys.md`, `prompt.md`, and what the agents of the chat are made of, `agents/`, `roles/`, `skills/`, `artifacts/`, `responses/`, `cycles/` and `tools/`, each named as it would be in `state/`. One by the name of an engine, a page, a theme, a word, an agent, a role, a skill or a cycle that ships stands in its place, and once it is removed the shipped one is back; Settings → Every part says of each whether it is shipped, changed or yours. The pages under `settings/`, the components, the objects and the pets that ship are not replaced. The memory is in it too, in `personal/state/`: the runs with their history and folders, the chats, what is set. A `state/` from before goes on being the memory until you move it, with the app closed: `mv state personal/state`. What you wrote and is still in the memory is read as well; where both have a file, the one in `personal/` counts. Git ignores `personal/`, so what ships is only ever the default; nothing in the code names anything of yours. No agent's file tools reach it, and `--copy-to` copies the memory alone. An engine names the servers whose tools it uses, and the program can stand there as well:

    ## mcp
    - maker: /the/whole/path/personal/tools/maker
      - tools: build, look

You are asked before such a program is started, once for each run. `tools: *` offers all it has.

**A tool of your own is a file**, `personal/tools/bins.md`, and no code:

    ---
    description: When the bins of a street are emptied.
    takes: street, kind?: paper | glass
    runs: grep "$street" ~/bins.txt | grep "$kind"
    does: looks
    asks: once
    ---
    Give the street as it is written on its sign.

`runs` is a shell command, and each thing the tool takes is a variable of it: what a model gives is never read as a part of the command. In its place `server: /the/path/of/a/program`, with `tools:` and `passes:` as above, starts an MCP server; an engine then names it by its name alone, `- maker` under `## mcp`. A server under `## mcp` with the line `ends: when-done` is ended, with all it started, once the run has answered; what is said next starts it anew. An agent or a role of the chat has the tool by its line `tools: bins`; on a paired device the dashboard shows what a tool said last (`/v1/own-tools`), and nothing is run from there; an instance's engine calls a command by `app.run-tool`. You see the whole command and what it is given before it runs the first time; a yes counts until the file is changed (`asks: always`: for that one time). It runs in a folder of its own, `own-tools/bins` in the memory, with the few plain variables and those that `passes` names, and a stop ends it with all it began. Who may use it is in the rights like any tool, and one that somebody names is not taken away.

With `shows: dashboard` what a command that needs nothing told says stands on the dashboard, with when it was looked at; the first press there lets it run, and `every: 30` has it looked at again each half hour while the app runs.

**What a run took** stands on the dashboard under Runs, for the last six: how it stands, the model it asks, the time its model and tools worked (not what it waited for you), its answers, its tool calls, how many failed, and its tokens. Start two runs with the same first words and another model each to compare them.

## 3. A list, and what shows that it is made

An agent of the Chat page has a goal and no list. Who works for a mission has one: the super agent its ideas, a lead its steps. One form for both, in the mission's file.

```
 - [.] 1. A page with the timers: from "pick green or black"     [.] open ──► [>] at work ──► [x] made
   - seen when: says(python3 test.py): OK                                       │   ▲
   - size: small, about 12 calls                                                ▼   │ planned anew
   - needs: 2                                                                 [!] stuck
```

- **Ticked by the code** where "seen when" is one that it can look at itself, in the folder:

  | it says | it holds when |
  |---|---|
  | `says(python3 test.py): OK` | the command ends with exit 0 and writes this |
  | `ran(python3 test.py)` | the command ends with exit 0 |
  | `exists(README.md)` | the folder has such a file |
  | `holds(index.html): <h1>` | this stands in the file |
  | `lines(app.py): 200` | it has no more lines than that |
  | `looked(390)` | the page was looked at that wide, and nothing was wrong with the look |
  | `not …`, `… + …` | the other way round; both |

- **Any other sentence** counts as said, not as seen, and is told so.
- **Kept:** in `missions/{name}.md`, where you may write too: a line of yours that is none of these stays as it is.

| to change this | edit this |
|---|---|
| the form of the list | [list.rs](../crates/chat/src/mission/list.rs) |
| what the code can look at | [shown.rs](../crates/chat/src/mission/shown.rs) |

**An agent's phases are gone,** with their checklists. An agent of yours that has them in its file still opens: `phases:` does nothing. One that was to wait for your word after a phase (`ask:`) does not start, as it would now go on without it. The Agents page says so, with a button that takes the lines out. A chat you had with the shipped agent `lead` is there as an agent of your own.

## 4. Skills and artifacts

A skill is a page of advice for the agent. An artifact is a named set of tools and skills that an agent is given in one word.

```
 skill in `skills:`   listed ──► open ──► closed      the agent opens and closes it
 skill in `always:`   in every prompt, whole          it cannot be closed
 artifact             gives its tools and skills for as long as the agent names it
```

- **Starts:** with a line in the agent's file, or in the file of an artifact it has.
- **On request:** the model sees only a skill's one-line description, with what opening it takes, until it opens it, by `skills.open(files)` or by a call of a tool that the skill brings. Where there is no room for it, what was not used for the longest time is closed first; where that is not enough, the model is told the numbers.
- **Its tools:** the skill's line `tools: files, terminal.run`. For an agent with `tools: by skill` they stand under the skill's text while it is open. Any other agent has only the tools of its own file, in every prompt.
- **Kept:** that a skill is open is read from the history, so Clear closes it.
- **Ends:** the goal it was opened for is reached (section 2), the agent closes it, or you take its name off the line. Without a goal it stays open over later requests.
- **Gone, or not readable:** an agent that names such a skill or artifact works without it. The Agents page says so under Needs attention, and the name stays switched on in its row until you turn it off or its file is back.

| to change this | edit this |
|---|---|
| what a skill says | its file, such as [change-code.md](../crates/chat/shipped/skills/change-code.md) |
| what is always in the prompt | the agent's line `always: write-code` |
| what may be opened | the agent's line `skills: files, change-code, design` |
| which tools a skill brings | the skill's line `tools: files, terminal.run` |
| what an artifact carries | [workspace.md](../crates/chat/shipped/artifacts/workspace.md): `tools: files, terminal, preview` |
| add a shipped skill | a new file there, and its line in the list `SHIPPED` in [kept.rs](../crates/chat/src/kept.rs) |

**Muddle:** the code says "artifact" for two things: a set of tools written in code (named under `tools:`) and a set made by a file (named under `artifacts:`).

## 5. An agent that another one made

Agents make others for a mission alone (section 13). An agent of yours whose file has a line `team: ada`, from when an agent had a team of its own, still opens and works, when you ask it.

- **It has at most what its maker has:** its tools, its skills' tools, its artifacts, its models, its place and folder are cut to that, each time it works. One whose maker is gone is an agent on its own.
- **`team: may join`** in a file of yours: a lead can make a worker of that agent for a mission, where it has no more than the mission may. The artifact `team` is gone, and an agent that names it works without.

| to change this | edit this |
|---|---|
| what it is held to | [team.rs](../crates/chat/src/team.rs) |

## 6. Where an agent works

An agent's files and commands are in one of two places. You pick one for all in Settings, Permissions, and may pick another for one agent on its page.

```
 Permissions: Agents work in ─┐
 the agent: Works in ─────────┴──► the sandbox      a small Linux inside the app; it reaches nothing of yours
                                   this computer    ~/dry/dev/{agent}; a command can do all that you can

 a command on this computer:  asked for ──► you see all of it, and its folder ──► Allow ──► runs ──► ended
                                  │                                                 │         └─ Stop: ended now, with all it started
                                  └─ Stop: never runs                          Refuse: the agent is told, and goes on
```

- **Starts:** in the sandbox, until you choose otherwise. Where this computer is chosen for all and there is none, it is the sandbox; an agent whose own file names a place that is not here is refused.
- **More than one:** an agent can make itself another place with `env.create`, and works there from then on. A sandbox needs no yes. For this computer it asks you each time, and only if you let it on that page (*Agents may ask for this computer*, off at first).
- **Yours alone:** what is chosen for all, that switch, whether a command asks, and to stop or remove a machine.
- **Asked:** for every command, once a request, or never. A yes for a request holds for that one alone, until it ends: with two panes at work each is asked for itself, also where both are the same agent's. With *never* an agent may delete or send anything of yours, and you see it only afterwards. Files are not asked about: they cannot leave the agent's folder.
- **What goes on:** a server started there is listed under Running, with a button that opens it in your browser. It belongs to the folder it was started in, as in the sandbox (below): the folder has a port of its own, one that is free on this computer, and no other folder sees, reads or stops what runs there.
- **Ends:** a program ends when you stop it, and all of them when the app quits. The files stay.
- **Not here:** a page in a browser has no computer to give, and says so.

| to change this | edit this |
|---|---|
| where one agent works | its line `place: computer` or `place: sandbox` |
| what is chosen for all, and what asks first | [place.rs](../crates/app/src/place.rs) |
| the places an agent makes for itself | [environments.rs](../crates/app/src/sessions/work/environments.rs), and what it is told of them in [env.rs](../crates/chat/src/env.rs) |
| what the two have in common, and where the yes is asked for | the trait `Place` in [work.rs](../crates/app/src/sessions/work.rs) |
| what is done on this computer | [computer](../crates/agent/src/computer/mod.rs) |

### The sandbox: a Linux machine in the app

A whole small Linux runs inside the browser page. Agents write files and run programs there.

```
 Asked ──► Running ──► Ended     stopped, or its program ended
   │          └──────► Closed    the page was closed or loaded again
   └──► Failed                   the reason is shown

 a program started in it:  running ◄──► suspended ──► ended
```

- **Starts:** you start it on the Server page, or an agent's first command, server or preview does. To open a chat, look at its files or write one starts nothing: the files wait, and are put on the disk when it starts. It starts for a file only when that file is on its disk alone.
- **Disk:** one for each browser; on a computer, one for each machine. A quest stays on the one its files are on, whichever you have open; if you remove that one, its files are gone with it. What is written stays after a reload, up to 8 GB.
- **One for all tabs:** only one tab can run the machine on that disk. Another tab is told so, and you can take the machine over there; it then stops in the first tab.
- **Commands:** nobody is asked. Each is stopped after 600 seconds, or by Stop in the chat (halt), which leaves the machine on. A program meant to go on, such as a server, is started as a run: it has a name, and can be suspended, resumed and stopped.
- **Whose:** a run belongs to the folder it was started in. Two folders can each have a `web`; each sees, reads and stops only its own. You see all of them on the Server page.
- **Ports:** each folder has one, the first that is free from 8000 on, and keeps it while the machine runs. A program finds it as `$PORT`, and the agent is told the number. The preview shows no page that another folder's run serves, and says which port is its own.
- **Preview:** shows a page that a program in the machine serves. It does not load again by itself.
- **Reload:** the machine and all programs in it end. The files stay. Nothing starts a program again for you.
- **Ends:** you stop it. The files go only when you delete the disk.

| to change this | edit this |
|---|---|
| where an agent works | its line `folder: dev/builder` |
| whose a run is, and which ports there are | [runs.mjs](../unkernel/runs.mjs), `FIRST_PORT`; on this computer [programs.rs](../crates/agent/src/computer/programs.rs) |
| how long a command may take | `MOST_SECONDS` in [work.rs](../crates/app/src/sessions/work.rs) **and** in [tools.js](../unkernel/tools.js) |
| what its shell writes before each command | `state/prompt.md`, written as [ui/prompt.md](../ui/prompt.md) is; the next terminal opened shows it |
| which addresses it may load packages from | the list `HOSTS` in [web.mjs](../unkernel/web.mjs) |
| when the machine starts, and for whom | [sandbox.rs](../crates/app/src/sessions/work/sandbox.rs) |
| how much a browser may fetch for it, and for the app | [size.sh](../scripts/size.sh), which the Pages build runs: 20 MiB each, and 60 for Bun's disk, fetched only when a command uses Bun |
| the files that wait for it | [waiting.rs](../crates/app/src/sessions/work/waiting.rs) |

**Muddle:** the code calls this one thing a session, an instance, a machine and a kernel. The time limit is written in two files (three with this computer's), and all must change.

## 7. A live piece and the design canvas

Both show something that changes in place. A live piece belongs to the chat; the canvas belongs to the work folder.

```
 live piece:  show ──► on the page ──► set, update ──► remove, or Clear
                            └── you change a value ──► the model reads it with your next words

 canvas:      show a part ──► in the file ──► change, step ──► remove
                                 └── you edit the file ──► read again before each prompt
```

- **Live piece:** a score, a quiz, a counter. It is drawn from the chat's history. What you set in it is held only in memory, so a reload loses it. One with a button that speaks for you waits: the model may not replace it before you answer.
- **Canvas:** the design as pictures: mockup, flow, objects, story, drawing, picture. A story is moved by what its agent really does: [canvas/run.rs](../crates/app/src/canvas/run.rs) reads the last request as a row of moments, so one that is over is gone through as one that goes on. It is kept in `DESIGN.canvas.md` in the agent's folder in the machine, so Clear does not touch it. If the machine cannot be reached, you see what was last known, and are told so.

| to change this | edit this |
|---|---|
| who has them | `canvas` or `live` in the agent's one `tools:` line, such as `tools: canvas, live` |
| when the agent draws, and what | [design.md](../crates/chat/shipped/skills/design.md) |
| that a design must be shown | the canvas item in [phases/design.md](../crates/chat/shipped/phases/design.md) |
| when an agent shows a story, and what it can hold | [story.md](../crates/chat/shipped/skills/story.md) |
| the kinds a canvas can show | the table `KINDS` in [canvas.rs](../crates/app/src/canvas.rs) |

## 8. The app's own parts

Everything the app is made of and keeps is a thing of a kind, under a name: a page, a component, an object, a pet, a theme, a key, the prompt, the words of a language, a model, a preference, a record of an object; and what an agent is made of: an agent, a role, a skill, an artifact, a response, a cycle (`request` and `mission`), an engine; and a list, which is three of these at once. You, or an agent, can change it while the app runs, and the same five calls do it for all of them. An element is a kind too, and only read.

| call | what it does | by command line |
|---|---|---|
| `list` | the kinds; of one kind, the names, and how one is written | `--call list '{"kind":"theme"}'` |
| `read` | one as its text; one value of it | `--call read '{"address":"theme/Sea#dark.color-accent"}'` |
| `save` | keeps one from its text, new or changed | `--call save '{"kind":"page","name":"notes","text":"…"}'` |
| `set` | changes one value; the rest of the file, your comments too, stays | `--call set '{"address":"projects/dry#title","value":"Dry"}'` |
| `remove` | takes yours away; what ships under that name is there again. A shipped record or key you did not change is itself taken away | `--call remove '{"kind":"pet","name":"soot"}'` |

An agent of the chat has the same as `app.list`, `app.read`, `app.create`, `app.update`, `app.set` and `app.delete`; an agent's own program has them by `dry mcp`, where nobody can be asked, so what asks is refused there. The names from before for one kind each (`save_ui`, `save_theme` and the rest) go on working in your pages, keys and engine files, and are listed nowhere.

You have all of it on one page: **Settings, Every part**. It lists the kinds; a press on one lists its things, each as shipped, yours, or changed by you; a press on one of those gives its text to change and save, its values one by one, and the buttons to copy it, put it back or delete it.

```
 by chat:  written ──► checked ──► you are asked ──► Allow: kept, shown at once
                          │              └────────► Refuse: nothing changes
                          └──► a mistake: refused, with the reason

 by you:   a new page or pet ──► checked ──► kept
           a change to one ──► checked ──► waits, a notice on the dashboard ──► Keep, or Drop
```

- **Starts:** you pick a theme, a pet or a wallpaper in Settings, or save anything on the page Every part, or you ask an agent that has the tool `app`. The command line's `--call save` does the same.
- **Without asking:** an agent may choose which page, theme or pet is shown. It asks before it writes one. For each kind you say in Settings, Permissions, how freely an agent may see it, change it, and remove one of it. If you let none change it, none removes it either, until you say otherwise of that too. What you said of an old name holds for what that tool did, and no wider: `save_theme: freely` lets an agent make themes, and it still asks before it removes one. A value taken away needs both marks, to change and to remove. A model's file is yours alone to change, and a page is shown to you first whenever a press on it would do what asks.
- **An agent that could do more** is always asked about, however freely you let its kind be changed. What every agent, role and engine can do is compared before and after the change, whichever file it is in: the calls it may make, where it works, its folder, who it may give work to, its steps, whether it waits for your word at all, and what an engine is offered in each of its phases. The question has it under `it would give`: `the agent chat could call env, terminal`. Which model is asked, and which programs an engine starts, only you change.
- **What an agent names** is not taken away while it is named: you are told who uses it. An agent that answers now, or was made by the one that does, is not removed before that is over, whichever way it is asked for. So is a role while somebody of it works for a mission; a role of yours over one that ships can be put back all the same. An agent of your own goes with its chat and its memory, and the question says how much was said. Where yours is over one that ships, removing it puts back what ships, and the chat and the notes stay.
- **A list** is something you keep, such as films: one text with what each holds, and in what order the page shows them. From it the app writes an object, a card with change and remove, and a page with a form, and you are asked once for all three. They are ordinary files: change any of them by itself. From then on the list's own text writes over none of them, and the app says which file to change. A new list asks for the marks of all three and its own. Removed, its three files go, and what you put in is kept: it is there again with a list by that name. A chat opens the page of a list it made.
- **What a page shows of its records**: under the line that shows them, `- order: year, highest first` (or `newest first`, `oldest first`) and `- only: seen = no`; `{count films, seen = no}` counts them in the page's words. A value of an object is a text, a number, a date or a yes or no, which makes its control and is checked before it is kept. What was kept before a value had its kind still opens.
- **A chart** is written as a table is: `- chart: Month | Income | Costs` with `- row: January | $1,200 | $900` under it, or `chart.lines`. One name alone is its title, over rows of a name and a number. The app finds the scale, the steps and the names there is room for, colours it from the theme, and has it read aloud as the table it is. An empty cell is a number nobody knows. At most four columns of numbers; a cell that is none is refused.
- **In a chat's reply** what you keep is shown from the same records as on its page: `- films-card: films`, with `order` and `only`, and `- form: films`, which adds one. They act as on the page: a press is yours, whatever you let an agent do. Only your own objects and components can stand there, none that ships, and none in a mockup. A list that is gone since leaves the reply as its text.
- **What every agent with the tool `app` is told**, in two lines: which page is open, and what you keep: each of your objects with how many there are, what shows it and its values, twelve at most. So "show me my films" needs no search.
- **A theme's pictures** are told by name and size. Their bytes go only to a person who asks for them (`"with_files": "yes"`), to copy a theme or send it.
- **Kept:** `state/pages/{name}/page.md`, `state/pets/{name}/pet.md`, `state/themes/{name}/theme.md`, `state/engines/{name}.md` (each in `personal/` instead, once there is one: section 2); what an agent is made of is where the chat keeps it, `state/chat/`, in files or in its database. What is shown now is in the preferences.
- **A value changed** in a Markdown file leaves its comments and the order of its lines. When the last value of a section goes, what you noted there stays under the section's name in a comment. Records that came to stand in another order are written whole, so theirs do not stay. A TOML file is written whole, so its comments do not stay.
- **Copied** to the database and back by `--copy-to`: everything the state keeps. What is no state (the folders of the engines' work, the chat's own store, the web build, what the running host says of itself, what goes on at this moment) stays where it is.
- **A record that ships** and that you changed goes back to what ships when it is removed, as any other. Removed as it ships, it is taken away. So is a shipped key. The page Every part lists both as taken away by you; open one there and press Put back. To save it as it ships does the same.
- **Shipped ones stay**, all others. You add your own beside them. Only three shipped pages (dashboard, home, settings) can show a text of yours instead, and can be put back.
- **One at a time.** From its first change of the app on, by whichever call (`app.create`, `app.update`, `app.set`, `app.delete`, or one of them by `app.call`), the app is one chat's request's or one item's to change, until that one is over (two panes have a request each, also of the same agent); whoever wants to change it meanwhile waits, and the page says for whom. Then it is done, unless the other changed the same thing, in whichever line of it: that is refused, and the agent told to read it again. It is over when the item is closed, stuck or split, when it was made and only you can say whether it is tried again, when you stop the quest or the chat, and when the app or its window is closed. A first question to you holds up nobody while it is open, and neither does one that is asked anew: the turn is taken with your yes, and let go of where nothing is changed any more. To show another page or theme waits for nobody, and neither does what you press yourself.
- **How text looks** is in the theme too: a size, a weight and a line's height for each style of text (`font-scale-title: 1.6x`), and the fonts. The font you pick in Settings goes over the theme's; empty its box for the theme's own. A font this machine does not have is said and not used.
- **Wallpaper** is a value of a theme. Pick one on a shipped theme and the app makes your own copy of that theme for it.
- **A text with a mistake** is not kept: the page says what is wrong with it over the button, with its line, and what you typed stays in the box. What the app ships stays: change it, give it a name of its own, and it is yours.
- **Ends:** you or the agent remove it. The theme shown now cannot be removed: show another first.

| to change this | edit this |
|---|---|
| which kinds there are, and what each may do | the list `EVERY` in [kinds.rs](../crates/app/src/kinds.rs); a new one is on the page Every part by itself |
| what that page calls a kind | `## kinds` in [en.md](../ui/words/en.md): `- theme: Themes`; without such a line, its name in `EVERY` |
| what a list's card and page look like | `written` and `values` in [lists.rs](../crates/app/src/kinds/lists.rs); a list written before goes on as it is |
| whose turn it is, and when that is over | [turn.rs](../crates/app/src/desk/turn.rs) |
| what counts as a change of the app | whatever a question would show under `changes`: `question` in [model.rs](../crates/app/src/tools/model.rs) |
| how it is known that a change is still the same one | `mark` in [trial.rs](../crates/app/src/tools/trial.rs) |
| a shipped page | its file, such as [settings.md](../ui/pages/settings.md): `- label.heading: Look` |
| a shipped theme | its file, such as [abyss/theme.md](../themes/abyss/theme.md): `- color-accent: #008C9E` |
| a shipped pet | its file, such as [patch/pet.md](../pets/patch/pet.md): `- item-done: tilt` (more in [pets.md](pets.md)) |
| the wallpapers the app draws | [wallpaper.rs](../crates/app/src/wallpaper.rs) |
| what an agent may do, and what asks you | the kind's `see` and `change` (which is also for removing) in [kinds.rs](../crates/app/src/kinds.rs), such as `change: May::Asks`; for the other tools, [may.rs](../crates/app/src/tools/may.rs): `("start_session", Asks),` |

**Muddle:** a change to a page, a component, an object or a pet waits for its Keep when you make it, but is kept right after your Allow when an agent makes it. Your Allow is to the whole change, of which the question shows the first lines: when the same call would do something else by then, also in a line you were not shown, you are asked again. That is another question, also about the same call: a yes that comes late, from another device or window, is to the question it was pressed for and to no other. So are Keep and Drop to the change they stood under. The notice on the dashboard has the buttons, Keep and Drop; the page Every part has them too.

**Gap:** a page read before another changed it, and written after that one was done, is written as it was read: only who waited is told of the change. What an instance or the command line changes takes no turn.

## 9. An experiment

An experiment is a new ability tried outside the app. The app does not know it is there.

```
 a folder in experiments/ ──► tried by itself ──► its "Before it moves" line is true
                                                        │
                        moved into the app, and its folder removed, in one change
```

- **Starts:** a new folder in `experiments/`, a program of its own, and a part in the README there.
- **States:** the README says what works, what is built but not tried, and what must be true before it moves.
- **Now there:** senses (what the app can take in and give out), hands (see and press in a window), talk (talking while the agent works). Each waits for something from you; the README says what.
- **Ends:** it moves into the app.

| to change this | edit this |
|---|---|
| what must be true before it moves | its `**Before it moves:**` line in [experiments/README.md](../experiments/README.md) |

**Gap:** this is only an agreement in that README: no code checks it, and it does not say what happens to one that is given up.

## 10. Hearing and speaking

The three small buttons beside Send in the chat: dictate, always listen, read aloud.

```
 off ──dictate──► listening ──again, or Escape──► the last words come ──► off
                     │ every 8 s, and at the end: the chat's model mends what was said

 off ──always listen──► waiting ──"hey dry"──► taking a command ──1.5 s of silence──► sent ──► waiting
                                                     └── Escape: dropped ─────────────────────► waiting
```

- **Starts:** by a press only. "Always listen" is off again at each start of the app; while it is on, every page says so, with a button that stops it.
- **Pressed again too soon:** when the last words are still being made (a model is slow at its first use), the dictation goes on and they still come.
- **Changes:** words you change are yours: they are not mended. Undo takes a mending back.
- **It never hears itself:** while it reads aloud the microphone is closed, and to begin to dictate ends the reading.
- **Who does it:** this device, a model in the app, or a server: you pick it on the page Models (section 12). Another you pick takes its place at the next sentence or the next dictation, never in the middle of one. The wake word always stays with this device.
- **Where the sound goes:** to a server only when you picked one, and you are asked by its name before the first time. The yes is for that address alone: when the model's file names another, you are asked again, and a dictation that goes on then ends there. The wake word is heard by this device, so for it only this device's own way counts. With this device's own: on a Mac nowhere; a language the Mac cannot do alone is refused. In a browser it stays only where the browser can do the language itself; elsewhere you are asked once. A language picked while it listens is asked about the same way, before it listens on.
- **Where the words go:** what you dictate goes to the chat's model to be mended, before you send it, unless Settings turn mending off. The dictate button and the line while it listens say so. What was said before the wake word goes nowhere.
- **Kept:** the settings (Settings, "Voice"; `voice` in the preferences). No sound is kept, and what was said before the wake word is in memory for 10 seconds.
- **Ends:** with the press, with Escape, when you send, or when you leave the chat's page (a dictation only).
- **When it cannot:** the button says why, and `dry --check-senses` prints it for this computer.

| to change this | edit this |
|---|---|
| when it mends, how long the last words are waited for | [hearing.rs](../crates/core/src/voice/hearing.rs) |
| what the model is asked when it mends | [mend.rs](../crates/core/src/voice/mend.rs) |
| what of a reply is read aloud | [spoken.rs](../crates/core/src/voice/spoken.rs) |
| the languages, the bounds of speed and silence | [settings.rs](../crates/core/src/voice/settings.rs) |
| why macOS says the app wants the microphone | [app.sh](../scripts/app.sh): `NSMicrophoneUsageDescription` |

**Gap:** an iPhone, Linux and Windows have neither yet, and say so. A program started by cargo is no app, so on a Mac it can read aloud but not listen: build it with `scripts/app.sh`.

## 11. What the app may do

The page Settings, Permissions: a line for each ability, and who decides it.

```
 you open the page ──► each ability is looked at, which asks you nothing ──► ready · will ask · not allowed · not here, and why
                              ▲          again every 2 s while it is shown         │
                              └──────── you answered the system ◄── Ask now, or Open the system's settings

 a tool of the app's, for an agent:   never ◄── asks ──► freely      as you pick; from the next call on
                                      never ◄── freely               one that is yours alone is not listed: it stays so
```

- **Starts:** nothing is asked before it is first used, or before you press *Ask now*.
- **Taken back:** what the system or the browser gave, only they take back; the line says where.
- **Agents:** they may read the lines and the marks, and change none.
- **Ends:** a mark you set is in force until you set it back; in the preferences it is a line of `marks`.
- **A slip in that file:** while it holds a name the app does not know, every free tool asks you, and a notice names the line.
- **Always asked:** a program on this computer, and an agent put to work in a folder of yours, also where you picked *freely*.

| to change this | edit this |
|---|---|
| the lines, and what each says | `TABLE` in [permissions.rs](../crates/app/src/permissions.rs); the words in [en.md](../ui/words/en.md) and [es.md](../ui/words/es.md) |
| what a system tells of itself | [mac_permissions.rs](../crates/app/src/mac_permissions.rs), [web/permissions.rs](../crates/app/src/web/permissions.rs) |
| how freely an agent calls a tool, as shipped | [may.rs](../crates/app/src/tools/may.rs) |

## 12. A model

Who thinks, who hears and who speaks: the page Models. Each is a file that says what it is and what can be set of it, so another one, or another setting, needs no code.

```
 not here ──Fetch──► asked: size, licence, host ──yes──► fetching ──► here ──Use, or first use──► being read ──► in memory
    ▲                                                     │   ▲        ▲                              │             │
    │                                        cut, or Stop ▼   │ again  └── 2 minutes with nothing to do ────────────┘
    │                                                    partly here   └── cannot be read: the one before stays, and why
    └── Remove
```

- **Starts:** nothing is fetched before your yes, and nothing is read into memory at the app's start.
- **While it is fetched:** it goes on from where it was cut. Size and SHA-256 are checked; a file that is another is thrown away, fetched once more, and then named to you. When the disk has no room, that is said before the first byte.
- **Kept:** the files in `state/models/kept/`, each named by its hash, so two models share one. Who is picked is under `models` in the preferences, what you set of each under `parameters`.
- **Your own:** `state/models/{name}.md`. With `## endpoint` it thinks, as before; with `## model` it is any role, the same form as the ones that come with the app. None takes the name of one of those. A server that hears or speaks on another machine has an `https://` address; `http://` is for this machine.
- **A server's own settings:** beside the chat there are buttons for speed and voice only when its file has a `speed` or a `voice`, in the file's steps. Its voices are known to it alone, so the name is typed, or the file lists them (`kind: one-of`).
- **Who thinks** is one for the whole app, in one of three kinds of file: a server of the one API or of the other (`api: chat`, `api: messages`), or a program on this computer (`api: command`). An agent, or a quest that was at work when you swapped, may keep another.
- **Added:** "Add a model", on the page Models and wherever one is missing. What runs on this computer is looked for; else you type an address, and its key. Its file is made from what was found, and it thinks from then on.
- **Swapped:** by the chip or the page. The answer being given is ended by the one that began it; the next request asks the new one, and so do the quests at work. You are asked first when, for them, it would be elsewhere, hold less than half as much, or want a key. A run of an engine keeps the one it began with until you move it.
- **How much it holds** is settled in one place, [length.rs](../crates/engine/src/inference/length.rs), in this order: what you set, never above what its server says; what its server says, when it is added, when it is picked, and when it refuses a prompt as too long; what its file has filled in beforehand (`holds`), as for `fm`, which tells nobody; else 32,768, with the page asking you. The page says which of the four it is.
- **How it calls a tool:** in the prompt's words, or, if you set it so, with its server's own tools where that takes them ([tools.rs](../crates/engine/src/inference/tools.rs)). Its server is asked once, and what it showed is kept in its file as `takes_tools`. Why words: [context.md](context.md).
- **Its key** is in no file. It is held in memory for its address alone, or in the computer's password store when you say so. When it is missing, the page and the chat ask for it again.
- **Before one page** the chat's model was kept with the chats. It is carried over to `models/chat.md` when the state is opened, once; the old file is left as it was.
- **Ends:** Remove takes its files away. One in use is not removed: pick another first.
- **When it cannot:** it is shown with the reason, and has no button to use it.

| to change this | edit this |
|---|---|
| a model that comes with the app, or what can be set of it | [models/](../models): `{name}/model.md` |
| how much a model holds, and the names a server's list may say it by | [length.rs](../crates/engine/src/inference/length.rs) |
| the way to add one | [add.rs](../crates/app/src/models/add.rs), [look.rs](../crates/app/src/models/look.rs) |
| what a swap asks first | `concern` in [swap.rs](../crates/app/src/models/swap.rs) |
| what a model's file may say | [file.rs](../crates/core/src/models/file.rs), [parameter.rs](../crates/core/src/models/parameter.rs) |
| what the tools `set_voice` and `change_model` refuse | [choose.rs](../crates/app/src/models/choose.rs) |
| how a file is fetched and checked | [fetch.rs](../crates/app/src/models/fetch.rs) |
| how long one stays in memory, what Stop does | [run.rs](../crates/app/src/models/run.rs) |
| what a server is asked | [server.rs](../crates/app/src/models/server.rs) |
| a new shape of model | [crates/speech](../crates/speech/src/lib.rs), and `SHAPES` in `file.rs` |
| what the page Permissions says of it | `of_a_model` in [permissions.rs](../crates/app/src/permissions.rs) |

**Gap:** models in the app, and servers that hear or speak, work on a Mac only. Linux, Windows and the iPhone reach no microphone or loudspeaker yet; a page has one thread, where the voice is slower than speech, and shows them with that reason. A page that is paired with a computer listens and speaks with the plugs picked there ([plugs.md](plugs.md), "Where it runs").

## 13. Who works for a mission

```
 the super agent ── agent.make ─► a lead ── agent.make ─► a worker, in a copy of the folder
   begins ─► at work ⇄ rests: waits for its own, and asks no model ─► done · stuck · stopped, once
```

- **Three roles,** files as an agent's is: `roles/super-agent.md`, `lead.md`, `worker.md`. Whoever makes one says its goal, its item, its size, how often it says how it stands, and a model if it is to be another.
- **Its goal stands alone.** Whoever gets it is told the goal, when it is made, the folder, and the mission in your words; nothing of what was said between others. So each prompt stays short.
- **No more than the mission may.** As you begin, what the role files allow is written into the mission. A file that has more later gives it to nobody in there; one that has less takes it away.
- **A lead** works in the folder itself; it writes over no file that another changed since it read it. **A worker** has a copy: `{folder}.copies/{name}/own`, with `from` beside it, how the folder was then. Its commands write in that copy alone, and nobody's in `.git`.
- **Its session** goes on with each word it hears. While it waits for its own, its program is ended; it is woken in the same session.
- **How many at once:** `at-once`, 3 as it ships. Those further up go first; the others wait their turn.
- **How it stands:** asked for by count, `status-every`. One that gives none within `status-within` calls is asked once more, and then the code writes it from what it did last.
- **Its reply** is looked at before it counts (section 3). What does not hold goes back `back` times, then its maker is told. Then the copy is joined, one at a time: only files that it changed. The proof is looked at once more in the folder; where it does not hold there, all of it is taken out again. What holds is a commit in the folder's git.
- **One file changed by two** is joined line by line. Where both changed the same lines, the worker gets both ways in its copy and makes one of them; what is no text goes to its maker.
- **A status** wakes its maker, which can direct the work while it goes on, or say nothing. The work does not wait for that.
- **In vain:** when so many as `same` that one made have come back and nothing more is shown than before, it is told so, and makes no other for the same.
- **Ended:** by whoever made it, with all it made itself and every process it began.

| to change this | edit this |
|---|---|
| what each is told, its skills, its model | [super-agent.md](../crates/chat/shipped/roles/super-agent.md), [lead.md](../crates/chat/shipped/roles/lead.md), [worker.md](../crates/chat/shipped/roles/worker.md) |
| how work is given out, kept and found wrong | the skills [manage](../crates/chat/shipped/skills/manage.md), [mission](../crates/chat/shipped/skills/mission.md), [health](../crates/chat/shipped/skills/health.md) |
| what each can call | [tools.rs](../crates/chat/src/mission/tools.rs) |
| the copies, and how one is joined | [join.rs](../crates/chat/src/mission/join.rs) |

The roles app, builder, designer and tester ship too, and so may roles of your own: one of them can be made in place of a worker, where it has no more than the mission may.

## 14. A mission

What you want, worked on until nothing of it is left ([super-agent.md](super-agent.md)).

```
 begun ──► at work ──► waits for you: a question, or nothing left and up to three proposals
              ▲ ▲              │ you say or answer something
              │ └──────────────┘
              │ go on
              └────────── stopped: by you, or since something went wrong, with why
```

- **Starts:** you say what you want on the page Super agent, or `dry mission new`. No agent begins one. You say yes to its folder there, `missions/{name}` or one you name; two switches are off: fetch packages, go on beyond the plan. A folder with a `GOAL.md` gives the mission its list.
- **Kept:** `missions/{name}.md`, everything about it: the goal, your words to the letter, the ideas, what was seen, what comes next; and above that text who works, what was said between them and not given yet, what you were asked, what was used. It is written before anything that follows from it is done.
- **After the app was ended,** also in the middle of a call, it goes on from there. Whoever was at work is told that a command may have been cut off. What it had heard already is not said again.
- **You say something** at any time, to all of it or to one by name. It comes before the next model call of whom it is to, as your word. While it waits for you, that is what it goes on with.
- **You are asked** with answers to press. A command waits for you only where you gave no yes for the folder, or where this computer cannot hold it; then it says once why, and [how that is mended](super-agent.md).
- **Held to its folder:** a command writes there and in a folder for what may be thrown away, and nowhere else; it cannot read your own files nor the app's state, and of what tools keep in your home folder only the packages, no key; it reaches no other computer unless you let it fetch. A write elsewhere is refused. On a Mac by `sandbox-exec`, on Linux by `bwrap`. A server it started is still reached at a port of this computer.
- **The plan is used up:** it stops and says so, unless you let it go beyond.
- **Stop** ends each model call and every process that any of them began, and says "stopped" only then; until then, that it is being stopped. It waits for no answer: every open question is taken back, and what an agent had asked you is asked again when it goes on. A proof that ran is ended too, and what was being joined is taken out again. "Go on" goes on where it was, and whoever was in the middle is told that it was stopped, and why.
- **What it made** is shown by the command the super agent names; you open and close it. It ends with a stop, or with the app.
- **Forgotten:** its record and chats go, the files it made stay, and its name is not given again.
- **Where it runs:** in the host, the app with a window or `dry serve`, on a thread of its own. A page in a browser has no computer, and says so.
- **From another device:** `/v1/missions` ([missions.rs](../crates/server/src/missions.rs)): the remote control says, answers and lets go on; one with less only sees and stops. Its page Super agent is what `/v1/mission-page` says ([far.rs](../crates/app/src/quests/far.rs)), asked again each second.
- **As it was:** before the first call the folder is copied to `{folder}.copies/0/`, so that the page can tell what changed. It goes when the mission is forgotten.
- **Pets and sounds** hear `item-done` when an idea is made, and `phase-done` when nothing is left.

| to change this | edit this |
|---|---|
| when who works, is asked, is woken | [run.rs](../crates/chat/src/mission/run.rs) |
| what is said between them, and that it comes once | [letters.rs](../crates/chat/src/mission/letters.rs) |
| its numbers and the sentences of the code | `cycles/mission.md`, below |
| what this computer does for it, and who is asked | [hosting/missions.rs](../crates/app/src/hosting/missions.rs) |
| what a held command may do | [hold.rs](../crates/agent/src/computer/hold.rs) |
| what whoever works on something tells the canvas: the one form for all of them | `Told` in [tasks/mod.rs](../crates/app/src/tasks/mod.rs) |
| the page | [super-agent.md](../ui/pages/super-agent.md), and what it says: [quests/missions.rs](../crates/app/src/quests/missions.rs), with a file beside it for each of its pages |
| what each press and command does | [tools/missions.rs](../crates/app/src/tools/missions.rs) |

### cycles/mission.md

Yours goes over it as with `cycles/request.md` (section 2), and is refused in the same way. It is read anew each time, so a change counts for a mission that is at work.

| key | ships as | range | what it does |
|---|---|---|---|
| `status-every` | 15 | 5 to 1000 | after how many model calls one is asked how it stands, where its maker said nothing else |
| `status-within` | 5 | 1 to 100 | the calls it then has for that |
| `at-once` | 3 | 1 to 12 | how many work at one moment |
| `same` | 3 | 2 to 20 | how often a call gives the same before `health.look` tells of a circle |
| `silent` | 5 | 1 to 600 | the minutes in which nothing came from one, before it is asked anew |
| `keep-free` | 8 | 0 to 500 | the room on the disk, in GB, under which nobody new is made |
| `stand-ins` | none | names of models, with commas between them | who goes on where a model gives no answer: the first after it in this order that can be asked |
| `again-after` | 30 | 10 to 1440 | the minutes for which a model that gave no answer is left alone, where it does not say how long |
| `back` | 2 | 0 to 20 | how often work whose proof fails goes back, before its maker is told |

| key | what it does | must have |
|---|---|---|
| `left-out` | names of folders that are made anew where they are needed: never joined, nor committed | |
| `status` | said to one who is to say how it stands | |
| `nobody` | said to the super agent where nobody works | |
| `fails` | said to one whose proof fails | `{why}` |
| `undone` | said to a lead that replies while steps are open | `{open}` |
| `cut` | said to one that goes on after the app was ended in the middle | `{goal}` |
| `halted` | said to one that goes on after the mission was stopped in the middle | `{why}` `{goal}` |
| `both` | said to a worker whose lines another changed too | `{files}` |
| `in-vain` | said to one whose helpers came back with nothing new, and where it would make another | `{count}` |
| `quiet` | said to one that was silent | |
| `instead` | said to a model that goes on in place of another | `{was}` `{why}` `{now}` |
| `another` | said to a maker whose sub agent got no answer of its model, with the models it may give it | `{was}` `{name}` `{models}` |
| `apart` | where a worker is, and that it is alone there | |
| `text` | under the second `---`: what each who works is told of its work | `{goal}` `{when}` |

**What stays in code, and why:** that a callback comes once, that "made" is said by the proof, that one gives no more than it has, that one copy is joined at a time, that a stop is over only when every process is. Each is a promise to you, and no line may take it back.

**Kept from before:** a quest, with its jobs, opens on the same page, whole, with all that was said. Nobody goes on with it. "Forget it" takes it away.

**Gap:** a program that puts itself apart from the group it was started in is not found by a stop.

**Gap:** two missions in one folder do not wait for one another.

**Gap:** a command is waited for as long as it takes. One that is to go on beside the work has to be started as a run, `terminal.start`.

**Gap:** an instance's engine, and another program, asks the same server without standing in the line of section 2. It asks the app's one model too, but not a server that wants a key given on the chat's page: that key is never written down, and an instance needs the name of a variable that holds it.

## 15. A word

What the app and its pages say is in one file a language, `ui/words/en.md`, and your own words go over it.

```
 ui/words/en.md ──┐
                  ├──the start, or a reload──► the language the app is in ──► pages, which point at a word: {home.its-runs}
 state/words/en.md┘        │                                              └──► the app's own lines, each by its key
   (only what you change)  └── a line that does not fit is left out and said with its number; the others hold
```

- **Written:** `## chat`, then `- send: Go`. One word's address is `word/en#chat.send`, for `set` and `read` (section 8), and on the page Settings, Every part.
- **Checked:** a key the app does not have, and a word that lost a `{place}` it must fill in, are refused. The build checks the app's own languages with the same functions.
- **In a page:** a value that is wholly `{section.key}` is a word by its key. Plain text goes on working, and stays in the one language it was written in.
- **Kept:** only the lines that say something else than the app. A whole file saved again on the page Every part keeps no more than what you changed in it.
- **Ends:** a line taken away brings the app's word back.
- **A new language:** one file, `ui/words/fr.md`, its name on the first line and every key of `en.md` in it. The build says which are missing. Nothing in the code names a language.

| to change this | edit this |
|---|---|
| a word, for you alone | `state/words/en.md` or `es.md` |
| a word the app comes with | [ui/words](../ui/words), in every language |
| how your words are read, set and taken away | [words.rs](../crates/app/src/words.rs) |
| what is refused | `misfit` and `untranslated` in [check.rs](../crates/core/src/ui/check.rs) |

**Gap:** why something failed, what a tool answers, and what a model reads are in English in every language. So are the names and descriptions that come with engines, themes, models and tools.
