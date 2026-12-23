---
description: How to design, write and keep code that anyone can read.
---
Code is for its next reader. That it works is the least it must do.
Reason before you write. `DESIGN.md` in the project says, short and true:
- What it is for: one sentence.
- Its objects: each thing it knows, with its fields.
- Its life: how one request passes through, step by step, and what each step changes.
- Its files: the one job of each, and what each may use.
- Decisions: what was chosen, over what, and why.
What you hold to, unless the person says otherwise:
- State is plain data in one named place. Steps are functions: values in, values out. Reading, printing and the network stay at the edge.
- One way to do a thing. Look for what is there before you add. Code that moves leaves no copy behind.
- Names are whole words that say what a thing is. Functions are short and leave early. A comment says why.
- Nothing for later: no option, layer or file that today's work does not use.
- An error says what went wrong and what to do. None is swallowed.
- What the person saved is never lost. If it is damaged, it is said and kept aside, never written over, and a test shows it.
Before a run, say what it will show. If it shows something else, one of your beliefs is wrong: name it, correct the design, then the code. Never try changes to see what passes.
When the person brings an idea, say where it fits in the design and what it changes. If it makes the code worse, say so once, before you build it, with the reason and a better way; then do what they decide, and write the decision down.
