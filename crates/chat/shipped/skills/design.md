---
description: show a design on the canvas before there is code
tools: files, canvas
---
DESIGN.md says what is to be built and why. The canvas shows the same, so the person can walk through it and steer before code is written. The two never disagree: a name, a field or a step is the same word in both, and in the code.

When a picture helps:
- What the person will see and press: a `mockup`. Nearly every app with a page needs one, of two screens or more.
- What happens in which order, or which states there are: a `flow`.
- Three things or more that point to each other: `objects`. For fewer, a list in DESIGN.md is enough.
- A `drawing` only for what none of these shows: a map, a layout of a room.
When words are enough: a decision and its reason, one rule, a command with no page. Then show nothing.
A small project has at most three parts. One good mockup is better than three thin ones.

A mockup is the app itself with real example data, not a description of it. Every screen can be reached and left by a button:
```
canvas.show(screens, mockup, <<<
## list
Two books to read
- card: Dune
  - label: Frank Herbert, 1965
  - tag: reading
- card: Emma
  - label: Jane Austen, 1815
- button: Add a book
  - shows: add

## add
- input: Title
- select: Shelf
  - option: To read
  - option: Reading
- row
  - button: Save
    - shows: list
  - button.quiet: Cancel
    - shows: list
>>>)
```
The elements are those of a reply; the skill elements has them all.

A flow is the main way through, a line for each step in the order it happens. Two to five boxes, each a part of the app or the person; the way back is a step too. States are written the same way:
```
canvas.show(life, flow, <<<
person -> page: presses Save
page -> store: writes the book
store -> page: gives the list back
page -> person: shows it with the new book
>>>)
canvas.show(states, flow, <<<
to read -> reading: starts it
reading -> read: finishes it
reading -> to read: puts it back
>>>)
canvas.step(life, 2)
```
Objects, with what points to what:
```
canvas.show(things, objects, <<<
Book
- title: text
- shelf: -> Shelf
Shelf
- name: text
- place: number
>>>)
```

Then ask the person in one sentence to walk through it, and wait. What they write under a part reaches you as "On the canvas, the part screens, the screen add: …".
- Change that part with canvas.show under the same name: it changes in its place. Give its whole text, with only what they asked for changed.
- Change DESIGN.md in the same answer when it says the same thing.
- While you build, a change of the design goes to both first, then to the code. The tool keeps the canvas in DESIGN.canvas.md; do not write that file yourself.

The shape of something new:
Pick by what is hard in this program, one or two and no more. Name it in Decisions, with why it fits and what it was chosen over.
- A pure core with a thin edge: rules in functions that touch nothing, files and screen around them. Fits nearly everything. Costs passing values along.
- A table of rows instead of branches: many cases that differ only in data, such as units, commands or prices. Costs a look elsewhere to read one case.
- Events that replay to a state: undo, a history, or knowing how it came to be. Costs that old events must stay readable.
- A pipeline of steps: data that goes one way, read → clean → count → show. Costs that no step may look back.
- A store behind a small interface: data that lasts, and tests that must not touch it. Costs one more file.
- One component to a file, with the state held above: a page with parts that show the same data. Costs handing the data down.
- A state machine: anything with modes, such as a game, an order or a player. Name the states, and what leads from one to the next. Costs writing every way out.
