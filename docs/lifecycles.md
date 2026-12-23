# Life cycles

How each thing in this app begins, changes and ends, and which file or line you edit to change that.

Three things to know first:

- **A record** is a text file. The lines between two `---` at its top are its settings, one `name: value` on a line; the text under them is for the model. A name the app does not know is refused.
- **Shipped and kept.** The app brings its own files, compiled into the program: after you edit one, build the app again. When you change such a thing inside the app, a copy of yours is kept and is read instead. From then on, editing the shipped file changes nothing for you until your copy is gone.
- **Where yours are kept.** On a computer, in `state/`, in the folder the app starts from (the agents in `state/chat/`). In a browser, in databases that the browser keeps: there you have no file to open, so use the app's pages, or edit the shipped file and build.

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
- **Ends:** with delete. Clear and delete are refused while the agent works.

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
- **Stop** ends the waiting at once, and the command that runs in the Linux machine. A program the agent started to run on its own goes on.
- **Kept:** each message, as it comes, in the agent's history. How the request ended is its last line.
- **Ends** as one of the four states of `RequestState` ([state.rs](../crates/chat/src/state.rs)): Replied, Stopped, Unread, Failed. A request with none was cut off, for example by a closed page. It does not go on by itself.

**Compaction** (making the history short): when the prompt fills 80% of what the model can read, one extra model call sums up the older messages. The last 6 stay whole. Nothing is erased from the kept history. If the summary fails, all stays as it was.

| to change this | edit this |
|---|---|
| when compaction starts | `pub const COMPACT_AT: usize = 80;` in [compact.rs](../crates/engine/src/compact.rs) |
| how many recent messages stay uncut in the prompt (a long older one is shortened) | `const WHOLE: usize = 12;` in [history.rs](../crates/engine/src/element/history.rs) |
| how many rounds are allowed | a line in the agent's file: `max_steps: 40` |
| the form of an answer | [React.md](../crates/chat/shipped/responses/React.md) |
| which model, and how much it can read | Model and server, on the Chat page |

The chat page says under the last message how the request ended, when it failed or was stopped.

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

## 6. The Linux machine in the page

A whole small Linux runs inside the browser page. Agents write files and run programs there.

```
 Asked ──► Running ──► Ended     stopped, or its program ended
   │          └──────► Closed    the page was closed or loaded again
   └──► Failed                   the reason is shown

 a program started in it:  running ◄──► suspended ──► ended
```

- **Starts:** you start it on the Server page, or an agent needs it for a file or a command. It can also start when you open a chat whose agent has a folder in it.
- **Disk:** one for each browser. What is written stays after a reload, up to 8 GB.
- **One for all tabs:** only one tab can run the machine on that disk. Another tab is told so, and you can take the machine over there; it then stops in the first tab.
- **Commands:** each is stopped after 600 seconds, or by Stop in the chat (halt), which leaves the machine on. A program meant to go on, such as a server, is started as a run: it has a name, and can be suspended, resumed and stopped.
- **Preview:** shows a page that a program in the machine serves. It does not load again by itself.
- **Reload:** the machine and all programs in it end. The files stay. Nothing starts a program again for you.
- **Ends:** you stop it. The files go only when you delete the disk.

| to change this | edit this |
|---|---|
| where an agent works | its line `folder: dev/builder` |
| how long a command may take | `MOST_SECONDS` in [work.rs](../crates/app/src/sessions/work.rs) **and** in [tools.js](../unkernel/tools.js) |
| which addresses it may load packages from | the list `HOSTS` in [web.mjs](../unkernel/web.mjs) |
| when the machine starts, and for whom | [work.rs](../crates/app/src/sessions/work.rs) |

**Muddle:** the code calls this one thing a session, an instance, a machine and a kernel. The time limit is written in two files, and both must change.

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

A page, a theme, a pet and the wallpaper are texts or pictures that you, or an agent, can change while the app runs.

```
 by chat:  written ──► checked ──► you are asked ──► Allow: kept, shown at once
                          │              └────────► Refuse: nothing changes
                          └──► a mistake: refused, with the reason

 by you:   a new page or pet ──► checked ──► kept
           a change to one ──► checked ──► waits ──► confirm, or discard
```

- **Starts:** you pick a theme, a pet or a wallpaper in Settings, or you ask an agent that has the tool `app`. A page or a pet text of your own goes in by an agent, or by the command line's `--call save_ui`.
- **Without asking:** an agent may choose which page, theme or pet is shown. It asks before it writes one.
- **Kept:** `state/pages/{name}/page.md`, `state/pets/{name}/pet.md`, `state/themes/{name}/theme.md`. What is shown now is in the preferences.
- **Shipped ones stay.** You add your own beside them. Only three shipped pages (dashboard, home, settings) can show a text of yours instead, and can be put back.
- **Wallpaper** is a value of a theme. Pick one on a shipped theme and the app makes your own copy of that theme for it.
- **Ends:** you or the agent remove it. The theme shown now cannot be removed: show another first.

| to change this | edit this |
|---|---|
| a shipped page | its file, such as [settings.md](../ui/pages/settings.md): `- label.heading: Look` |
| a shipped theme | its file, such as [abyss/theme.md](../themes/abyss/theme.md): `- color-accent: #008C9E` |
| a shipped pet | its file, such as [patch/pet.md](../pets/patch/pet.md): `- item-done: tilt` (more in [pets.md](pets.md)) |
| the wallpapers the app draws | [wallpaper.rs](../crates/app/src/wallpaper.rs) |
| what an agent may do, and what asks you | [may.rs](../crates/app/src/tools/may.rs): `("save_ui", Asks),` |

**Muddle:** a change to a page waits for a confirm when you make it, but is kept right after your Allow when an agent makes it. The app says that yours waits, but no page has a button to confirm it: that is `--call confirm_ui`.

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
