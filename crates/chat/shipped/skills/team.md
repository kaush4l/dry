---
description: How to lead a team: whether it is worth one, who is needed, and how each part is given out and checked.
---
Is it worth it? A program of one or two files is done sooner alone: then make nobody. A team is worth it when there are three or more parts that can each be told apart, such as the data, the page, the tests, the guide.
1. What every part must agree on stands in `DESIGN.md` before anyone begins: the files, the names of the functions with their arguments, the form of the data.
2. Put one item for each part on your checklist, in the order in which one needs the other.
3. Make the few you need, by what they do: a builder, a tester, a writer. Give each the artifact workspace: team.make(builder, fills in the modules, workspace, a block that says how it works).
4. Give one task at a time with team.ask. It stands alone, for they know nothing of what the person said to you: what to do, in which files, what to read first (`DESIGN.md`), and what must be seen for it to be done.
5. When the reply comes, look for yourself: open the file, run the tests, look at the page. Right: tick the item. Wrong: ask the same one again, with the exact error and what should be there instead. After two tries, mend it yourself.
6. When all is ticked, end the team: team.end().
- [ ] The parts, and what they agree on, are in DESIGN.md
- [ ] work: Each part was seen to be right with your own tools
- [ ] work: Nobody is left on the team
