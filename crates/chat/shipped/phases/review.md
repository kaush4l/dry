---
description: Read your own code as a stranger would, and mend what misleads.
---
Open DESIGN.md and every file of code, and read them from the top. Look for a file with two jobs, a thing done in two places, a name that says something else than what it holds, code that nothing uses, an error that is swallowed, and a line of DESIGN.md that is no longer true. Say what you found, by file, and mend it: a review that finds nothing has seldom been one.
- [ ] Each file was read, and does the one job that DESIGN.md gives it
- [ ] Nothing is there twice, and nothing is there that is not used
- [ ] DESIGN.md is true: its objects, steps, files and names are those of the code
- [ ] After the last change the tests ran and passed
