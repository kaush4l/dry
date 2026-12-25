# Life cycles

How each thing in this app begins, changes and ends, and which file or line you edit to change that.

Three things to know first:

- **A record** is a text file. The lines between two `---` at its top are its settings, one `name: value` on a line; the text under them is for the model. A name the app does not know is refused.
- **Shipped and kept.** The app brings its own files, compiled into the program: after you edit one, build the app again. When you change such a thing inside the app, a copy of yours is kept and is read instead. From then on, editing the shipped file changes nothing for you until your copy is gone.
- **Where yours are kept.** On a computer, in `state/`, in the folder the app starts from (the agents in `state/chat/`). In a browser, in databases that the browser keeps: there you have no file to open, so use the app's pages, or edit the shipped file and build.

## What you see of it

Every state is said in one way, wherever it is shown. Under the list of pages, on every page, stands the app's own state, and under that a line for each thing that runs, what needs you first. A press opens it where it is worked on.

| the app says | when | a press |
|---|---|---|
| **No model yet** | none is connected: nothing can answer | opens Models |
| **Ready: local** | nothing runs, and this model would answer | |
| **At work** | a chat, a task, an engine or a program is at work | |
| **far needs its key**, **fm waits for your yes** | the model is picked, and cannot be asked until then | opens Models |
| **1 needs you** | something asked you, a task went wrong, or a model said nothing for long. (An engine or a program that failed is marked so on its own line, and not counted here.) | |

A thing that runs is in one of five states ([running.rs](../crates/app/src/running.rs)): needs you, at work, waits, failed, ended. While a model is asked, its line says which moment it is, with a clock that goes on ([moments.rs](../crates/app/src/moments.rs)). A chat and a task say it in the same words:

| it says | what goes on | what you can do |
|---|---|---|
| takes its next step | the app puts together what the model is sent, and asks its server how long that is | stop it |
| in line for local · 4 s | another request is answered first (section 2) | stop it, or set how many its server answers at once |
| waits for local to answer · 9 s | it was sent, and nothing came back yet | stop it |
| local is thinking · 12 s | thoughts come; the last of them stand under it | stop it |
| local is writing · 3 s | words come; the last of them stand under it | stop it |
| runs terminal.run · 40 s | a tool runs; under it, what it was given | stop it |
| waits for you | a yes, or an answer, is needed | answer |
| nothing from local · 2 min 5 s | for two minutes nothing was heard | stop it |

All of it goes on while you look at another window: on a Mac, where the system slows down an app whose window is covered, this one asks not to be slowed (`keeps_its_pace` in [host.rs](../crates/app/src/host.rs)). The Mac itself may still go to sleep, and then the work waits.

What you do yourself shows at once: a change is on the page before anything is sent, one that is refused says why where you made it, and one that needs time (to connect, to start a machine, to fetch a model) says that it is at work until it is done.

## 1. An agent

An agent is a folder, `agents/{name}/`: `agent.md` (who it is), `memory/` (its notes: `MEMORY.md` about the work, `USER.md` about you), and `history.jsonl` (the chat, one message on a line).

```
 make or duplicate ──► there ──► answers requests ──► there
                       │  ▲
                       │  ├── change: agent.md is written again
                       │  └── clear: the chat goes, the rest stays
                       └── delete ──► gone, with its team
                                      (a shipped agent is back as shipped)
```

- **Starts:** you make or duplicate one on the Agents page. A duplicate has no chat and no notes. The app ships three: chat, builder and lead.
- **Changes:** a change is checked first, and a bad one is refused. It counts from the next request.
- **Kept:** all three parts, until you delete the agent. Clear removes only the chat, not the notes.
- **Ends:** with delete. Clear and delete are refused while the agent works. An agent can make, change and remove another one too, and you are asked: section 8.

| to change this | edit this |
|---|---|
| what it is told | the text under the second `---` in [builder/agent.md](../crates/chat/shipped/agents/builder/agent.md), or the Agents page |
| what it can do | its line `tools: theme, app, screen, live, files, terminal` |
| whether it keeps notes | its line `memory: on` |
| how often it may retry an answer that cannot be read | "Second tries" on the Agents page, or its line `retries: 5` |
| what a new agent starts with | [agents.rs](../crates/chat/src/agents.rs) |

Delete leaves the agent's work folder in the Linux machine. A new agent whose folder already has files takes the next free one, `dev/ada-2`. That is looked at when the agent first works in the machine, or when you open its chat while the machine runs; no machine is started for it.

**Gap:** `max_steps`, `format` and `response` have no place on the Agents page; only the file sets them.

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
- **Goes round:** the prompt is built new each time: instructions, tools, skills, the plan, context (what is true now), history. There is no limit on rounds unless the agent has one.
- **Asks you:** a tool that writes to the app waits for Allow or Refuse. Stop counts as no.
- **Stop** ends the waiting at once, and the command that runs in the Linux machine. A program that thinks for the agent ends too, with all it started. A program the agent started to run on its own goes on.
- **Waits in line** where more ask one server than it answers at once: 1 on this computer, 4 elsewhere, until you set it. First what you said, then the super agent, then the items of all quests in turn, an answer each. One that was passed over 8 times goes next. A request that was stopped keeps its place until the server is done with it, on a computer. Waiting is no sign that something is off, and no part of the ten minutes an answer may take. (Measured with a model of 30 billion on this computer: with two chats in turn, the server kept what it had read of each, so nothing is gained by letting one go on for several answers.)
- **Kept:** each message, as it comes, in the agent's history. How the request ended is its last line.
- **Ends** as one of the four states of `RequestState` ([state.rs](../crates/chat/src/state.rs)): Replied, Stopped, Unread, Failed. A request with none was cut off, for example by a closed page. It does not go on by itself.

**Compaction** (making the history short): when the prompt fills a share of what the model can read (`shorten-at`, 80%), one extra model call sums up the older messages. The last few (`keep-last`, 6) stay. Nothing is erased from the kept history. If the summary fails, all stays as it was.

**Its numbers and sentences are a file,** `cycles/request.md`. Yours goes over the one that ships: on a computer `state/chat/cycles/request.md`, with only the lines you want otherwise. It counts from the next request on, without a restart. The tables are below.

| to change this | edit this |
|---|---|
| when compaction starts | `shorten-at: 80` in [cycles/request.md](../crates/chat/shipped/cycles/request.md) |
| how many recent messages stay uncut in the prompt (a long older one is shortened) | `whole: 12` in the same file |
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
| `shorten-at` | 80 | 50 to 95 | percent of what the model can read from which older messages are summed up |
| `keep-last` | 6 | 2 to 50 | how many of the last messages are never summed up |
| `worth` | 10 | 1 to 50 | percent the older messages must fill, or no summary is asked for |
| `whole` | 12 | 1 to 100 | how many of the last messages stand whole in the prompt |
| `long` | 800 | 100 to 20000 | the most letters of an older one there |
| `named` | 4 | 1 to 20 | how many of the things that fill a prompt the model is told of |
| `same` | 3 | 2 to 20 | how often running a call gives the same before the model is told so |

| key | what it does | must have |
|---|---|---|
| `hold-reply` | `on`: a reply that leaves begun phases undone is sent back once. `off`: it goes to you | |
| `unread` | said when an answer could not be read | `{error}` |
| `no-tool` | said when an answer calls nothing | |
| `same-again` | said after "The same call gave this same result 3 times running." | |
| `held-back` | said when a reply is sent back | `{undone}` |
| `nearly-full` | said when the prompt is full and nothing can be summed up | `{filled}` |
| `text` | under the second `---`: what the model is asked for a summary. `{summary-so-far}` is empty the first time | `{summary-so-far}` `{messages}` `{asked}` |

**What stays in code, and why:**

- The order of the steps. There is no line for it: one that could not be followed would only pretend.
- That there is no limit of steps. An agent may have one of its own, `max_steps`, and its `retries`.
- How a call is written and how its result is told, since the program reads that back. So do "In place of the first 42 messages" and "The same call gave this same result": how far a summary goes, and what a call really gave, are read from them.
- Three letters to a token where the model's server does not count: a guess that has to be on the safe side.
- The sandbox, and what you are asked.

Where the chat's data is a database (in a browser always), there is no file to open. There, as anywhere, one value is changed by its address, by an agent or by you: `--call set '{"address":"request#shorten-at","value":"70"}'` (section 8).

**The other engine.** Home, the command line and a phone's instances have an engine of their own (`engines/{name}.md`), which does not read this file. Where it has the same number, its own file says it with the same word:

    ## request
    - shorten-at: 75
    - long: 2000

These two are what counts when they are left out; the ranges are as above. An instance keeps the engine it was started with, so a change counts for the next one. This engine keeps no last messages beside its notes, so it has no `keep-last`. The most that any tool gives back (48 KB) is no number of an engine: tools and terminals on another machine keep to it too.

**All that is yours, in one folder.** On a computer, make a folder `personal/` where the app starts from. While it is there, what you write is read from it and written to it: `personal/engines/`, `models/`, `themes/`, `pages/`, `objects/`, `components/`, `words/`, `pets/`, `keys.md`, `prompt.md`, each named as it would be in `state/`. The memory is in it too, in `personal/state/`: the runs with their history and folders, the chats, what is set. A `state/` from before goes on being the memory until you move it, with the app closed: `mv state personal/state`. What you wrote and is still in the memory is read as well; where both have a file, the one in `personal/` counts. Git ignores `personal/`, so what ships is only ever the default; nothing in the code names anything of yours. No agent's file tools reach it, and `--copy-to` copies the memory alone. An engine names the servers whose tools it uses, and the program can stand there as well:

    ## mcp
    - maker: /the/whole/path/personal/tools/maker
      - tools: build, look

You are asked before such a program is started, once for each run. `tools: *` offers all it has.

**What a run took** stands on the dashboard under Runs, for the last six: how it stands, the model it asks, the time its model and tools worked (not what it waited for you), its answers, its tool calls, how many failed, and its tokens. Start two runs with the same first words and another model each to compare them.

## 3. The plan

A plan is the agent's phases, in order, each with a checklist. An agent without a `phases:` line has none.

```
 Ahead ──► Now ──► Done          next: only when every item is ticked
            ▲        │           back: opens a phase again, with the reason as a new item
            └────────┘           skip: only a phase marked optional

 a phase that asks:   NotAsked ──► Awaited (it shows you the work) ──► Given (you answered)
```

- **Starts:** with the agent's first step in a phase. A question that needs no work starts no plan.
- **Moves:** only the agent moves it, with its plan tools: add, done, next, back, skip.
- **Ask:** the phase stops and shows you its work. What you write next is the answer.
- **Kept:** inside the chat's history, in no file of its own. So Clear erases the plan too.
- **Ends:** when the last phase is done. Your next request then begins a new plan.

| to change this | edit this |
|---|---|
| which phases, in which order | the agent's line `phases: design, skeleton, build, check, review` |
| which phase waits for your yes | "Wait for my yes" on the Agents page, or the agent's line `ask: design` |
| what must be done in a phase | an item in [phases/design.md](../crates/chat/shipped/phases/design.md): `- [ ] The design names every file` |
| whether a phase can be skipped | the line `optional: on` in the phase's file |
| the rules of moving | [plan.rs](../crates/engine/src/plan.rs) |

No shipped agent waits for your yes until you turn that on.

**Gaps:** a phase that waits can no longer be skipped. You see the checklist but cannot tick or move an item yourself.

## 4. Skills and artifacts

A skill is a page of advice for the agent. An artifact is a named set of tools and skills that an agent is given in one word.

```
 skill in `skills:`   listed ──► open ──► closed      the agent opens and closes it
 skill in `always:`   in every prompt, whole          it cannot be closed
 artifact             gives its tools and skills for as long as the agent names it
```

- **Starts:** with a line in the agent's file, or in the file of an artifact it has.
- **On request:** the model sees only a skill's one-line description until it opens it. An open skill stays open over later requests.
- **Checklist:** the `- [ ]` lines of an opened skill join the current phase's checklist.
- **Kept:** that a skill is open is read from the history, so Clear closes it.
- **Ends:** the agent closes it, or you take its name off the line.
- **Gone, or not readable:** an agent that names such a skill, artifact or phase works without it. Only a phase you want to see before the agent goes on (`ask:`) is not passed over: the agent does not start. The Agents page says so under Needs attention, and the name stays switched on in its row until you turn it off or its file is back.

| to change this | edit this |
|---|---|
| what a skill says | its file, such as [change-code.md](../crates/chat/shipped/skills/change-code.md) |
| what is always in the prompt | the agent's line `always: developer` |
| what may be opened | the agent's line `skills: strategies, change-code, show-design` |
| what an artifact carries | [workspace.md](../crates/chat/shipped/artifacts/workspace.md): `tools: files, terminal, preview` |
| add a shipped skill | a new file there, and its line in the list `SHIPPED` in [kept.rs](../crates/chat/src/kept.rs) |

**Muddle:** the code says "artifact" for two things: a set of tools written in code (named under `tools:`) and a set made by a file (named under `artifacts:`).

## 5. A team

A team is made of agents that one agent, the maker, makes for itself.

```
 make ──► not asked yet ──► works, the maker waits ──► replied
                                   ▲        └───────► did not finish
                                   └── asked again ──────┘
 end ──► the member is gone; its files stay
```

- **Starts:** the agent makes a member with a name, a role, tools and instructions. A member can have only what its maker has.
- **Works:** one member at a time, in the maker's folder. Only the member's reply goes back to the maker. One Stop ends them all.
- **Kept:** a member is an ordinary agent folder, named such as `lead-tester`, with the line `team: lead`.
- **Ends:** the maker ends it, or you delete the member or the maker. If nobody does, it stays.

| to change this | edit this |
|---|---|
| which agent may have a team | its line `artifacts: workspace, team` |
| when a team is worth it, and how to lead it | [skills/team.md](../crates/chat/shipped/skills/team.md) |
| how the leader works | [lead/agent.md](../crates/chat/shipped/agents/lead/agent.md) |
| what a member is given | [team.rs](../crates/chat/src/team.rs) |

**Muddle:** the list says "did not finish" for every member without a reply, also one that was cut off or is still at work.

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
- **Canvas:** the design as pictures: mockup, flow, objects, drawing, picture. It is kept in `DESIGN.canvas.md` in the agent's folder in the machine, so Clear does not touch it. If the machine cannot be reached, you see what was last known, and are told so.

| to change this | edit this |
|---|---|
| who has them | `canvas` or `live` in the agent's one `tools:` line, such as `tools: canvas, live` |
| when the agent draws, and what | [show-design.md](../crates/chat/shipped/skills/show-design.md) |
| that a design must be shown | the canvas item in [phases/design.md](../crates/chat/shipped/phases/design.md) |
| the kinds a canvas can show | the table `KINDS` in [canvas.rs](../crates/app/src/canvas.rs) |

## 8. The app's own parts

Everything the app is made of and keeps is a thing of a kind, under a name: a page, a component, an object, a pet, a theme, a key, the prompt, the words of a language, a model, a preference, a record of an object; and what an agent is made of: an agent, a role, a skill, an artifact, a phase, a response, a cycle (`request` and `quest`), a shape of work (`once`, `round-by-round` and `side-by-side`), an engine. You, or an agent, can change it while the app runs, and the same five calls do it for all of them. An element is a kind too, and only read.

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
- **An agent that could do more** is always asked about, however freely you let its kind be changed. What every agent, role and engine can do is compared before and after the change, whichever file it is in: the calls it may make, where it works, its folder, who it may give work to, its steps, the phases that wait for your word, and what an engine is offered in each of its phases. The question has it under `it would give`: `the agent chat could call env, terminal`. Which model is asked, and which programs an engine starts, only you change.
- **What an agent names** is not taken away while it is named: you are told who uses it. An agent that answers now, or is on the team of the one that does, is not removed before that is over, whichever way it is asked for. So is a role, or an agent that may join, while a quest that has not ended has an item for it, or it works on one; a role of yours over one that ships can be put back all the same. An agent of your own goes with its team, its chat and its memory, and the question says how much was said. Where yours is over one that ships, removing it puts back what ships, and the chat and the notes stay.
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

**Gap:** models in the app, and servers that hear or speak, work on a Mac only. Linux, Windows and the iPhone reach no microphone or loudspeaker yet; a page has one thread, where the voice is slower than speech, and shows them with that reason.

## 13. A job, and who does it

A job is what the super agent ([super-agent.md](super-agent.md)) gives out. Section 14 says how one begins and who goes on with it. You start one at the page Super agent, with what you want done.

```
 what you said ──► each sentence has an item, its answer, or a reason why not ──► the job begins

 an item:  open ──► at work ──► to be tried ──► done, with what a tool showed
            ▲ ▲                      │   └────► not tried, and why
            │ └── wrong, twice ──────┤
            └──── another way ── stuck, and why

            open or at work ──► split ──► done with the last of its parts
```

- **Closed by another:** who did an item cannot close it, and it is right only with a call that showed it. One item that is all of its job and of one short sentence with one wish in it, and whose own tool answered with what it left (a theme shown, a page kept), is closed by that answer; looking at it afterwards takes nothing from that. A question is closed by what was looked at, as long as only calls were made that are known to change nothing. A command is none of those.
- **Doubted:** one found right is tried again when it is said what nobody saw. Where they cannot see it either, it stays right, and that is told. What was found right on top of it is tried again after it. **Added:** what no item was about stands at the end of the list.
- **Said meanwhile:** what you say while a job goes on is more sentences of it, to the letter. Each item that is not done has them in its letter, and in that of who tries it; whoever works now is told before the next step. An item is found right only by one who was told, and with a call made after that. The job does not end before the super agent saw to what was done already, and what became of each sentence is kept. Without an answer of its, all that was done without the words is tried again with them.
- **Sent back:** an item is open again, with your reason to the letter, and is made by the same role. Whoever had it lets go; nothing comes of that turn. What needs it is tried again after it, and one of those at work now hands in first. Once the job has ended, a new one begins with the item and what needs it (`again`), in the same quest and folder; no model is asked for that. The job before stays as it was, and is no longer counted for what became anew.
- **Left out:** what you want no more is closed without being made, and nothing waits for it.
- **Round by round:** an item whose number is to get better (section 14, "Three shapes"). It is done once the best round was tried and is in the main folder. It is not split, and what it was measured with is not sent back.
- **Split:** the parts stand at the end of the list, so no number changes. They come from each of the item's sentences, or the split is refused. What was taken from the item is taken from each part, and a part is about the same files or fewer.
- **Handed over:** another role or model goes on, told what there is so far.
- **Ends** when no item is open. One that is stuck stays so, with the reason, and those that need it wait with it.
- **Kept:** `jobs/{quest}-{n}.md`, written at each step. After the app was closed, what was at work is open again, and whoever takes it up is told that it was begun.
- **A role** says who can do an item. It is a file with the lines of an agent's; the Chat page does not list it. An agent of yours is a role too when its file says `team: may join`; of two of one name, yours is taken.
- **A sub-agent** is a role narrowed for one quest: the role it is made from, what it is told besides, and calls taken from it. It has no call that its role has not. Who tries an item is of another role than who makes it, whatever either is called, and has a call left to see with. A list that breaks one of these is refused with the reason, and so is one with a sub-agent that nothing goes to.
- **Rights** are what the role's file says. For one item some may be taken away; none can be added. An agent of yours whose file says `place: sandbox` is kept there in a quest too, and so is who tries what it made; `place: computer` gives it nothing here. A role that needs what this app has not (a machine on a phone, say) says why, and gets no work.

| to change this | edit this |
|---|---|
| what a role is told, and what it can do | its file, such as [roles/tester.md](../crates/chat/shipped/roles/tester.md) |
| one call of a tool, not all of it | `tools: files.open, terminal`; or what goes from the rest: `without: files.write`. In an agent's file too |
| how often a fault goes back, and how short a wish must be for its own tool to close it | `back` and `short-wish` in [cycles/quest.md](../crates/chat/shipped/cycles/quest.md) (section 14) |
| the rules of a job | [job.rs](../crates/chat/src/job.rs); of what is said meanwhile and sent back, [job/heard.rs](../crates/chat/src/job/heard.rs); of sub-agents, [job/who.rs](../crates/chat/src/job/who.rs); of rounds, [job/rounds.rs](../crates/chat/src/job/rounds.rs); of what is made side by side, [job/parts.rs](../crates/chat/src/job/parts.rs) |
| which tools show their own result, and which only look | `SHOW_THEMSELVES` and `ONLY_LOOK` in the same file |

**Gap:** a tester has no call that writes a file, but a command can write one. Only what it is told keeps it from that. Where one item is made in the sandbox and the next on the computer, the second does not find the files of the first.

## 14. A quest

What you want done, until it is ([super-agent.md](super-agent.md)). It has your words, its job, each who worked on it, what was off, what you were asked, and what came of it. The page `super-agent` starts one, and shows all of them.

```
 given ──► the super agent ──► a reply ──► ended        a question, an idea, or "that cannot be done here"
              │        └────► you are asked, all at once, and it begins again with your answers
              ▼ its job
           next item ──► one who has the role does it ──► another tries it ──► … ──► told ──► ended
              ▲               │ before each prompt: is something off?
              │               ├── no: it goes on, and no model was asked about it
              │               ├── a nudge: said in that chat, and it goes on
              └── this turn ends: someone new, another role or model, split, stuck, or you are asked
```

- **The super agent** is asked at four moments and has other calls at each: at the start (answer, ask, start the job), when you say more (doubt, add, leave out, ask you, or say why nothing has to be done), at a sign (nudge, split, another role, model or person, stop, ask you), and when nothing is left (all is there, doubt, add). What it orders is held against the rules of a job, and what is refused comes back to it with the reason. It sees the record and nothing else, and keeps a memory of its own.
- **The short way:** a reply is one answer of the model. One item that showed itself, or a question that was looked up, is told in the words of who did it, without a sentence that has a number no call showed: no tester, no last look, no summary. One item that another tried needs no summary.
- **No answer** at the start or in the last look: it is asked once more, a little later. Then the quest stops and you are told why; or, where all is made and tried, it ends and says that nobody held it against your words. A reply after a list that was refused is no end either: it is told so once, and then you are.
- **You say more to it** in the box of what is open, at any time; of a part that is made the same box sends it back. While a job goes on section 13 says what comes of it. Before there is one, the super agent reads it with the rest; after the end it is asked anew with your new words and what came of the old, in the same folder. The super agent passes nothing on: the code does, so nothing is lost or said otherwise. "How it went" has your words with who they were put to and what became of them. The box is at the foot of what is open and stays there while you write; on a phone, or where there is little height, it stands above the words. It keeps what you typed until it is sent, and says that nobody has it yet, also while another quest is open or this one ends. In a window that does not do the work there is none.
- **Three shapes of work.** Nobody picks one: the code reads it from the form, and the page shows it. **Once:** it is made, and another tries it. **Side by side,** where two items do not need each other: below. **Round by round,** where the form names a measure:

```
 a way to measure it: made and tried ──► how it is now, measured ──► round: a copy of the best one, one change in it
                                                                       ▲        │ handed in
                                                                       │        ▼ measured by the code, 5 times
                                                     put aside, its copy is removed ◄── better by more than the runs differ, and by 2 %?
                                                                       ▲        │ yes: it is the best now
                                                                       │        ▼
                                                                       └── the number reached, or 3 rounds in a row without gain?
                                                                                │ yes
           wrong: back to the one kept before it, and on ◄── the best is tried ─┴─ right ──► into the main folder
```

  - *The measure* is `measure/run.sh`, an item of its own that another tries. Its last line is the number. What is in `measure/` is kept in the job's file and written anew before each run, so no round is judged by one it changed; a round that changed it is put aside. The code runs it, never who made the round. The number is the middle one of its runs, and what they differ by is what the middle half of them does, so that one slow run says nothing.
  - *Each round is a copy* beside the folder, `quests/shop.copies/shop-1.2/4`, on the same machine. The main folder has nothing of it until the best was tried. Only the code makes the copies and takes the best in, and that asks you nothing: a yes to a command holds in the copies too, since it is the same command.
  - *Taken in* file by file, only what the rounds changed. A file you changed yourself meanwhile is kept beside, in `shop-1.2-yours`, and you are told: nothing is written over in silence. What was kept there before stays, as `name.before`. If you send the item back just then, what was begun is taken in to its end and told, and goes out again unless a later round is better; where nothing was begun yet, nothing comes in.
  - *There is no limit of rounds* that get better. Without any gain the item is told as not done; with less than was wanted it is done, and what needs you says so.
  - *Closed or stopped* at any moment, it goes on from the record: a copy, a run of the measure and the taking in are each done again from their beginning, and only then written down.
  - *At the end* the copies are thrown away.
- **Side by side** each of the items is made and tried in a copy of its own, and the code joins them:

```
              ┌─► a copy of the folder ─► made ─► another tries it ─► joined ─┐
 shared, done ┤                                                               ├─► what needs them, in the folder itself
              └─► a copy of the folder ─► made ─► another tries it ─► joined ─┘
                                                                        │ one at a time, by the code
                                          the same file changed by both ▼
                        an item that joins the two, in a copy of its own ─► tried ─► joined
```

  - *A second begins only when it helps:* its model's server has room for one more, whoever is at work runs a command that takes longer than `long-command`, or waits for a yes. Else they are made one after another, and the line of the quest says why: the model answers one at a time, each command asks you, the folder is too large, the disk has no room, something is measured, or one works in the folder itself.
  - *No more questions than without:* on this computer, as long as commands ask, there are no copies.
  - *One who goes first* has a copy too where another could begin beside it, also at a server that answers one at a time. Where there can be no copies, all is made in the folder itself.
  - *A copy* is `quests/shop.copies/shop-1.2/own`, on the same machine, with `from` beside it: how the folder was when it began. Before one is made it is looked how large the folder is and what is free. Who tries it gets one more copy, so what is left behind there comes along nowhere.
  - *Joined* is only what was found right, all of it or nothing, only the files that were changed or removed, and never `.git`, nor what `left-out` names, but for a name the item itself is about. What was left out so is named in "How it went". A file that became a folder, or the other way round, is joined as such. A file the item is not about sends it back once, with the names; the second time it comes along, and "How it went" has it. It is written down which files are joined before it is done, and done again from there after the app was closed.
  - *The same file changed by two:* the first is in the folder. For the second there is a new item that has both and joins them. What nobody could join stays in its copy, that is kept, and you are told where.
  - *Tried together:* where one was joined to a folder that others had changed, and no item after it sees all, there is a last one that tries the whole. What you sent one of them back with counts first there too, and in an item that joins two.
  - *A question,* a sign and what goes on at this moment belong to one item. The others go on. A stop ends all of them, and what they run in the sandbox too. A join that has begun is finished first, and written down, so nothing is half joined, nor joined again over what you changed since. An item you send back while its copy is only compared is not joined: it is made again first.
  - A round, and a measure, are alone: others at work would change the number.
- **It goes on with an earlier quest** when the super agent names it: then it works in the folder of that one. Where your words name a file that an earlier quest was about, it must say which is meant.
- **Works:** in the folder `quests/{name}`, or side by side in copies of it. Each turn has a chat of its own, `shop-1.3.2`: the second turn on item 3 of the job `shop-1`. The Chat page shows none of them.
- **Something is off** when a call gives the same again and again, an error outlives two different changes, 40 calls hand nothing in and end no phase of a plan, a file is changed that the item is not about, a round goes on changing one file after its one change, "right" is said and nothing showed it, the chat was summed up twice, or the model gives no answer. Waiting for what goes on by itself is no circle, putting a file back is no change outside, and a command that fails without a word has its error in common only with itself. Each is kept, with what was done and whether it came back. Work is never ended for its length: after 120 calls on one item its line says so, and you may stop it. A part that goes in circles as its whole did is not split again.
- **You are asked** one thing at a time. You are shown what the app found it would do, and what a press on it would call. A yes holds once, or for that kind of thing until the quest ends: a command to the letter, one program of the folder with other files of the folder, a page. It holds once and no more for what puts in packages, for a change of what the app ships, for a key, and for a page that hands over a tool that asks. A yes is advised for a few known commands; for any other, a no. Whoever asked and was stopped asks no more, and a late press gives nothing. A yes given in the Chat page is no yes for a quest, and none given for a quest is one for a chat.
- **Which model:** the one its role's file is pinned to; else one picked for the item, if you let the super agent use it; else the app's one model (section 12, "Thinks"). One that is gone gives way to the app's, and the turn says so.
- **Told** in a nutshell, a dive and a deep dive. What the model writes stands only where it names an item of the quest and has no number that is not in it. What needs you and what is not done stand first.
- **Kept:** `quests/{name}.md`, written at each step. After the app was closed it goes on where it was: whoever worked or waited then is gone, and somebody new asks again.
- **Where it runs:** in the one window that is the folder's host, each quest on a thread of its own; in a browser in the one tab that has the turn, and only while that tab is open. The page says which. Two quests in one folder wait for one another.
- **Its name** on the page is the short one the super agent gives it, `called`; until then its first words.
- **What goes on at this moment** is no record: who is answered or runs a command, who waits for the model, for a yes or for another change of the app, since when, and the last call. The window that does the work has it at hand, shows it each second without a reload, and writes it to `now.json` beside the state, at most every 3 seconds, and every 20 when nothing changed. Another window reads it with its time; older than a minute it says that it does not know. Only who is answered, or runs a command, is shown as at work. Waiting for the model is no sign that something is off, and counts for none.
- **What it shares with others:** its runs and its port are its folder's (section 6), and it changes the app only when no chat and no other quest does (section 8). While it waits for one, its line says for whom.
- **Stop** lets go at once. A stop in the last look, or while the summary is written, is a stop as any other: both are made when it goes on. "Go on" begins again from the record, also when it is pressed before the stop has taken effect. One that went wrong is stopped too, with the reason, and stands among what needs you. "Forget it" removes what is kept of it, and leaves the files it made. Its name is kept, so that no later quest begins among them.
- **Ends** when nothing is open and you are asked nothing. What you said yes to is over then.

| to change this | edit this |
|---|---|
| what the super agent is told, and when it answers, asks or gives out work | its file, [roles/super-agent.md](../crates/chat/shipped/roles/super-agent.md) |
| what it can do at each moment, and what it is told then | [lead.rs](../crates/chat/src/quest/lead.rs) |
| the form a split is written in | [form.rs](../crates/chat/src/quest/form.rs) |
| when something is off, and what a nudge says | [cycles/quest.md](../crates/chat/shipped/cycles/quest.md), below |
| how often a measure is run, what counts as better, when it ends | [shapes/round-by-round.md](../crates/chat/shipped/shapes/round-by-round.md), below |
| when a second one begins beside the first, how large a folder is copied, what is never joined | [shapes/side-by-side.md](../crates/chat/shipped/shapes/side-by-side.md), below |
| what the code does with the copies | [quest/rounds.rs](../crates/chat/src/quest/rounds.rs) and [quest/parts.rs](../crates/chat/src/quest/parts.rs); the commands themselves, `COPY`, `COMPARE`, `TAKE_IN` and `REMOVE` in [desk.rs](../crates/chat/src/desk.rs) |
| what is looked at, and which answers follow one another | [watch.rs](../crates/chat/src/quest/watch.rs), `see` and `first` |
| what who works is told | `task` in [work.rs](../crates/chat/src/quest/work.rs) |
| what counts as one kind of thing for a yes | `thing` and `kind_of` in [asks.rs](../crates/chat/src/quest/asks.rs); of a change of the app, `may_hold_for_more` in [desk.rs](../crates/app/src/desk.rs) |
| for which commands a yes is advised | `LOOKS`, `BUILDS` and `RUNS` in [asks.rs](../crates/chat/src/quest/asks.rs) |
| how long the nutshell and the dive are, what is taken out | [depth.rs](../crates/chat/src/quest/depth.rs) |
| how the summary is written | its file, [roles/summary.md](../crates/chat/shipped/roles/summary.md) |
| the order in which a model is chosen | [which.rs](../crates/chat/src/which.rs) |
| which models the super agent may use | the page Models, under Thinking, "The super agent may use it"; off until you say so |
| how the page is laid out, and its words | [super-agent.md](../ui/pages/super-agent.md), `quest-question`, `loops-…` and `loop-…` in [ui/components](../ui/components), `quests` in [ui/words](../ui/words) |
| what whoever works on a task tells the canvas: the one form for all of them | `Told` in [tasks/mod.rs](../crates/app/src/tasks/mod.rs) |
| what the page says of a task: on the map; opened, in short and in its details | [shown.rs](../crates/app/src/quests/shown.rs); [opened.rs](../crates/app/src/quests/opened.rs), its steps read by [steps.rs](../crates/app/src/quests/steps.rs) |
| what it says of this moment, how often that is written, and when it is too old | [now.rs](../crates/app/src/quests/now.rs), `AGAIN`, `STILL` and `OLD` |
| how the places stand and the lines between them, and how narrow a map has one column | [map.md](../ui/elements/map.md), its measures; drawn by [map.rs](../crates/app/src/tasks/map.rs) |
| from how many tasks on each has a small place | `MANY` in [tasks/mod.rs](../crates/app/src/tasks/mod.rs) |
| how wide what is open is beside the map, and what it leaves the map | `quests-beside` in [panes.md](../ui/panes.md) |
| how a flow is drawn, and its signs | [flow.md](../ui/elements/flow.md) and [signs.rs](../crates/app/src/tasks/signs.rs), `sign` |
| what each press does | [tools/quests.rs](../crates/app/src/tools/quests.rs) |
| when a quest is begun, and where | [quests.rs](../crates/app/src/quests.rs) |

### cycles/quest.md

Yours goes over it as with `cycles/request.md` (section 2), and is refused in the same way: then what ships is used, and a notice says so. It is read anew before each look, so a change counts for a quest that is at work.

| key | ships as | range | what it does |
|---|---|---|---|
| `same` | 3 | 2 to 20 | how often a call gives the same, with nothing changed in between, before that is a circle |
| `mends` | 2 | 1 to 10 | after how many different changes one error is a wrong belief |
| `many` | 40 | 10 to 1000 | after how many calls an item that nobody handed in is looked at, and again after as many more. It ends nothing |
| `changes` | 3 | 2 to 50 | how often one file is changed in a round, with no error in between, before that is more than one change |
| `summed` | 2 | 1 to 20 | how often a chat is summed up before somebody new goes on |
| `long` | 300 | 50 to 5000 | the most letters of a result, or of what was said, in one line of the record |
| `around` | 6 | 1 to 50 | how many of the last calls the super agent is shown with a sign |
| `back` | 2 | 0 to 20 | how often an item found wrong goes back to who made it, before it is stuck |
| `short-wish` | 12 | 0 to 40 | the most words of a wish that its own tool's answer can close; 0: another tries each |
| `before` | 6 | 0 to 50 | how many earlier quests the super agent is told of |
| `showed` | 4 | 1 to 50 | how many of the calls that showed an item it is told of |

| key | what it does |
|---|---|
| `nudge-same-result` | said after the fact, when a call goes in a circle |
| `nudge-same-error` | the same, when an error outlives the changes |
| `nudge-nothing-moves` | the same, after `many` calls |
| `nudge-outside` | the same, when a file is changed that the item is not about |
| `nudge-more-than-one` | the same, when a round goes on after its one change |
| `nudge-only-said` | the same, when no tool showed what is called right |
| `decide` | how the super agent is told to decide about a sign |
| `said` | how the super agent is told to see to what you say while the work goes on |
| `text` | under the second `---`: how it holds what was seen against your words, once nothing is left to do |

### shapes/once.md

A shape is a file as well, and yours goes over it in the same way. It is read anew at each turn. It is a kind as any other (section 8): `--call set '{"address":"shape/round-by-round#runs","value":"3"}'`, or Settings, Every part. A number out of its range is refused with its line. Yours is not taken away while a quest that has not ended goes by it: the answer names the quest and its items.

| key | what it does |
|---|---|
| `text` | under the second `---`: what who makes the item is told besides |

### shapes/round-by-round.md

| key | ships as | range | what it does |
|---|---|---|---|
| `runs` | 5 | 1 to 50 | how often the measure is run for one number |
| `least-gain` | 2 | 0 to 50 | by how many percent of the best a round must be better to be kept, also where the runs differ by less |
| `again` | 3 | 1 to 20 | how many rounds in a row without gain end it with the best there is |

| key | what it does |
|---|---|
| `text` | under the second `---`: what who makes a round is told besides |

### shapes/side-by-side.md

| key | ships as | range | what it does |
|---|---|---|---|
| `long-command` | 10 | 1 to 600 | after how many seconds of one's command another begins, where the server has no room for two |
| `most-mb` | 2000 | 1 to 1000000 | a folder larger than this is not copied |
| `leave-mb` | 2000 | 100 to 1000000 | what has to be free on the disk |

| key | what it does |
|---|---|
| `left-out` | names of files and folders that are never joined: what was installed or built. `.git` never is, also when it is not named here |
| `text` | under the second `---`: what who makes a part is told besides |

**What stays in code, and why:**

- That only the code writes the folder while several are at work, one join at a time, and none from another machine: else one would write over the other.
- Which shape an item has, that no round changes its measure, and that the best is tried before it is done: else the number would be reached by changing what counts it.
- Which signs there are, their order, and that each but "nothing moves" and "more than one change" ends at the third time in something that is not tried again: else a circle could go on for ever.
- Which calls change something, which only look, and which show their own result: with a wrong list an item would be closed that nobody saw.
- What may be said yes to, and for how long; the sandbox; that who made an item never closes it.
- "This was begun before and not finished": it is looked for in the record, so as not to be said twice.
- How the tasks are put together from the record. What a role is told besides is its own file.
- How long the nutshell and the dive are: the role that writes them is told the same in its file.

**Gap:** a yes for the quest to a command, such as `npm test`, holds for what its files say by then, and the model writes those. The answer says so. Each different command asks for its own yes on the computer; in the sandbox none asks.

**Gap:** a tester can look at this app's own pages, and cannot press or fill in anything there.

**Gap:** your words are said to all of a quest, or sent back with one item that is made. An item nobody has begun has no box of its own: say it to all. The small boxes are typed into; dictating is at the box at the top.

**Gap:** a number you name anew while the rounds go on is told to who makes them, and the code still goes by the first one.

**Gap:** what a measure is about, such as time, is off while something else keeps this computer busy. More runs help; the code cannot tell.

**Gap:** a quest that is forgotten before its end leaves its copies beside its folder. An app closed in the moment a quest ends leaves them until that quest is taken up again.

**Gap:** a file that two changed is joined by somebody who has both, also where each changed other lines of it.

**Gap:** what was installed in a copy is not joined. Whoever made it is told to say what has to be installed.

**Gap:** what git kept in a copy, such as a commit, is not joined. Only that it was left out is told.

**Gap:** in another language than English the page's own sentences are in it, and what a model wrote is not translated. In a deep dive the lines that come from the record stay in English.

**Gap:** an instance's engine, and another window or program, asks the same server without standing in this line.

**Gap:** an instance's engine asks the app's one model too, but not a server that wants a key given on the chat's page: that key is never written down, and an instance needs the name of a variable that holds it.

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
