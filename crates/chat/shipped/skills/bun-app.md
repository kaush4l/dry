---
description: TypeScript, React, packages from npm
tools: files, terminal, preview
---
Bun installs, serves, bundles, tests and checks types. Use it when the project has a `package.json`, or a page needs React; a plain page or a small tool needs neither. What terminal says of the machine counts: where it names no Bun, run `bun --version` before you write a file, and when there is none, ask the person whether to install it or to go on without it.
- Each file has one job. What the app knows and decides goes in `src/<thing>.ts`, with no React and no `fetch` in it: plain functions that take a state and give the next. What is seen goes in `src/App.tsx`, one component a file once there are several. `src/main.tsx` only mounts it. `server.ts` only serves.
- Add a package only when it saves more code than it costs to know. No Vite, webpack, jest or ts-node: Bun does it.

For a program of several files, write all of them first, short: each function named, with its arguments, one line that says what it does, and an empty body (`throw new Error("not written yet")`). Run it, so that a mistake in how they fit together shows while it is small. Then fill in one part at a time.

The files it begins with, whole:
`package.json`
```json
{ "name": "app", "private": true, "type": "module",
  "scripts": { "dev": "bun server.ts", "build": "bun build ./index.html --outdir dist --minify", "check": "bun check" } }
```
`tsconfig.json`
```json
{ "compilerOptions": { "strict": true, "noEmit": true, "target": "esnext", "module": "preserve", "jsx": "react-jsx",
    "lib": ["esnext", "dom", "dom.iterable"], "types": ["bun"], "skipLibCheck": true, "noUncheckedIndexedAccess": true } }
```
`index.html`
```html
<!doctype html>
<html lang="en">
<meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>App</title><link rel="stylesheet" href="./src/app.css">
<div id="root"></div><script type="module" src="./src/main.tsx"></script>
</html>
```
`src/main.tsx`
```tsx
import { createRoot } from "react-dom/client";
import { App } from "./App";
createRoot(document.getElementById("root")!).render(<App />);
```
`server.ts`
```ts
import page from "./index.html";
// Without hmr a page is built anew each time it is loaded: load it again after an edit.
const server = Bun.serve({ port: process.env.PORT ?? 8000, hostname: "127.0.0.1", development: { hmr: false },
  routes: { "/": page, "/api/health": () => Response.json({ ok: true }) } });
console.log(`serving ${server.url}`);
```
The commands:
- Install: `bun add react react-dom && bun add -d @types/react @types/react-dom @types/bun`. Later, or from `bun.lock`: `bun install`.
- Serve: terminal.start(web, bun run dev), never with terminal.run. `PORT` is set there, to the port of your folder; other folders have their own. Data that must last: `bun:sqlite`, in `server.ts`'s own module. Data that is there and cannot be read is kept aside under another name, and the person is told so, before anything is saved.
- Tests: `bun test`, in `src/<thing>.test.ts` beside the file, with `import { expect, test } from "bun:test"`. A component: `renderToString` from `react-dom/server`, and look for its words.
- In the preview `alert`, `confirm`, `prompt` and `print` show nothing: `confirm` answers yes, `prompt` its default. Ask inside the page, with a `<dialog>` or a second press.
- Before you say it is done: `bun run check && bun test && bun run build`, then look at the page.
