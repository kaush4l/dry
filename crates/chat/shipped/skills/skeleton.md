---
description: How to begin a program: all its files with empty parts that run, before any is filled in.
---
1. Write every file of `DESIGN.md` in one answer, each short. A module has its functions, with their arguments and one line that says what each does, and an empty body: `raise NotImplementedError` in Python, `throw new Error("not written yet")` in JavaScript. A page has its sections, headings and ids. A test file has its tests by name, each skipped.
2. Name the one command that runs the program, and the one that checks it. Run both. A mistake in how the files fit together shows now, while it is small.
3. Add an item to the checklist of build for each empty part, in the order in which one needs the other: what holds the data first, what the person sees last.
Then fill in one part at a time. Change a name or an argument in every file that uses it, in the same answer.
- [ ] skeleton: Every file is there with its parts named and empty
- [ ] skeleton: The run command and the check command were both run
- [ ] skeleton: Each empty part is an item in build
