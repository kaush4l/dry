step: mends one call that was written wrong
call: files.edit(path, old, new)
right: files.edit("notes/plan.md", "Tuesday", "Wednesday")
---
This tool takes three values, each between double quotes, with a comma between each two, and a bracket at the end:

files.edit("path", "old text", "new text")

This call was written wrong and could not be read:

files.edit("notes/plan.md" "Tuesday", "Wednesday

Answer with the same call, written right, on one line and nothing else. Change none of its values.
