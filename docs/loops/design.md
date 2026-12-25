## 10. Loops, side by side, on a canvas

2026-12-23, the person's words: *the super agent is only tasked with creating sub-agents and teams of them. Based on the
task, give it a separate environment, or run within the main one. It makes sure goals follow a structure. Some tasks are
one shot, some get better step by step, some are parallel work. The UI should be like a canvas showing the loops that work
now, where the super agent takes the commands, watches the flows, guides them and judges them.*

This is the plan. What is there today is said with its place in the code (at `881c435`); all else is to be built. The
drawing is `design/loops.html`, with its pictures beside it.

```text
 you ── words ──► super agent ── makes a job: a shape, items, who does each ──► code holds it to the structure
  ▲                 ▲    ▲                                                        │ refused, with the reason: once more
  │ only what       │    │ your words while it runs                               ▼
  │ nobody else     │    └─────────────────────────────┐        ┌─ item ─ main folder ──┐
  │ can answer      │ a sign · the end                 │   ✓ ───┼─ item ─ own copy ─────┼──► ○ the whole ──► told
  │                 │                                  │        └─ item ─ own machine ───┘
  └── canvas ◄── records: item, round, sign, place ◄───┴──── each item is a loop: made ─► tried by another ─┐
                                                                               ▲                            │
                                                                               └── not good: put to it again┘
```

Everything here is something the app has already: whoever works is an engine, and quest, job, item, role and shape are
records. The canvas only draws records.

### What the super agent may do

It makes who works and what they work on, and judges. It has no file, no command and no screen, today and later
(`crates/chat/src/quest/lead.rs`; a test holds that). This is its whole list, by the moment it is asked in:

| moment | calls | today |
|---|---|---|
| you give something | `job.start` · `quest.ask` · or a reply | there |
| something is off | `job.nudge` · `another` · `split` · `role` · `model` · `stop` · `ask` | there; `split`, `role` only while it is made |
| **you say something while it runs** | **`job.tell`** · `doubt` · `add` · `stop` · `quest.ask` | **new** |
| nothing is left to do | `job.doubt` · `job.add` · or a reply: all is there | there |
| always | `quest.list`, `quest.item`, its memory | there |

**One new call**: `tell(item, words)`. The rest are new lines in the form it fills in already (`quest/form.rs`):

```text
- called: Site for Anna's bakery          a short name for the canvas; none: your first words, as today
- shape: side-by-side                     none: once
- who: form tester                        a sub-agent for this quest alone
  - is: tester                            the role it narrows
  - told: an order is a file in orders/; look there, not at what the page says
  - without: terminal
- item: The order form
  - by: builder
  - tried by: form tester                 none: the tester
  - done when: an order sent from the page lies in orders/ as a file
  - where: own                            only to ask for more apartness than code gives
```

- **A sub-agent** is a role with words added and calls taken away. It can do no more than the role it narrows
  (`worker`, `crates/chat/src/roles.rs:86`), so nobody is asked about it. It ends with its quest.
- **A team** is the items of one job with a `by` each. It needs nothing of its own.
- **You are never asked** for a shape, a team, a model or a place. You see on the canvas what was chosen.
- It is not asked after every step. That would cost a call each time and say little: signs are found by code.

### The shapes of work

A shape is a small file, `shapes/{name}.md`: a kind as any other, listed, read, changed and checked by the same calls as
the app's other parts, and taught by the same skill ([one-structure.md](one-structure.md), part D). Yours goes over what ships.

```
---
description: Make it, measure it, make it better, keep the best. For work with a number that can get better.
gives: all             # all | parts | same: what each who makes it is given
at-once: 1             # 1 to 8
judged-by: measure     # tester | measure
again: 3               # 0 to 20: rounds in a row that are no better, before somebody is asked. 0: one round
---
Change one thing in this round, the one you expect most of. Say in one line what you changed.
```

| shape | gives | at once | judged by | again | an example |
|---|---|---|---|---|---|
| `once` | all | 1 | tester | 0 | make the dark look warmer |
| `round-by-round` | all | 1 | measure | 3 | my page opens in 1480 ms; get it under 500 |
| `side-by-side` | parts | 3 | tester | 0 | a site: front page, breads, order form |
| `several-looks` | parts | 3 | tester | 0 | three ways to back up, compared; nothing is written, so all look in the main folder |
| `several-tries` | same | 2 | measure | 0 | two ways to make it smaller, the better one kept |

"Keep watching" is no shape: it is a quest that waits for an hour or an event (section 9, step 5).

**One path of code runs them all:**

1. `ready()` gives the items that may begin: what they need is closed, and fewer than `at-once` are at work.
   Today `next` gives one, and none while one is at work (`job.rs:316`).
2. Each is made, then tried by another, as today. A fault goes back `back` times (`cycles/quest.md`).
3. After a round **code** runs the measure and reads one number. Better: kept. Not better: put aside. The next round
   begins from the best, told what was tried before.
4. The number is reached: the tester looks at the rest, such as "it looks as before". `again` rounds without gain: that is
   a sign, and the super agent gives another idea or ends with the best and says that it did not get there.
5. Parts: when all are closed, the last item, the whole, is tried.

No number of rounds is a limit: as long as it gets better, it goes on.

**The measure** is an item of its own, made and tried first. No round can change its files, else the test is mended in place of
the work. Where there is no number, the shape is `once`: a mark a model gives is no measure.

**Side by side is not faster here.** On this Mac's model server, one request with an answer of 250 tokens took about 10 s, two at
once 28 to 30 s, four 45 to 55 s. What is gained is that commands run meanwhile, that parts do not disturb each other, and that you
see them. So the form says: parts only where each can be used and tried without the others.

### Main or own

| place | what it is | Mac | browser | phone |
|---|---|---|---|---|
| **main folder** | the quest's folder, `quests/{name}` | yes | yes | no machine works there |
| **own copy** | a copy of it on the same machine | yes | yes | – |
| **own machine** | a sandbox of its own with a copy in it | yes | one machine only: they go in turn | – |

**Code chooses**, by the first line that fits. The super agent can ask for more apartness, never for less.

1. It changes the app itself (a theme, a page, words): main, and one at a time in the whole app.
2. It only looks: main.
3. It goes in rounds, or is one of several tries: own copy, so that a round can be thrown away.
4. It is alone at work: main.
5. Several at once: the first stays in main, each other has an own copy. One that must serve a page while another
   does has an own machine. Where there is none, they go in turn, and the page says why.
6. The copy would be larger than the size set for it: in turn, in main.

**How a result comes in.** A part is tried in its own place. Then code compares the copy with how it began:

- what the item is about goes into main. Main as it was is kept, so it can be put back;
- a changed file that is outside the item's `files` stays out, and is told;
- a file that main changed meanwhile is a conflict: an item for somebody who joins the two. Nothing is written over in silence;
- **then the whole is tried in main**, since two right parts can be wrong together.

Rounds come in once, at the end: main never has a round that nobody tried. None of this asks you, since it is the quest's
own folder. A change of the app asks as it does today.

### How a goal is held to structure

Code refuses a job that is not whole, and says why; the super agent mends its own form. Today (`checked`, `job.rs:231`):
each sentence of yours has an item or a reason why not, each item has who, "done when" and only needs before it. New:

- the shape is there, and what it needs too: a measure that ran once and gave a number; or two parts or more that do not
  need each other, and a last item that needs them all;
- who tries an item is not who makes it, and can see what is made;
- a sub-agent narrows a role that is there;
- a change of the app names the thing and the key, `theme/Evening#dark.color-background-surface`, once those are built.

Code sees *that* "done when" is there, not whether it is wise. That is for the look back at the end, and for you.

### Who judges

| who | what | when |
|---|---|---|
| **code** | the number of a round; the signs of section 4 | each round, each step |
| **the tester**, or a sub-agent made from it | one item against its "done when", with the call that showed it | after it is made |
| **the super agent** | the whole against your words | when nothing is left |
| **you** | whatever you like, with *Send back* | any time |

**A part that is sent back takes the whole with it.** Today `doubt` opens only the item itself (`job.rs:444`), and what was
built on it stays ticked. It must be tried again too: not made again, tried.

### Guiding

- **There is one box.** With no loop open it gives a new quest. With one open it speaks to that one: *To: Site for Anna's
  bakery ×*. The × or Escape speaks to the super agent again.
- **Tell it:** "also…", "not that…". The super agent reads it before the next step and tells whom it concerns, adds an item, or
  sends one back. A "not" is kept with what must not happen and told to all. How it was taken stands beneath your words in *How
  it went*. Whoever already works hears it at their next step; nobody is stopped for it.
- **Send back:** at an item that was found right. The box then asks *What is not good enough?* A reason is needed; it goes to the
  letter to who does it. Code does this, without asking a model.
- **Stop:** the whole quest, as today. One item: say so in the box.

### The canvas

This is how it was first drawn. Since 2026-12-24 the page is a map ([super-agent.md](../super-agent.md), 8): `map` and
`place` came for `loops`, `beside` for the open loop in the middle of the page, `super-tile` for the sentence, `loop-line`
for `loop-item` and `loop-went`. What follows is that first drawing: where the two differ, the map is
right.

Three questions, in this order: does anything need me, what goes on, is it going well.

| part | made of | what it says, and from where |
|---|---|---|
| the box | `quest-box`, with whom it speaks to | – |
| the sentence | new component `loops-stand`: `page-title`, `label` | counted by code: *Nothing needs you. 3 go on · nothing is off* |
| what needs you | `quest-question`, with the loop's flow under it | the oldest question whole, each other one as a line; what waits for it |
| a loop | new component `loop-tile` | name; who does what, for how long; what was off |
| its flow | **new element `flow`**, small and large | the drawing below |
| the canvas | **new element `loops`** | places the tiles, folds them, holds the open one; its sizes are in its file |
| a loop, open | new components `loop-open`, `loop-item`, `loop-went` | your words, what must not happen, the flow large, how it went |
| done | new component `loop-done` | the nutshell, uncut; the thing itself where it can be shown: bars, a theme's colours |

**One drawing in two sizes.** A tile has the loop's flow small, and the open loop has the same flow large. Time goes to the
right; in a column narrower than 720 it goes down, with nothing lost. A press on a tile is going nearer: the tile is the
nutshell, the open loop the dive, *All of it* at an item the deep dive. For a quest that is done, today's dive stands there.

| sign | means |
|---|---|
| ✓ | seen and good |
| ring with a full centre | at work |
| arrow that turns back | put to it again: a fault, a nudge, or sent back |
| empty ring | to come, or it waits, and then the words say for what |
| dashed frame | a place of its own; its words stand beside it |
| bar | a round. Green: the best. Hollow: not kept. Dashed: goes on, no number yet. The line across: what is wanted |

Rules that keep it calm:

- **Orange means you**, and nothing else. A nudge and a sending back are grey: somebody sees to them already.
- *Nothing is off*, never *all goes well*: code knows only that no sign was seen.
- One that waits says so: *waits for the model*, after a minute of it. Time is in minutes. Nothing blinks or turns; a card
  that comes and a sign that changes move once, by the app's springs.
- Tiles stand in the order they were given. Only what needs you goes to the top. Nobody arranges anything.
- One with several at once takes the whole width; others share a line.
- From seven on, those that go well take two lines each; nine are shown, then *Show all 29*. One that needs you or is off
  is never folded.
- Every tile, card and answer is an element, so it can be reached by keys (Tab, arrows, Enter, Escape) and spoken; only the lines
  are drawn, and they are few and straight.
- A part is drawn only once its record is there. With today's records: one-shot tiles, items in a line, questions, nudges.

**Facts.** From the records, today: words, items with their needs and state, who works, nudges, questions. New in the records:
name, shape, place, rounds, what you said and what became of it. New and **kept in memory only**: what somebody does this moment, the last
call and its result, since when, and that they wait for the model. A write for each step would load the whole page anew each second
(`keep_looking`, `crates/app/src/quests.rs:325`). The canvas looks at them once a second while it is shown and something runs, and draws only
when a word changed.

**Words** stand in `ui/words` under `quests`, in both languages; numbers in the files of elements, shapes and cycles; colours are
tokens that exist.

### In which order it is built

Lines are estimates; tests come to about as much again. In each step the engine's part comes first.

| | step | new in code | lines | what proves it |
|---|---|---|---|---|
| 1 | **What goes on is seen** | requests wait in line for each model server, one at a time on this Mac's, the oldest quest first; waiting is no sign. What each does now, set where the calls are counted (`turned`, `quest/work.rs:306`). `called`. What needed a doubted item is tried again. Then: the sentence, `loops`, `flow`, tiles, the open loop | 200 + 650 | two quests at once: one says *waits for the model*. A part is sent back, and the whole is open again. Pictures at the nine sizes of `--check`, no two cards on each other |
| 2 | **Guide and judge** | your words into the record; the new moment and `tell`; sending back by you; `who` and `tried by`. Then: the box speaks to a loop, *Send back*, *How it went* | 380 + 170 | "no prices with cents" said while it runs is in what comes out. No sub-agent can call what its role cannot |
| 3 | **Shapes, and rounds** | the kind `shapes` (`crates/chat/src/kept.rs:26` and `:63`) with `once` and `round-by-round`; measure, rounds, best; copy, compare, take in, remove for both machines. Then: the bars | 700 + 120 | a page that opens slowly gets faster over real rounds; a worse one is not kept; the measure cannot be changed |
| 4 | **Side by side** | `ready()`, several turns in one quest on its one thread; a question holds only its own item; a yes names its folder; own machine; joining. `side-by-side`, `several-looks`, `several-tries`. Then: the fork | 650 + 120 | three parts made at once, the same file changed by two: a conflict is told, nothing is lost, and the whole is tried |

Each is of use alone: 1 for the one-shot quests of today, 2 for every quest, 3 with one worker, 4 last because it is seldom needed.

**Traps seen in the code.** Stop keeps one waker (`crates/engine/src/react.rs:274`), so several turns must be asked from one place. Who
asks is taken from the last unfinished turn (`quest/asks.rs:181`), which would name the wrong item. A quest's wishes are served one
after another (`take_wishes`, `quests.rs:359`), so one long command would hold all. A machine has one page to look at, so testers on one
machine take turns. An older app refuses a record with new lines.

**Not known yet.** Whether the local model picks the right shape, writes a measure that can be run, or splits so that the parts
fit: all ten tasks of the trial became one item or none. Try it in step 3 with real tasks before step 4 is built. How long a copy and a second
machine take was not measured. Nothing here was drawn in the app yet; the pictures are made in a browser. Screen readers are reached
only on the Mac, and iOS is not asked whether movement is to be reduced.
