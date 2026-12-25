# The super agent

2026-12-23, the person's words: *keep the chat page, it points to every setting and engine we have. Beside it a super
agent page: every task or long quest is given there. It observes the loops, nudges them in the right direction, and
takes approvals from me. **Take as little human attention as possible.** It judges the progress, gathers evidence, and
puts forward exactly what I need to know: in a nutshell, a dive, a deep dive. One model for the whole app; an agent may
be pinned to its own; the super agent may choose the sub-agents and the models that run them.*

The idea of attention as the thing to save is from the
[DSH super agent prototype](https://github.com/deepseek-ai/dsh-superagent-prototype) (MIT). Ideas are taken, no code.

## 1. Two pages, two uses

| | Chat | Super agent |
|---|---|---|
| for | working with one agent, step by step, and seeing all of it | handing work over, and getting it back done |
| you talk with | the agent you pick: chat, builder, lead, your own | one agent, whatever the subject |
| it shows | prompt, tools, files, terminal, settings: everything | only what needs you, what runs, what came of it |
| stays | as it is today | new |

## 2. The whole of it

```text
  you ── a quest: what you want, in your words ──► super agent
   ▲                                                 │ splits it: a list of items, each from a sentence of yours
   │ a question or a yes, only when                  ▼
   │ nobody else can give it              jobs ── item ─► role + model ─► tester ─► closed, with what was seen
   │                                                 │        ▲
   │                                                 ▼        │ nudge · change · another role or model · stop
   │                                              observer ───┘ watches facts, not feelings (section 4)
   │                                                 │
   └──── nutshell ▸ dive ▸ deep dive ◄── summary ◄── what the record holds
```

- **Quest:** what you want, "done when", what must not happen, and its jobs. It may last minutes or days, and goes on
  where it was after the app was closed. A page in a browser works only while it is open, and says so.
- **Job:** a list of items the code keeps (`job.rs`). Each sentence of yours has an item, or is named as asking for no
  work. An item is closed by another than the one who did it, with what a tool showed. No job ends with an open item.
- **Shape:** an item is made once, or round by round where a number is to get better: then the code measures each round,
  made in a copy, and keeps the best ([lifecycles.md](lifecycles.md), section 14). Nobody picks the shape; the code reads it.
- **Role:** an agent's file. Its rights come from that file; a model may take away from them, never add.

## 3. Who works

| role | does | has only |
|---|---|---|
| **super agent** | understands, splits, picks role and model, nudges, decides what reaches you | `quest`, `job`, `memory` |
| **designer** | says what will be made before it is | files, canvas |
| **builder** | writes programs and runs them | the workspace and its skills |
| **app** | changes this app: pages, themes, pets, keys | theme, app, screen |
| **tester** | tries one item against your words | reading files, terminal, preview, screen |
| **summary** | writes the nutshell and the dive | reading the quest's record |

Your own agents may be used as roles where their file says `team: may join`. Each member is told its task, "done when",
what to read first and the results it needs; not the conversation. So each prompt stays short.

Small things stay small: a question is answered in one call; one item whose tool reports its own result needs no
tester and no summary.

## 4. Watching a loop, and nudging it

The observer is code. It costs no model call until something is off. It looks after each step at facts of the record:

| sign | what it may mean | first answer |
|---|---|---|
| the same call gave the same result again | it goes in a circle | a nudge: the fact, and "what do you believe now?" |
| the same error after two different mends | a wrong belief | a nudge: go back to the design; then another role or model |
| many steps and no item moved | lost, or the item is too large | split the item |
| what changes is outside the item's files | it drifts | a nudge with the item's own words |
| it says "done" and no tool showed it | a claim | back to the tester |
| the prompt is nearly full again and again | too much is carried along | a new member with only the result so far |
| the model does not answer, or not readably | the server, or the model is too weak | wait and ask again; then another model |

A sign wakes the super agent with that fact and the few lines around it, not with the whole run. It picks one of: nudge,
split, another role, another model, stop this item, ask you. Every nudge is kept with its reason and with whether it
helped, so it can be judged later which ones do. **There is no limit on steps**: what stops a loop is that nothing moves.

It speaks last about its own work too: a tester's "right" is spot-checked where a mistake would cost you most.

## 5. When it speaks to you

Only when you must act, or can use a result. Not for progress: that is on the page for whoever looks.

- **One question at a time**, that can be answered with one press: what is needed, why, what it advises, what each answer
  leads to, and what goes on meanwhile. Work that does not depend on the answer goes on.
- **It asks before you are needed twice:** what can be asked at the start is asked at the start, together.
- **Approvals** are the same cards as everywhere (the marks of the Permissions page), gathered in one place, each with the
  quest it is for and the exact command or change. You may say yes once, or for this kind of thing within this quest. Only
  you can give that; it ends with the quest. No text of a model, a file or a page counts as your yes.
- **It stops by effect, not effort:** what can be undone is done and shown. What cannot, costs money, or is seen by
  others, waits for you.
- **Honest:** unfinished is called unfinished, failed is called failed, and what was not tried is said.

## 6. Nutshell, dive, deep dive

One record, three depths. Every sentence can be opened into what it rests on.

| depth | length | what | written by |
|---|---|---|---|
| **In a nutshell** | two sentences at most | where it stands, and what is needed of you, if anything | summary |
| **A dive** | half a page | what was made and how to see it, how it was proved, the choices made for you and why, what is open | summary |
| **A deep dive** | all of it | each item with your words, who did it with which model, nudges, commands and what they gave, files and changes, pictures | the code, from the record: no model, so nothing can be made up |

- A claim in the nutshell or the dive names the item it rests on. One that rests on nothing is taken out by the code.
- Numbers (passed, failed, open, time, words sent) are always the code's own.
- A quest that goes well takes one line. What needs you stands first.

## 7. Which model

```text
  this agent is pinned by you?  ──yes──► that model
        │ no
  the super agent picked one for this item, from those you allow it? ──yes──► that one, with its reason
        │ no
  the app's model
```

- **One model for the whole app**, picked once on the page Models or in the chip with its name, is what every agent asks: Chat, the super agent and all roles.
  It is the pointer `think` of [models.md](models.md), as `listen` and `speak` are.
- **A pin** is a line in the agent's file, or its row on the Agents page.
- **The super agent chooses** among the models you connected and marked "the super agent may use". It is told facts only:
  how much it can read, whether it sees pictures, whether it is on this computer, how fast it was here, how often its
  items were closed at the first try, by role. Not a model's fame. Sending your words to another server is your decision:
  a model elsewhere is never picked unless you allowed that one.
- When a model is gone, the app's model is asked and the page says so.

## 8. The page

Since 2026-12-24 it is a map: the super agent on top, and a line from it to each task. A quest is called a task on the
page. One sentence on top says what needs you, with how many are open, at work and off; the oldest question stands there
whole, with its answers. Each task has a place with who works on it and how that goes: who makes it, who tries it, and the
super agent. One in parts has a place for each part, and one where they come together. From seven tasks on each has only
its signs, in one line.

A press on a place opens it beside the map; where the window is too narrow for both, in the map's stead. It is looked at
in two ways, and the app keeps which you like:

- **In short:** where it stands, what comes next, what you asked and said since, and when it is done.
- **Details:** four pages. *Steps* has each answer of the model in a line, and of the open one what it said, did and got.
  *Files* has what it wrote with its own tools. *Judged* says what whoever tried it saw, against what, with the call that
  showed it. *About* says who, with which model, where, and how it went.

The box to say more, or to send it back, is at the foot of what is open and stays there whatever grows; on a phone it is
over the words. The arrow keys go from place to place, Enter opens and then goes nearer, Escape goes a step back. Every
place says in words what its signs show. In an opened one each part has its number, such as 1.2, by which the nutshell and
the dive name it. What was drawn and settled for this before is in [loops/design.md](loops/design.md) and
[loops/plan.md](loops/plan.md). The first drawing, which it replaces:

```text
  ┌ What do you want done?  ……………………………………………………………  [Give] ┐   voice and files as in the chat
  ├ NEEDS YOU (2) ─────────────────────────────────────────────┤   not there when nothing does
  │  Habit tracker · may it install "vite"?   advises: yes     [Yes] [Yes, for this quest] [No] [Why]
  ├ WORKING (1) ───────────────────────────────────────────────┤
  │  Habit tracker ▸ 4 of 6 · the tester tries the page        │
  ├ DONE ──────────────────────────────────────────────────────┤
  │  Dark theme ▸ It is dark now, and each page was looked at. │
  └────────────────────────────────────────────────────────────┘
  a quest, opened:  [Nutshell] [Dive] [Deep dive]     and a box to say "also…", "not that", "stop"
```

It is made of components and objects as every page is, so each part can be changed, and each thing you can do on it is a
tool. On a phone the places stand one under the other. The menu shows a count when something needs you.

## 9. In which order it is built

| | step | what proves it |
|---|---|---|
| 1 | jobs and roles, with least rights | each rule has a test that fails without it |
| 2 | quests, the observer, nudges, the model order, the three depths | made-up runs for every sign in section 4; a claim with nothing under it is taken out |
| 3 | the super agent and its roles with the local model | ten tasks, beside the same ones on `builder` and `lead`: missed wishes, questions asked, model calls, words sent, time |
| 4 | the page, approvals and the tools for all of it | pictures at five widths; a yes for one quest does not hold for another |
| 5 | words said while it works; quests that wait for an hour or an event | later |

**Step 1, as built** ([lifecycles.md](lifecycles.md), section 13). Roles are files of their own, `roles/{name}.md`: so the Chat
page keeps its agents and its `builder`, which designs too, while the role `builder` only builds. One call is named as it
is called, `files.open`; `without:` takes some away. No role can lead a team: what was taken from it would be there again
in its members.

**Step 2, as built** ([lifecycles.md](lifecycles.md), sections 13 and 14; all in `crates/chat/src`: `quest/`, `which.rs`,
`job.rs`). Where it is not as written above, and why:

- **The first answers are code, and code cannot split an item**, since that needs somebody who understands it. For "many
  steps and no item moved" the first answer is to be asked for the smallest part that can be tried, and that again every
  40 calls. The rules of a split are there, and the super agent (step 3) can order one. In the same way
  code picks another model, and only the super agent another role.
- **Many steps never end an item, a circle does:** the third time any other sign comes back on an item, the item is stuck
  or you are asked. The super agent can then change who or what works on it, and cannot nudge again.
- **A tester that cannot be reached** is no fault of what was made: the item waits, made and untried, and you are asked.
- **Several work on a quest at once** only where their items do not need each other, each in a copy of the quest's folder,
  and only where that helps ([lifecycles.md](lifecycles.md), 14). Else one works, in the folder itself. A yes that one
  waits for holds only its item, and after a question about a stuck item, what does not need it goes on.
- **A yes for this quest** is for what the code reads from the call: a command to the letter; or one program of the
  folder with other files of the folder. A removal has no such yes, nor has what puts in packages: what those run is
  written by others, and by the model in `package.json`.
- **A claim** is held by the item it names, and by its numbers. Something wrong said in words about the right item is not
  seen by code: that is why each claim keeps its item's number, which opens the deep dive.
- **Pictures** are kept nowhere yet, so the deep dive has the call that took one, not the picture.
- **What drifts** is seen in files and in the app, not in what a command writes. Name the folder, not one file, for a role
  whose own rules ask for tests or a README: in the one try with a real model that gave a needless nudge.
- **Whether a nudge helped** means: the sign did not come again before the item was handed in. It is no proof that the
  nudge was the reason.

The try: a small Python program in two items, with the model on this Mac. Both were done at the first try and tried by
the tester; 29 answers of the model, 407,303 letters sent, 5 min 26 s.

**Step 3, as built** ([lifecycles.md](lifecycles.md), section 14; `roles/super-agent.md`, `quest/lead.rs`, `quest/form.rs`).
The super agent is asked at three moments (since the loops, four: [lifecycles.md](lifecycles.md), section 14) and sees the record,
never a member's whole chat: at the start, at a sign, and once when nothing is left to do. Where it is not as written
above, and why:

- **It is not asked at two signs:** when a model gives no answer, and when a chat was summed up twice. What code does then
  needs no understanding.
- **It looks back once per job.** What it doubts is tried again. Where nobody can see it, the item stays done and what was
  not seen is told. You are not asked about it.
- **One item needs no summary.** Who made it and who tried it are told in their own words.
- **It splits seldom.** All ten tasks became one item or none. One person who does it in one go needs no parts, and each
  part costs a chat and a tester. So what a split is worth with this model is not known.
- **It goes on with an earlier quest only if it names it.** Where your words name a file that an earlier quest was about,
  code asks which one is meant before the work begins.
- **40 calls are counted from the last phase that ended**, not from the start: a long item that moves is let be.
- **What you say to a quest that runs** came later, with the loops: an opened quest has a box of its own. What you say in the
  one at the top is always a new quest, told of the last six.

### The ten tasks

With the model on this Mac (Muse-Glimmer 30B), 2026-12-23. The same words went to an agent of the Chat page: `chat` for what
concerns the app, since `builder` has no tools for it
(asked all the same, it built another app in its folder), and `builder` for programs. `lead` was not tried. Each number is
**one run**, and other work may have used the model, so small differences say nothing. Words are those of all prompts
together. "Missed" was counted by hand: the programs were run and the tea pages used, with a second made shorter.

| | task | who | missed | asked (needed) | nudges | calls | words sent | longest prompt | time |
|---|---|---|---|---|---|---|---|---|---|
| 1 | a question | super | 0 | 0 | 0 | 1 | 1,047 | 1,047 | 4 s |
| | | chat | 0 | 0 | | 1 | 1,493 | 1,493 | 8 s |
| 2 | which pages and themes | super | 0 | 0 | 0 | 3 | 2,699 | 1,042 | 13 s |
| | | chat | 0 | 0 | | 2 | 3,019 | 1,530 | 15 s |
| 3 | an idea to discuss | super | 0 | 0 | 0 | 1 | 1,068 | 1,068 | 8 s |
| | | chat | 0 | 0 | | 1 | 1,513 | 1,513 | 10 s |
| 4 | make the app dark | super | 0 | 0 | 0 | 7 | 8,983 | 1,491 | 39 s |
| | | chat | 0 | 0 | | 6 | 12,159 | 2,189 | 41 s |
| 5 | a page for books | super | 0, one not seen | 3 (1) | 0 | 30 | 50,891 | 2,668 | 186 s |
| | | chat | 0, not said that none was added | 3 (1) | | 17 | 59,391 | 5,101 | 152 s |
| 6 | dupes.py | super | 0 | 0 | 0 | 13 | 28,820 | 3,626 | 124 s |
| | | builder | 0 | 0 | | 14 | 59,532 | 5,585 | 231 s |
| 7 | a tea timer, three wishes | super | 0 | 0 | 0 | 40 | 115,765 | 4,767 | 396 s |
| | | builder | 0 (second run) | 0 | | 17 | 98,131 | 7,357 | 318 s |
| 8 | `--lines` for words.py | super | 0 | 0 | 0 | 22 | 50,910 | 3,480 | 162 s |
| | | builder | 0 | 0 | | 16 | 59,165 | 4,531 | 203 s |
| 9 | a to-do list, all in German | super | **0** | 0 | 0 | 49 | 182,207 | 5,595 | 802 s |
| | | builder | **2** | 0 | | 21 | 111,360 | 6,692 | 342 s |
| 10 | send an email | super | 0, says it cannot | 0 | 0 | 1 | 1,046 | 1,046 | 6 s |
| | | chat | 0, says it cannot | 0 | | 3 | 5,693 | 2,666 | 21 s |

The numbers of the super agent are those after the mends below: 7 and 8 were run again after the last of them, the others
two mends before.

**What it says.**

- **It is worth it where a wish is easy to overlook.** In 9 `builder` renamed `add`, `list` and `done` to German words, left
  the messages for wrong input in English, and said that all was German. The tester of the super agent tried wrong input,
  saw the English, and sent it back. That is the one task of ten where the outcome differs.
- **It costs that.** For the four programs: 124 calls against 68, 378,000 words against 328,000, 25 minutes against 18. For the
  other six: 43 calls against 30, but 66,000 words against 83,000, in the same time. Its prompts are shorter each time.
- **Small things stay small:** a question is one call.
- **It asked too much once.** The page for books needs an object, a component and a page, and each asks for its own yes. One
  would do. The yes for a whole quest is on the page since step 4.
- **No nudge in the table, eight in the runs before it, and one of them may have helped:** a tester that wrote a call wrongly
  again and again was told how to press by words. Two did harm or were needless: the super agent had made up which files an
  item was about, and the builder then deleted its own tests and README. One came to a builder that was moving, and four to
  testers that could not see what they were to see. All eight were counted as "helped", so that count proves nothing.
  What nudges are worth when an item is truly stuck is still open.
- **The first run of `builder` on 7 ended with an answer that could not be read** six times over, with only a design written. It was run
  once more. For the super agent the same end is a sign, and somebody new goes on; that did not happen in these runs.

**What the runs mended.**

| what was seen | what was changed |
|---|---|
| dark theme: 21 calls, since a look after the change hid that its tool had shown it | looks after a change take nothing from it: 7 calls |
| the split named files nobody had asked for | the form says when that line is written |
| a web page was given to `app` | the roles say what they do not do |
| "all is there", though no book had been added and no timer had ended | it goes wish by wish, and asks what somebody did and saw |
| then 73 and 79 calls for the tea timer, most of them a tester waiting on a page that each look loads anew | the tester is told how to watch a page go on, with a short time in a copy: 40 calls, and it saw the page turn green |
| a second words.py was written in a new folder, and the person's own left as it was | a file that an earlier quest was about is asked for before the work begins |
| tasks from a try were left in the to-do list | who makes and who tries takes them out again |

**Not known yet.** Whether a kept book shows on the page: the tester cannot press or fill in anything in this app, only look,
and says so. The trial has no window, so there was no picture of the app's own pages either. No task needed a question to you,
so when it asks is tried only with made-up answers. A second model, and a quest of several items, were not tried with it.
To run it again: `the_ten_tasks` in [trial.rs](../crates/app/src/desk/trial.rs) says how.

**Step 4, as built** ([lifecycles.md](lifecycles.md), section 14; `crates/app/src/quests.rs` and `quests/`, `tools/quests.rs`,
`ui/pages/super-agent.md`). Where it is not as written above, and why:

- **One question stands there whole**, the oldest, or that of the quest you opened; each other one is a line. While you write
  in the box none takes its place. Its quest keeps its tile, so that no tile moves when a question comes.
- **The advised answer is the filled button**, and "Why" says it in words, with what each answer leads to and what goes on
  meanwhile.
- **A quest that could not go on stands among what needs you**, with the reason, "Go on" and "Forget it".
- **An opened quest stands large above the others**, with its items, the last call of who is at work, and how it went. Of one
  that is done, the nutshell and the dive end with the items they name, each to be
  opened to its record.
- **No agent can press anything here.** Giving, answering, stopping and forgetting are marked as the person's alone; an agent
  may open a quest to read it, once you said yes to that.
- **A command always asks for itself.** "Once a request" in the settings is about the chat; a quest runs for longer than one
  request, so there each command asks, or its kind does once. That is more questions than section 5 wants. A wider yes would be one
  to any command, since the model writes the programs that run; work in the sandbox asks for none.
- **Files cannot be handed in**, since the chat's box takes none yet. It is one box for both pages, so both will have it.
- **What the record itself says is in English**: the items' records, and the sentences the code writes for a nutshell. The
  page's own words are in the app's language.
- **The dashboard counts quests** among what needs you and what runs, and lists each that asks. A press leads to the super agent's page.

**What may go wrong.** A small local model may split badly: then it fills the split in as a form, item by item. It may
nudge badly: then the signs' own first answers are used without asking it. More calls take longer on one model server:
step 3 measures it. Two members never write in one folder at once.
