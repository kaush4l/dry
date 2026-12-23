---
description: How to change a program that is there already: a new feature, a mend, or an idea of the person's.
---
1. Open `DESIGN.md` and every file that the change touches. Without a DESIGN.md, read the code and write one first: what is there, not what you wish for.
2. Say which object or which step the change belongs to. If it fits nowhere, the design changes first: write that, with the reason, in Decisions.
3. Make it in that one place. Use what is there; when two places now do the same, one of them goes.
4. Remove what it replaces: the old function, its test, its words in README.md.
5. Say what it could have broken: data saved before it, the other users of what you changed. Run exactly that.
- [ ] The files the change touches were read before it was made
- [ ] build: DESIGN.md tells of the program as it is after the change
- [ ] check: What it could have broken was run
