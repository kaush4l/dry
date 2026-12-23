---
description: The shapes a program can have, when each fits and what it costs. Open it to design something new.
---
Pick by what is hard in this program, one or two and no more. Name it in Decisions, with why it fits and what it was chosen over.
- A pure core with a thin edge: rules in functions that touch nothing, files and screen around them. Fits nearly everything. Costs passing values along.
- A table of rows instead of branches: many cases that differ only in data, such as units, commands or prices. Costs a look elsewhere to read one case.
- Events that replay to a state: undo, a history, or knowing how it came to be. Costs that old events must stay readable.
- A pipeline of steps: data that goes one way, read → clean → count → show. Costs that no step may look back.
- A store behind a small interface: data that lasts, and tests that must not touch it. Costs one more file.
- One component to a file, with the state held above: a page with parts that show the same data. Costs handing the data down.
- A state machine: anything with modes, such as a game, an order or a player. Name the states, and what leads from one to the next. Costs writing every way out.
