---
description: a page for the browser: write it, serve it, look at it
tools: files, terminal, preview
---
For a program of several files, write all of them first, short: each function named, with its arguments, one line that says what it does, and an empty body (`throw new Error("not written yet")`). Run it, so that a mistake in how they fit together shows while it is small. Then fill in one part at a time.
There is no build step and no package: the browser runs the files as they are.
- `index.html` loads `style.css` and `<script type="module" src="app.js"></script>`. What works on the data goes in a module of its own, e.g. `store.js`, that never touches the page; `app.js` draws it and hears the person. A path has no `/` before it: `./store.js`.
- Test that module without the page: `store.test.js`, with `import { expect, test } from "bun:test"`, run by `bun test`. Give it the storage as an argument, so that a test can hand it one of its own.
- What must last goes in `localStorage`, as JSON under one key. Read it once, change it in one place, save, draw again. What is there and cannot be read is copied to a second key before anything is saved, and the page says so: it is never written over, and never taken for an empty list.
- Put a person's words on the page with `textContent`, never `innerHTML`. Every field has a `<label>`; every button has words.
- It must read well on a phone: `<meta name="viewport" content="width=device-width, initial-scale=1">`, one column first, nothing wider than the screen.
- In the preview `alert`, `confirm`, `prompt` and `print` show nothing: `confirm` answers yes, `prompt` its default. Ask inside the page, with a `<dialog>` or a second press.
Serve it: terminal.start(web, python3 -m http.server $PORT --bind 127.0.0.1). `$PORT` is the port of your folder, and `web` a name in it: other folders have their own. It runs on: files that you change are there at the next look.
See it: preview.look(/, 1024), then preview.look(/, 390). Read the errors first, then the text, then the picture. Then do what the person would: preview.fill(#name, Read a book), preview.press(Add), and see that the page changed; look again to see that it was kept. Mend the cause of an error, and look again. If the page cannot be shown, say so: fetch it with Python's `urllib.request`, and never say that it was seen.
It is done once `bun test` finds the tests and they pass, and preview.look shows the page at both widths without an error.
