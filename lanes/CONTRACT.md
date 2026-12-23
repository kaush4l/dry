# The contract: one application, written four times

This is dry's engine as a chatbot with a server, described exactly, so that every lane behaves the same. The Rust code in `../crates/core/src/engine` is where the rules come from. When a lane and this page disagree, the lane is wrong. When this page and the Rust disagree, say so; do not choose silently.

| lane | folder | port | made with |
|---|---|---|---|
| java | `java/` | 8081 | Java 25, Spring Boot, Spring AI, springdoc |
| python | `python/` | 8082 | Python 3.14, FastAPI |
| bun | `bun/` | 8083 | Bun and TypeScript only; serves its own chat page too |
| web | `web/` | 3000 | Next.js; the chat page in front of any backend |
| (mock model) | `conformance/` | 8090 | a scripted model, so every lane is asked the same |

The reader is a person who knows Java well and wants to understand and debug every step. Plain names, small functions, no clever abstractions, comments that say why. A backend stays small without its tests, counted by `./lanes.sh lines` (no blanks, comments or imports): about 1,600 for Bun, about 2,000 for Python and about 2,300 for Java. The same behaviour costs Python's 120-column wrapping and Java's braces and annotations more lines; three rounds of cutting found nothing more to take out that would not hide a step, so a lane over its figure has something to remove, not a language to blame. If two pieces say the same thing, there must be one piece.

## 1. The idea

```text
  person says something ─► hear ─► RUN (plain data, the only state)
                                    │ want   (reads the run, changes nothing)
              ┌─────────────────────┼───────────────────┬──────────────┐
              ▼                     ▼                   ▼              ▼
            model                 tool               person         nothing
        ask the model         do the call        ask yes or no    wait for words
              └──── replied ──┬── came_back ──┬──── allowed ─┘
                              ▼
                             hear ─► the next RUN
```

`want(run)` says what the run waits for. `hear(run, heard)` returns a **new** run. Both are pure: no network, disk, clock or random. Only the host (the loop) does things. So any bug is in one of three places: `want`, `hear`, or the host's one `step`.

## 2. The domain

JSON is snake_case. **Every field is always present**; nothing known is `null`. Unions carry `kind`.

| type | fields |
|---|---|
| `Run` | `engine` string, `turns` Turn[], `stopped` bool, `shorten` bool, `servers` object (a server's name → bool: what the person answered about starting it, §17.3; `{}` when none) |
| `Turn` (kind) | `person {words}` · `model {words, thought, calls: Call[], used: Used\|null}` · `tool {call, allowed: bool\|null, came_back: string\|null, failed: bool}` · `notes {words, asked, used: Used\|null}` |
| `Call` | `id`, `name`, `with` (any JSON; an object when the model behaved) |
| `Used` | `read`, `wrote` (tokens, integers) |
| `Heard` (kind) | `said {words}` · `replied {words, thought, calls, used}` · `allowed {yes}` · `came_back {words, failed}` · `shorten` · `stopped` |
| `Want` (kind) | `model {prompt}` · `person {call}` · `tool {call}` · `nothing` |
| `Prompt` | `system` string, `messages` Message[], `tools` Card[], `must_call` bool |
| `Message` | `role` `user\|assistant\|tool`, `content` string, `calls` Call[] (assistant; else `[]`), `call_id` string\|null (tool) |
| `Card` | `name`, `about`, `takes` (a JSON Schema object), `asks` bool |
| `Engine` | `name`, `about`, `model` string\|null, `tools` string[], `mcp` Server[], `instructions`, `phases` Phase[] |
| `Server` | `name`, `command`, `passes` string[], `tools` string[] (§17.1) |
| `Phase` | `name`, `tools` string[]\|null, `response` `reply\|call`, `goal` |
| `Doing` | `state` `waiting\|thinking\|working\|asking\|stopped\|failed\|paused`, `tool` string\|null (working), `why` string\|null (failed), `next` `model\|tool`\|null (paused) |
| `Summary` | `id`, `name`, `engine`, `mode` `native\|embedded`, `pace` `run\|step`, `doing` Doing, `last` string, `asks` Call\|null, `turns` int, `lacks` string[], `used` Used, `full` int\|null, `phase` string\|null, `held` int, `version` int |
| `Growing` | `words`, `thought`, `calls` string[] (names) |
| `Shown` | `instance` Summary, `run` Run, `growing` Growing\|null |
| `Moment` | `seq` int from 1, `at` ISO-8601 UTC, `heard` Heard, `before` Want kind string, `after` Want kind string, `turns_before` int, `turns_after` int, `phase` string\|null, `ms` int (how long what was heard took to make; 0 for the person's), `trace_id` string, `span_id` string |
| `MomentShown` | `moment` Moment, `run_before` Run, `run_after` Run, `asked` Prompt\|null (the exact prompt, when the model was asked) |
| `Trace` | `trace_id`, `name` (root span's), `start` ISO, `ms` number, `spans` int, `failed` bool |
| `Span` | `trace_id`, `span_id`, `parent_id` string\|null, `name`, `kind` `server\|client\|internal`, `start` ISO with at least ms, `ms` number, `failed` bool, `attributes` object |
| `Problem` | `error` (one sentence), `code` |

`Summary.last`: the newest person words or non-blank model words, trimmed, at most 200 characters, the last one `…` when cut. `Summary.used`: all `used` added up. `Summary.phase`: `build (2 of 3)`. `Summary.full`: `size*100/holds` (whole number), null without `holds`. `Summary.lacks`: the engine's tools this host has not got (a server's, where none runs: `calc.*`, §17.2).

`Moment` is how a person follows the state: one is recorded for every successful `hear`, in order. Keep the newest 200 of each instance, in memory only. Its `phase` is the plain name of the phase the run is in after the step (`build`), null without phases.

## 3. `want`: the rules, first match wins

1. `run.stopped` → nothing.
2. The first tool turn with `came_back == null`: its call names a tool of a server nobody answered about → person, with that question (§17.3); else its card has `asks` and `allowed == null` → person; else → tool.
3. `run.shorten` → model, for notes.
4. By the last turn that is not notes: person or tool → model (for notes first when the run is too long, §7; before the model, a server nobody answered about → person, with that question, §17.3); model, or no turn → nothing.

## 4. `hear`

| heard | rule |
|---|---|
| `said` | Refused when a step waits and the run is not stopped: `A tool is in the middle. Say it once that is done, or stop the run.` Refused when blank: `Say something first.` Else add a person turn, `stopped = false`, and forget every no to a server (§17.3). |
| `replied` | Only when the model is wanted. Words and thought are trimmed. No words and no calls: refused, `The model answered with nothing: no words and no tool. Ask again.` For notes: §7. Else add the model turn, then one tool turn per call, in order (§5). |
| `allowed` | Only when the person is wanted. For a question about a server: §17.3. Else set `allowed`. On no: `came_back = "The person said no to this call."`, `failed = true`. |
| `came_back` | Only when a tool is wanted. Set `came_back` and `failed` on the waiting step. |
| `shorten` | A step waits and not stopped: `A tool is in the middle. Shorten the run once that is done.` Stopped: `The run is stopped. Say something to it first.` No model turn in view: `There is nothing to shorten yet.` Else `shorten = true`. |
| `stopped` | Every step with no result gets `The person stopped the run before this answered. It may have run.`, `failed = true`. `stopped = true`, `shorten = false`. Always accepted. |

What is not waited for is refused and changes nothing: `The run did not wait for that: it waits for {W}, and heard {H}.` with W = `the model's reply`, `the model's notes`, `the person's yes or no`, `a tool's result`, `the person to say something` and H = `a model's reply`, `a yes or no`, `a tool's result`.

## 5. Calls become steps

Ids first: going through the answer's calls, an id that is empty or already in the run (or earlier in this answer) is replaced by `call-N`: N starts at (number of ids taken so far, in the run and this answer) + 1 and grows until free. The kept model turn has the same ids.

Arguments are parsed once, where the model's answer is put together, so what was heard already holds them parsed: null or blank text → `{}`; text holding JSON → that JSON; text that is not JSON → stays that text; an object → itself.

Then each call, in the phase the run is in **at that call** (a working `goto-phase` earlier in the same answer counts). The step fails at once (`failed = true`, `came_back` = the reason), first match wins (a call of a server's tool, `calc.add`, is judged by §17.5 after 1 and before 2):

1. `goto-phase`, when the engine has 2 or more phases: missing `name` → `goto-phase: it needs name.`; unknown → `There is no phase named {x}. The phases are: plan, build, prove.`; the same → `You are already in {Name}.`; else it **works** at once (`failed = false`): `Left {from}. You are now in {to}.` Names match whatever their capitals.
2. The agent has the card, but the phase has not the tool → `{tool} is not a tool of the {phase} phase. Its tools are: {offered}.`
3. Its values are not an object → `{tool}: its values must be a JSON object, a value for each name.`
4. Required values missing or null → `{tool}: it needs {a, b}.`
5. The engine names it but this host has not got it → `{tool} is not available on this host.`
6. → `There is no tool named {x}. The tools are: {offered}.`

`{offered}`: names of the cards offered in that phase, in the agent's order, joined by `, ` (`goto-phase` last, unless servers' cards come after it, §17.4). The agent's cards: the engine's `## tools` in file order, those in `shared/tools.json`; the rest go to `lacks`. Then `goto-phase` when there are 2 or more phases, with about `Moves the work to another of its phases, forward or back. The phases are: plan, build, prove.` and one required value `name` (`The phase to go to`).

A card from `tools.json`: `about` = about, then a space and `by_mode[mode]` when there is one. `takes` = `{"type":"object","properties":{name:{"type":"string","description":about}},"required":[...]}`. `asks` = the mode is in `asks_in`.

## 6. Phases

The phase now is worked out from all turns, never stored: start at 0; a person turn right after a reply (a model turn with no calls; notes in between do not matter) → 0; a worked `goto-phase` step → the phase it names. An engine without phases has none of this.

A phase offers the cards its `- tools:` line names (all, when it has no such line) and always `goto-phase`.

The system text is the instructions; with phases, then a blank line and this section (lines joined with `\n`):

```text
## Phases

The plan:
1. **plan** ← now
2. build — {first line of its goal}
3. prove — {first line of its goal}

Now, plan:
{the whole goal}

Only these tools are yours in this phase: read, artifact, goto-phase.
When it is done (or the work needs another phase), call goto-phase: {"name": "..."}. What was done so far is in the history. Reply when the whole work is done.
```

The "Only these tools" line is there only when the phase has a `- tools:` line. The last line when `response: call`: `In this phase every answer must call a tool. When it is done (or the work needs another phase), call goto-phase: {"name": "..."}. What was done so far is in the history.` With a single phase: `Reply when the work is done.` `must_call` is true in a `response: call` phase, never when asking for notes.

## 7. The prompt, and shortening

**In view**: the turns from the newest notes turn on, or all. Messages: person → user; model → assistant with its calls; tool → tool with `call_id`, content `came_back`, with `Failed: ` before it when failed; notes → user, the text of `shared/parts/read-the-notes.md` (trimmed) with `{notes}` and `{asked}` filled in (`asked` empty → `Nothing waits for an answer.`; fill so that a `{asked}` inside the notes stays as it is).

**Size** in tokens: from the newest model turn in view with `used`: read + wrote + guess(turns after it). Without one: (bytes of instructions + phase section + cards as JSON)/3 + guess(view). guess = UTF-8 bytes of those turns as compact JSON / 3, rounded down.

**Too long**: the endpoint has `holds`, there is a model turn in view, and size > min(holds/4*3, holds − max_tokens).

**For notes** the messages are the view, then a user message: `shared/parts/ask-for-notes.md`, trimmed. When size + max_tokens ≥ holds, each tool result in them is cut to 2000 bytes (between characters) and `\n[The rest is left out here.]`. No artifacts go with it. The answer adds a notes turn: `words`, `used`, and `asked` = all the person said since the last reply in view, oldest first, joined by a blank line (the `asked` of older notes counts as said); `shorten = false`. No words: refused, `The model wrote no notes to shorten the run with. Try again.` Calls in it are ignored.

## 8. Artifacts

Files `artifacts/<name>.md` in the work folder, name = lower-case letters and digits, words joined by single dashes, starting with a letter. Empty files do not count. Each time the model is asked (not for notes) they are read fresh and put last: at the end of the last message when it is a user message (after a blank line), else as a user message of their own:

```text
Your artifacts now:

### plan (7 characters)

1. read

### now — the date and time now

2026-12-17 Thursday 14:05 UTC+05:30
```

Plain ones first by name, then live ones: `file`, then `clock`. A first line `kind:` with a word that is neither is a plain text, shown whole. A first line `kind: clock` shows the local time as above (`UTC` alone at offset 0). `kind: file` and a line `path: <file>` each shows `#### {path}\n{text}` parts joined by a blank line (a file that cannot be read shows why), about `these files as they are now`; with no path: `It names no file: after \`kind: file\`, a line \`path: <file>\` for each.`; with another line: `\`{line}\` is not \`path: <file>\`.` Bodies lose the white space at their end. At most 4000 characters of one, then `\n… cut: 4000 of {size} characters shown; read: {"path": "artifacts/plan.md"} for all of it.` (a `file` one ends `; read the file itself for all of it.`); 16000 together (the clock is always shown and not cut): each one takes what it shows of it from what is left, and one that finds less left than 4000 is cut to that (`… cut: 1005 of 2999 characters shown; …`); one that finds nothing left has only the heading and `Not shown (the artifacts are long); read: {"path": "artifacts/plan.md"} for it.` (a `file` one: `Not shown (the artifacts are long).`).

A character is one code point, and the notice of a cut is not counted.

Nothing of this is ever written into the run.

The other two kinds of the Rust app (`terminal`, `sessions`) are not in the lanes: the tool refuses them as unknown.

## 9. Tools

Results over 48 KiB (49152 bytes) are cut between characters, then `\n[cut here: {total} bytes in all, the first {shown} shown]`. Lines are counted as Rust's `lines()` does: a last line break does not start another line; `\r\n` is one break.

| tool | comes back | fails with |
|---|---|---|
| `read` | a folder (or blank path): its names, one a line, or `The folder is empty.` A file: lines `%4d` + two spaces + text, from `from` (default 1) for `lines`; past the end: `{path} has {n} lines; none from line {from}.` Numbers come as numbers or text. | `{path}: no such file.` · `{path} is not a text file.` |
| `write` | `Wrote {path}: {n} lines.` (makes folders on the way) | `write: give the file's path.` · `{path} is a folder.` |
| `edit` | `Edited {path}.` | `edit: \`old\` is empty. Give the text to replace.` · `edit: \`old\` is not in {path}. Read the file and copy the text exactly, spaces included.` · `edit: \`old\` is in {path} {n} times. Give more of the text around it, so it is there once.` |
| `list-files` | names, one a line, or `(empty)` | `list-files: {why}` |
| `run-command` | output and errors together in order, a line break if it lacks one, then `[exit 0]` | the same with another exit code, or `[stopped by a signal]`, `[stopped by the person]`. Blank: `run-command: give the command to run.` |
| `artifact` | `Saved the artifact {name} ({n} characters).` · live: `Saved the artifact {name}. It shows {about}.` · empty text: `Removed the artifact {name}.` (the file is written empty) | `artifact: \`{name}\` cannot be an artifact's name. A name is lower-case letters, digits and dashes: plan, to-do.` · `artifact: there is no artifact named {name} to remove. To make one, give its text.` · `artifact: \`{word}\` is not a kind of artifact. The kinds are: clock, file. For a plain text, leave the \`kind:\` line out.` · `artifact: a clock artifact is only the line \`kind: clock\`; what it shows is made anew each time.` · `artifact: a file artifact names its files: after \`kind: file\`, a line \`path: <file>\` for each.` · `artifact: \`{line}\` is not \`path: <file>\`. A file artifact is \`kind: file\`, then a line \`path: <file>\` for each file.` · a path's own refusal, below |

For `artifact`: the name is trimmed; text that is only white space is empty text; characters are counted without the white space at the end. For `read`: `from` and `lines` are whole numbers, not below 0, as a number or as text; 0 is read as 1; anything else is as if it was not given.

Names in a folder: sorted, a folder's name ends in `/`, also that of a link to a folder inside the work folder (which is read as that folder). `list-files` says `list-files: {path}: no such folder.`, `list-files: {path} is not a folder.` or `list-files: ` and the path's refusal. A text file is a regular file (a pipe or a socket is never opened) that is valid UTF-8.

**Paths** stay in the work folder. From the top or a drive (`C:`, `C:\x`; but `a:b.txt` is an ordinary name): `{path}: give a path inside the folder, such as notes.txt, not one from the top of the disk.` With `..`: `{path}: \`..\` leads out of the folder.` With a zero character: `{path}: that is not a name a file can have.` Through a link: `{path}: a link leads out of the folder.` Always check the real place, not only the text: also when what a link points to is not there yet, and for a file about to be made.

**run-command, native**: `sh -c` in the work folder, no input, only `PATH HOME USER LANG TERM TMPDIR` passed on, its own process group, ended whole on stop and also when the command has returned, so that nothing it left behind runs on unseen. The shell's own messages come back as `sh -c` writes them: nothing is put in front of the command. However much it writes, only the end is held in memory. Output keeps its **last** 48752 bytes (a character cut in two at the start is left out, and `{shown}` is what is shown; `{total}` is counted as it came), with `[cut here: {total} bytes in all, the last {shown} shown]\n` before it when cut.

**Embedded mode** (the unkernel): `run-command` and `list-files` are done by the open chat page, inside a small Linux that runs in the browser. The lane does nothing but wait: the instance is `working`, the page sees the waiting step, does it, and posts `came-back` with the words and the folder's text files as the command left them. The lane writes those files (same path rules; text files not in the list are removed, except under `.dry/`) and then hears `came_back`. The file tools still run in the lane.

## 10. The host

One background worker per instance. `step()` is the whole host and the best breakpoint:

```text
step():  want(run)
   model   → ask (streaming into `growing`) → hear replied
   tool    → do it                          → hear came_back
   person, nothing → stop going round
```

- A turn goes round at most 200 steps, then fails: `The turn took more than 200 steps without an answer, so it was stopped.`
- **Held words**: what the person says while the model is asked or a tool is done is held (`held` counts them) and heard, oldest first, as soon as the engine can hear it: after a tool that is before the model is asked again. So it is in embedded mode while the page does the tool, and while paused before a tool. Paused before the model, nothing is being done, so they are heard at once. While the person is asked yes or no, saying is `409 not_now` with the engine's sentence.
- **Shorten** while the model is being asked: `409 not_now`, `The model is answering. Shorten the run once that is done.` (else that answer would be taken for the notes).
- **Stop** cancels the request or kills the command, drops held words, and hears `stopped`. An answer that comes after a stop is dropped.
- **Failure** (model not reached, a status outside 2xx, an answer cut off or broken, an empty answer, a program that failed): the run is unchanged, `doing` is `failed` with `why`. `again` tries the same want once more; saying something also clears it. Sentences: `The model server answered {status}: {first 400 characters of the body}` · `The model's server could not be reached.` (a detail may follow) · `The model's answer was cut off: it passed the endpoint's answer limit. Raise {keys} in the endpoint's file.` (the API's own sign for it, and `{keys}` its limit keys: §16) · `The model's answer ended before it was finished.` (the stream ended, and the API's own end never came) · `The model's server sent something that is not JSON.` · and the sentences of §16 (`The model server stopped in the middle of its answer: {why}`, the key's, a program's). No automatic retries anywhere; client library retries are switched off.
- **Pace** `step`: before each model ask or tool, the host waits, `doing` = `paused` with `next`. `POST step` does exactly one. What is done then is what the run wants **after** the press: it may have changed while it was paused. The change from `paused` to `thinking` or `working` is told at once, as every change is. This is an addition to the Rust app, for following a run by hand. `POST pace {"pace":"run"}` goes on.
- `version` grows whenever the Summary or the run changes, so a page that sees a new `version` fetches the run again. Two changes made at once may be one step of it, so the number itself is not compared between lanes.
- **Kept**: `<LANE_STATE>/instances/<id>/instance.json` after every change (write a temporary file, then rename; every other file the lane keeps for itself the same way) and the work folder `<LANE_STATE>/instances/<id>/work/`. On start, instances are read back, oldest first as before; a step with `allowed == true` and no result becomes failed, `Stopped before it answered. It may have run.`, and work goes on where it was (a step that waits for a server's tool was never `allowed`, so it is made again: §17.9).
- **Stopping the lane** (SIGTERM): it is gone within 5 s, also while event streams are open (they never end by themselves) and while a model answers or a command runs. Nothing more is written than an ordinary step would; what was not yet saved is lost as a kill loses it.
- Ids are `{engine}-{n}`, n counting up per engine, never used twice (also after a delete or a restart). Once removed, nothing that was still going on writes the folder again.

**The model** is asked in the API its endpoint file names: `chat`, `messages`, `responses` or `command`. §16 says how each is spoken. The endpoint file is read once at start from `DRY_MODEL_FILE`. A mistake in this file or an engine's (an unknown heading or key, a number that is none, an `api` that is none of the four, a key of another API, a phase tool the engine lacks) stops the start, with one line that names the file and what is wrong (§16.6 for the endpoint's).

## 11. The API

Same paths, methods, `operationId`s, schema names and answers in every backend.

| method, path | operationId | body | answer |
|---|---|---|---|
| GET `/v1/hello` | `hello` | | `Hello {lane, language, framework, protocol: 1, model, address}` |
| GET `/v1/engines` | `listEngines` | | `Engine[]` by name |
| GET `/v1/tools?mode=native` | `listTools` | | `Card[]` |
| GET `/v1/instances` | `listInstances` | | `Summary[]`, oldest first |
| POST `/v1/instances` | `startInstance` | `Start {engine, name?, words?, mode?, pace?}` | 201 `Summary`; `name` defaults to the id, `native`, `run` |
| GET `/v1/instances/{id}` | `openInstance` | | `Shown` |
| DELETE `/v1/instances/{id}` | `removeInstance` | | `Done {done}`; stops it and deletes its folder under `LANE_STATE` |
| POST `/v1/instances/{id}/say` | `say` | `Words {words}` | `Done` |
| POST `/v1/instances/{id}/stop` | `stop` | | `Done` |
| POST `/v1/instances/{id}/allow` | `allow` | `Answer {call, yes}` | `Done` |
| POST `/v1/instances/{id}/again` | `again` | | `Done`; not failed: 409 `not_now` |
| POST `/v1/instances/{id}/shorten` | `shorten` | | `Done` |
| POST `/v1/instances/{id}/step` | `step` | | `Done`; not paused: 409 `not_now` |
| POST `/v1/instances/{id}/pace` | `setPace` | `Pace {pace}` | `Done` |
| POST `/v1/instances/{id}/came-back` | `cameBack` | `CameBack {call, words, failed, files: {path: text}\|null}` | `Done`; only embedded and waiting, else 409 |
| GET `/v1/instances/{id}/files` | `listFiles` | | `Files {files: {path: text}}`, text files up to 1 MiB each |
| GET `/v1/instances/{id}/moments` | `listMoments` | | `Moment[]`, oldest first |
| GET `/v1/instances/{id}/moments/{seq}` | `openMoment` | | `MomentShown` |
| GET `/v1/events` | `events` | | server-sent events, below |
| GET `/v1/traces?limit=50` | `listTraces` | | `Trace[]`, newest first |
| GET `/v1/traces/{trace_id}` | `openTrace` | | `Span[]`, by start |

Outside the spec: `GET /healthz` → `{"ok":true}`, `GET /openapi.json` (OpenAPI 3.1 or 3.0), `GET /docs` (Swagger UI, its files served by the lane itself and not from another site; one plain HTML page whose own addresses are relative, `openapi.json` and `docs/…`, because the web page also shows it at `/lane/{lane}/docs`; the document says `servers: [{"url": "."}]` for the same reason).

Every schema in §2 that an answer uses is in the OpenAPI document under its name. The unions are `Turn`, `Heard`, `Want`, each a `oneOf` with discriminator `kind`; their parts are named `PersonTurn`, `ModelTurn`, `ToolTurn`, `NotesTurn`, `Said`, `Replied`, `Allowed`, `CameBackHeard`, `ShortenHeard`, `StoppedHeard` (`Want` only needs to exist in code). Each operation has a one-line summary and a tag: `instances`, `engines`, `observe`.

**Problems** are `Problem` with: 400 `bad_request` (body not JSON, missing or wrong value, blank words: `Say something first.`), 403 `host_refused`, 403 `origin_refused`, 404 `not_found` (`No instance has the id {id}.`, `There is no engine named {x}. The engines are: builder, helper.`, `No moment {seq}.`, unknown route, a path that cannot be decoded), 409 `not_now`, 409 `stale` (a call id that is not the waiting one: `That question is no longer the one waiting.`), 413 `too_large` (a body over 64 KiB; `came-back` 8 MiB; refused by its `Content-Length` before it is read, and while it is read when it gives none). No stack trace or framework error page ever reaches a client.

**Events** (`event:` name, `data:` JSON): `hello` `{instances: Summary[]}` first; `instance` Summary at each change; `growing` `{id, growing: Growing|null}` while a model writes (at most 20 a second, the last one is always sent, `null` when done); `moment` `{id, moment: Moment}`; `gone` `{id}`. A comment line every 15 s. Sending never waits for a reader; a reader more than 10,000 events behind is dropped: its stream ends (the page connects again and gets `hello`).

**Who may call**: listen on 127.0.0.1 only. The server runs commands, so a web page must not reach it: refuse a `Host` whose name is not `localhost` or `127.0.0.1` (any port), and any `Origin` that is not `http://localhost:{own port}`, `http://127.0.0.1:{own port}`, `http://localhost:3000` or `http://127.0.0.1:3000`. No CORS headers: the web lane goes through its own server.

## 12. Telemetry

OpenTelemetry, service name `dry-java`, `dry-python`, `dry-bun`, `dry-web`. `traceparent` is read from requests and sent to the model server. Export by OTLP over HTTP when `OTEL_EXPORTER_OTLP_ENDPOINT` is set, never otherwise and never failing the app. The newest 5000 ended spans are also kept in memory for `/v1/traces`.

```text
POST /v1/instances/{id}/say            server    the request that set it off
└─ dry.turn                            internal  dry.instance, dry.engine
   ├─ dry.step                         internal  dry.want, dry.heard, dry.phase, dry.turns, dry.moment
   │  └─ dry.model.ask                 client    gen_ai.request.model, gen_ai.usage.input_tokens, gen_ai.usage.output_tokens, dry.first_piece_ms
   └─ dry.step
      └─ dry.tool.run                  internal  dry.tool, dry.failed
```

The turn goes on after the request was answered; it stays in the request's trace. `dry.moment` is the `seq` the step made: that ties a timing to the state. A tool that failed is a normal result the model reads: `dry.failed` is true, the span itself is not failed. A span is `failed` only when the host failed (the model not reached, an answer cut off, broken or empty; a request answered 5xx): a request refused with 4xx is not. Span names use the route as in §11, and the root of a trace is the first span whose parent is not in the store. No span for `/v1/traces*`, `/v1/events`, `/healthz`, `/openapi.json`, `/docs*`. The person's and the model's words are not put in attributes.

One log line per moment on stdout, for reading along in the IDE:

```text
helper-1 #3  model → replied (calls read)  → tool   phase plan  turns 2→4  812 ms  trace 4f2a…
```

## 13. Settings

| variable | default |
|---|---|
| `PORT` | the lane's |
| `LANE_SHARED` | `../shared` from the lane's folder |
| `LANE_STATE` | `./state` in the lane's folder |
| `DRY_MODEL_FILE` | `$LANE_SHARED/models/local.md` |
| `OTEL_EXPORTER_OTLP_ENDPOINT` | not set |

## 14. Same places in every lane

So a breakpoint in one lane has a twin in the others. File names follow each language's habits.

| part | java (`dry.lane`) | python (`dry_lane/`) | bun (`src/`) | holds |
|---|---|---|---|---|
| domain | `domain/*.java` | `domain.py` | `domain.ts` | §2, data only |
| agent | `engine/Agent.java` | `agent.py` | `agent.ts` | `want`, `hear` |
| phases | `engine/Phases.java` | `phases.py` | `phases.ts` | §6 |
| prompt | `engine/Prompts.java` | `prompts.py` | `prompts.ts` | §7 |
| artifacts | `engine/Artifacts.java` | `artifacts.py` | `artifacts.ts` | §8 |
| files | `engine/EngineFiles.java` | `engine_files.py` | `engine-files.ts` | reading `shared/` |
| tools | `tools/*.java` | `tools.py` | `tools.ts` | §9 |
| mcp | `mcp/*.java` | `mcp.py` | `mcp.ts` | §17: starting, speaking to and ending the servers |
| model | `model/ModelClient.java` | `model.py` | `model.ts` | asking the model |
| host | `host/Instance.java` | `instance.py` | `instance.ts` | `step()`, held words, moments |
| set | `host/Instances.java` | `instances.py` | `instances.ts` | all instances, kept on disk |
| api | `api/*.java` | `api.py` | `api.ts` | §11, thin |
| telemetry | `telemetry/*.java` | `telemetry.py` | `telemetry.ts` | §12 |

The engine files (`shared/engines/*.md`): everything above the first `## ` is `about`, trimmed; `## model`, `## tools` (`- name` lines), `## mcp` (§17.1), `## phase: <name>` (`- tools: a, b` and `- response: call` lines directly under the heading, then the goal, trimmed), and last `## instructions`, everything under it, trimmed. HTML comment lines are skipped above the instructions. A broken file stops the start with its name and line. The model file (`shared/models/*.md`): its `## endpoint` holds `- key: value` lines; the keys and what each API needs or refuses are in §16.6. Another heading, another key or line, or a number that is none stops the start the same way.

## 15. What is not in the lanes

Shell, claude and codex sessions (terminals), dry as an MCP server for claude and codex (`dry mcp`), the app's own tools (`app-tools`, `app-call`, so the designer engine), pairing and devices, themes, pets, the command line, sealed instances. They wait until this core is agreed.

## 16. The model APIs

An endpoint file names one: `api` is `chat` (OpenAI chat completions), `messages` (Anthropic Messages), `responses` (OpenAI Responses) or `command` (a program on this machine). The run, the steps and the Prompt of a moment (§2) are the same whichever it is: one script gives one conversation on all four. Only the words on the wire differ. The Rust is `../crates/core/src/engine/wire/` and `endpoint.rs`; the sending is `../crates/agent/src/transport.rs` and `program.rs`.

### 16.1 What `chat`, `messages` and `responses` share

**Sent.** `POST {address}{path}`, `content-type: application/json`, `traceparent` (§12), the API's own headers, the key (below), the body as JSON. Always `stream: true`. A redirect is not followed: a 3xx is a status like any other. Connecting takes at most 30 s (else: not reached). Ten minutes without a piece are the end: not reached (the Rust has no such limit: it waits as long as the server does). A server that does not stream is not supported (the Rust also reads one whole JSON object).

**Where the Prompt goes.** The system text (§6, §7) is the instructions; with phases, then a blank line and the phase section. The cards are the `tools`; `goto-phase` is one of them. A call is required (`must_call`, and a card to call) as each API says below. A tool's name goes as it is, but for the first dot of a server's tool (§17.7). The artifacts (§8) go last: the Prompt of a moment has them at the end of its last user message (or a user message of their own), as §8 says; `messages` and `responses` take them out again and send them apart, as below. The answer limit is the endpoint's `limit`, under the key its file wrote it with, or the API's first key when the file wrote none (8192 then).

**The key.** `key`, when the file has it, names an environment variable. It is read each time a request is sent, not at start. Not set: `The model's key is read from the environment variable {NAME}, which is not set.` An empty value is no key: nothing is sent. A key goes only to `https://`, or to `http://` on this machine (`localhost`, `127.0.0.1`, `[::1]`): else `{address}: a key is only sent over https://, or to this machine.` The key is never written to a run, a moment, a span or a log. Where the reply repeats the key whole, it reads `[the key]` there (the reply text is changed before it is read). When the reply, put together, shows the key (it stood cut over two pieces), the answer is refused: `The model server's answer repeats the key, so it was not kept.`

**Read.** A status outside 2xx: `The model server answered {status}: {first 400 characters of the body}`. Else the body is a stream of server-sent events: lines `field: value` (one space after the colon is dropped; `\r\n` as `\n`), a blank line ends an event, a line that starts with `:` is a comment, and only `data` counts (several `data` lines are one, joined by `\n`; the `event` name is not used, the `type` inside the data says what it is). A `data` of `[DONE]` is skipped. A reply of more than 64 MiB is cut off: `The model server at {address} sent more than 64 MB without ending its reply, so the call was cut off.` After the reply has ended, in this order, the first that holds is the failure:

1. an event's data that is not JSON: `The model's server sent something that is not JSON.`
2. an event that is an error: it has `error.message` as text, or `error` as text, or `response.error.message` as text, or its `type` is `error` and `message` is text. `The model server stopped in the middle of its answer: {that text}`. This is so wherever it stands in the stream, also after the answer seemed whole.
3. the API's own end never came (below): `The model's answer ended before it was finished.`
4. the API's own sign that the answer hit the limit (below): `The model's answer was cut off: it passed the endpoint's answer limit. Raise {keys} in the endpoint's file.` with the API's limit keys, each in backticks, joined by ` or `: `` `max_tokens` or `max_completion_tokens` `` (chat), `` `max_tokens` `` (messages), `` `max_output_tokens` `` (responses).
5. no words and no calls: §4 (`replied`).

Events of a kind this page does not name are passed by, and so is a field it does not name.

**Made of it.** `words`: the answer's text; `thought`: its thought; both are trimmed when heard (§4). `calls`: in the order the model made them, each `id`, `name` and values; the values are read as §5 says (null or blank text → `{}`, JSON text → that JSON, text that is no JSON stays text, an object stays). `used`: `read` and `wrote`, as each API counts below; null unless both are whole numbers.

**What the person watches** (`growing`, §11): each event adds to `words`, to `thought`, or the name of a call to `calls`, as each API says below, only when what it brings is not empty. Nothing that is shown is ever put in the run: that is what the finished answer is for.

### 16.2 `chat`

Path `/chat/completions`. Key: `authorization: Bearer {key}`. Body: `model`, `messages`, `stream: true`, the limit under `max_tokens` or `max_completion_tokens`, `stream_options: {"include_usage": true}`, `tools` (when there are cards): `[{"type":"function","function":{"name","description","parameters"}}]`, `tool_choice: "required"` when a call is required.

`messages`: `{"role":"system","content"}` first; a person turn and a notes turn → `user`; a model turn → `assistant` with `content` (its words, `""` when none) and, when it has calls, `tool_calls: [{"id","type":"function","function":{"name","arguments"}}]` with `arguments` the values as compact JSON text; a tool turn → `{"role":"tool","tool_call_id","content"}` with `Failed: ` before the text when it failed. The artifacts: at the end of the last message after a blank line when that is a user message, else a `user` message of their own.

Read. The events are `{"choices":[{"delta":{...},"finish_reason"}],"usage"}`. `delta.content` is words, `delta.reasoning_content` thought. A call's parts: `delta.tool_calls[]` with `index`, `id` (first part), `function.name`, `function.arguments` (growing text, or an object at once). Parts with the same `index` are one call; `index` only names it (a server may count from 1); a part with no `index` and an id starts a new call, one with no `index` and no id goes to the newest. A `choices` that is not there is skipped. `usage`: `prompt_tokens` is `read`, `completion_tokens` is `wrote`, from the newest event that has a `usage` object. Finished: an event's `finish_reason` is text. Cut off: it is `length`. (The lanes of today also take `[DONE]` alone as the end of a stream; the Rust does not: with no `finish_reason` its answer is unfinished. This page says so, and the lanes have not changed.) Growing: `delta.content`, else `delta.reasoning_content`, else the name of `delta.tool_calls[0]`.

### 16.3 `messages`

Path `/messages`. Headers: `anthropic-version: 2023-06-01`, the key as `x-api-key: {key}` (the key as it is, no `Bearer`). Body: `model`, `system` (the system text), `messages`, `stream: true`, the limit under `max_tokens`, `tools` (when there are cards): `[{"name","description","input_schema"}]`, `tool_choice: {"type":"any"}` when a call is required. There is no `stream_options`.

`messages` take turns, `user` then `assistant`, each with `content` a list of blocks. What the user's side says gathers into one `user` message until the model answers again: a person turn and a notes turn → `{"type":"text","text"}`; a tool turn → `{"type":"tool_result","tool_use_id","content","is_error"}` with the plain text (no `Failed: `) and `is_error` true when it failed. A model turn → an `assistant` message: a `text` block when it has words, then a `tool_use` block for each call: `{"type":"tool_use","id","name","input"}` with `input` the values when they are a JSON object, else `{}`. The thought is not sent back. The artifacts: one more `text` block, the last of the last `user` message; a `user` message of their own when the model spoke last.

Read. `message_start` has `message` (with `usage`). `content_block_start` opens a block `content_block` of `type` `text`, `thinking` or `tool_use` (`id`, `name`, `input: {}`); blocks come one after another, and `content_block_delta` always adds to the newest: `delta.type` `text_delta` (`text`), `thinking_delta` (`thinking`), `signature_delta` (not used here), `input_json_delta` (`partial_json`, text added to the block's `input`; no piece at all leaves `{}`, which is no values). A delta before any block started leaves the answer unfinished. `message_delta` has `delta.stop_reason` and `usage`, whose fields replace those of `message_start`'s. `ping`, `content_block_stop` and any other event say nothing. `words` is the text blocks joined, `thought` the thinking blocks joined, in order, with nothing between; `calls` are the `tool_use` blocks. `used`: `read` is `input_tokens` plus `cache_read_input_tokens` plus `cache_creation_input_tokens` (each 0 when it is not there), `wrote` is `output_tokens`. Finished: `message_start` and `message_stop` both came. Cut off: `stop_reason` is `max_tokens`. Growing: a `text_delta`, a `thinking_delta`, a `content_block_start` of a `tool_use` (its name).

### 16.4 `responses`

Path `/responses`. Key: `authorization: Bearer {key}`. Body: `model`, `instructions` (the system text), `input`, `store: false`, `stream: true`, `include: ["reasoning.encrypted_content"]`, the limit under `max_output_tokens`, `tools` (when there are cards): `[{"type":"function","name","description","parameters"}]`, `tool_choice: "required"` when a call is required.

`input` is a list of items, in the order of the run: a person turn and a notes turn → `{"role":"user","content"}`; a model turn → `{"role":"assistant","content"}` when it has words, then `{"type":"function_call","call_id","name","arguments"}` for each call, `arguments` the values as compact JSON text; a tool turn → `{"type":"function_call_output","call_id","output"}` with `Failed: ` before the text when it failed. The thought is not sent back. The artifacts: one more item `{"role":"user","content"}`, last, always apart.

Read. Only the last event of the kind `response.completed` or `response.incomplete` is read for the answer: its `response` is the whole answer, and nothing is put together from the events before it. `response.output` is a list of items: `message` (its `content[].text` joined) is `words`; `reasoning` (its `summary[].text` joined) is `thought`; `function_call` (`call_id` is the call's id, `name`, `arguments` text or an object) is a call; other items say nothing. `used`: `response.usage.input_tokens` is `read`, `output_tokens` is `wrote`. Finished: one of those two events came. Cut off: `response.status` is `incomplete` (whatever the reason). Growing: `response.output_text.delta` (`delta`) is words, `response.reasoning_summary_text.delta` (`delta`) thought, `response.output_item.added` with `item.name` a call's name. An error is also `response.failed` with `response.error.message`, or `{"type":"error","message"}` (16.1).

### 16.5 `command`

A program on this machine is the model, such as `claude -p`. It has tools of its own and takes no orders about ours: **no tool is offered, none can be asked for, every answer is words, and the turn ends with it.** `goto-phase` cannot be called; a phase that wants a call (`must_call`) is not heard. There is no address, no key, no stream, no `growing` (the instance is `thinking` until the program ends) and no `used` (null).

**Started.** `sh -c "{command}"`, the endpoint's `command` line trimmed, with the input, the output and the errors as pipes. It gets the lane's whole environment (not the six variables of `run-command`: it is the person's own program, signed in as them), and runs in the folder the lane was started in. It is not put in a process group of its own.

**Given.** The text below on its input, all of it, then the input is closed. Written and read at the same time, so a program that writes much before it has read all cannot wait for ever.

```text
{system text}

Person: {words}

You: {words}

Person: {words}
```

The system text is trimmed. After it, one block for each turn in view (§7), each after a blank line: a person turn → `Person: {words}`; a notes turn → `Person: {the notes as the Prompt tells them}`; a model turn → `You: {words}`, left out when it has no words; a tool turn → `Tool {tool name}: {came_back}` (no `Failed: `; `not done` when it has no result; a lane's run has none, since no tool is offered). The question for notes (§7) is a last `Person:` block. The artifacts, when there are some, last: a blank line, then `Your artifacts now:`, a blank line and their text as §8 lays it out.

**Read.** It waits as long as the program runs: no time limit. When it ends with exit 0, its output (a byte that is no text becomes `�`) is the answer: `words` is that text, trimmed; `thought` is empty, there are no calls, `used` is null. No words: §4 (`The model answered with nothing: no words and no tool. Ask again.`).

**Fails.** A program that ends with another code, or by a signal: `` `{command}` ended with {how}: {what it wrote as errors, trimmed, its first 600 characters} ``, `{how}` being `exit {code}`, or `a signal` when it has no code; when it wrote no errors: `it wrote no reason.` It could not be started: `` `{command}` could not be started: {why}. `` `{command}` is the line as the file wrote it, trimmed.

**Stop** kills the program (the shell that was started: what the shell started in turn is not hunted down). The stopped call is no failure: the run is stopped (§10). (`` `{command}` was stopped. `` is the sentence the Rust's program code gives; it never reaches the person.)

### 16.6 The endpoint file, for each API

`- key: value` lines under `## endpoint`: `api`, `address`, `model`, `command`, `key`, `holds` and the answer limit.

| key | chat | messages | responses | command |
|---|---|---|---|---|
| `api` | needed | needed | needed | needed |
| `address` | needed | needed | needed | refused |
| `model` | needed | needed | needed | not needed |
| `command` | refused | refused | refused | needed |
| `key` | may be there | may be there | may be there | may be there, never used |
| answer limit (a whole number above 0, written once) | `max_tokens` or `max_completion_tokens` | `max_tokens` | `max_output_tokens` | `max_tokens`, never sent |
| `holds` (a whole number above 0) | may be there; more than the limit | same | same | may be there; not compared |

The limit left out is 8192, sent under the API's first key. `address` loses a last `/` or more. The file stops the start with the first mistake, one line: `{file}, line {n}: {problem}` for a line that cannot be used, else `{file}: {problem}`, `{file}` being the path as the lane was given it. A line goes first, from the top; then the whole file, in this order. The problems:

- a line: `` `{key}` is not something an endpoint has (api, address, model, command, key, holds, and the answer limit: max_tokens, max_completion_tokens or max_output_tokens) ``
- a line: `` `key` is empty: give the name of the environment variable that holds the key, or leave the line out `` (nothing after the colon)
- a line: `` `key` is the name of an environment variable (LIKE_THIS) that holds the key, never the key itself `` (capital letters, digits and `_`, not starting with a digit, is a name; the value is never repeated)
- a line: `` `{limit key}` is a number of tokens above 0 `` · `` `holds` is a number of tokens above 0 ``
- a line: `the answer limit is written once (it is already on line {n})` (on the second limit line, whatever the key)
- the `api` is none of the four (also when there is none, with nothing between the backticks): `` `{api}` is not an API this app speaks (chat, responses, messages, command) ``
- a limit key that is not this API's: `` `{key}` is the answer limit of another API; `{api}` takes {its keys} `` (the keys in backticks, joined by ` or `)
- `command`, and no command (or only white space): `` `command` is the program to run, as typed in a terminal: claude -p ``
- `command`, and an address: `` a command has no `address`; the program is in `command` ``
- not `command`, and a `command` line: `` `command` is for the command API; `{api}` is reached at its `address` ``
- not `command`, and the address does not start with `http://` or `https://` (also when there is none): `` `address` starts with http:// or https:// ``
- an `@` in the address: `` `address` holds no name or password (no `@`); give the key with `key` ``
- `holds` not more than the limit: `` `holds` counts the answer too, so it is more than `{the key the request sends the limit under}` ({the limit}) ``
- no model: `` `model` is the model's name, as its server knows it ``

`GET /v1/hello` says `model` and `address` as the file has them: for `command` both are `""`.

### 16.7 What is checked

`conformance/mock-model.ts` serves `/v1/chat/completions`, `/v1/messages` and `/v1/responses` with the same scripts, so one script is one conversation on every API (`/v1/command` only hears what the program was given). `conformance/fake-command.ts` is the program of `shared/models/mock-command.md`. `conformance/wires.ts` writes down 16.2 to 16.5 as code: the request each API is sent for a Prompt. `./lanes.sh check` starts each backend again with `mock-messages.md`, `mock-responses.md` and `mock-command.md` (`check.ts --api`), and starts it with the model files that must stop it (`conformance/refusals.ts`).


## 17. MCP servers

A server is a program that offers tools over MCP (the Model Context Protocol): JSON-RPC 2.0, one message a line, on its standard input and output. An engine's file names the servers whose tools its model may use, beside dry's own. The Rust is `../crates/core/src/mcp/` (the protocol), `../crates/core/src/engine/served.rs` (what the engine decides and asks), `../crates/app/src/instances/serving.rs` and `worker.rs` (the host) and `../crates/agent/src/piped.rs` (the program). Left out on purpose, as in the Rust: resources, prompts, sampling, roots, elicitation, tasks and the HTTP transport. A request of the server's for one of them is answered with the error `Method not found: dry's MCP client does not do {method}.` (code -32601). Servers are configured in the engine's file and nowhere else. Dry as an MCP server (`dry mcp`) is another feature (§15).

### 17.1 The engine file

A section `## mcp`, above `## instructions`, once. A line is `- {name}: {command}`; the command is one shell command (`sh -c`, §9) that starts the server, run in the work folder (the instance's folder). Two lines may sit inside it, two spaces deeper:

```text
## mcp
- calc: python3 tools/calc.py
  - tools: add, echo
- issues: npx -y @example/issues-server
  - passes: ISSUES_TOKEN, ISSUES_HOST
```

| line | says | left out |
|---|---|---|
| `tools` | which of the server's tools the model is offered where no phase says otherwise: names as the server has them, or `*` for all, between commas, each once | none of them |
| `passes` | the **names** of environment variables the server is given, beside `PATH HOME USER LANG TERM TMPDIR` (§9); a name the lane has no value for is passed over; never a value, never a key written in the file | none |

A server's name is lower-case letters and digits, starting with a letter, with single dashes between words; it has no dot (its tools are `server.tool`); it is not `app`. A phase's `- tools:` line may name a server's tool `calc.add`, or all of a server's `calc.*`; a server's tool is not named under `## tools`. `Engine.mcp` is `Server[]` in the file's order (`[]` for most engines), shown by `GET /v1/engines`.

Mistakes stop the start, `{file}, line {n}: {sentence}` (§14), the sentence one of:

- `` `{name}`: a server's name has no dot, since its tools are named `server.tool` ``
- `` `{name}`: a name is lower-case letters, digits and dashes `` (the rule of every outline name; also for a name with a capital or an underscore)
- `` `app`: no server can be named app, since `app.<tool>` names one of the app's own tools ``
- `` the server `{name}` is here twice ``
- `` `{name}` needs the command that starts it: `- {name}: python3 server.py` ``
- `` `{key}` is here twice under `{name}` ``
- `` `{key}` is not something a server has (tools, passes) ``
- `` `{shown}` is not the name of an environment variable; `passes` lists names only (letters, digits and _), never a value `` (`{shown}` is what comes before the first `=` or space: a value that may be a key is never repeated)
- under `## tools`: `` `{x}` is a server's tool: name it under its server in `## mcp` (`- tools: {tool}`), or in a phase's `- tools:` line ``
- in a phase's `- tools:`: `` `{x}` names no server of `## mcp`; a server's tool is written `server.tool`, or `server.*` for all of them `` · `` `{x}` names no tool; write `{server}.add`, or `{server}.*` for all of them ``
- and the sentence of §14 for another heading ends `(model, tools, mcp, phase: <name>, instructions)`; a heading twice: `` `## mcp` is here twice ``

### 17.2 Where a server runs

Only in `native` mode: on this machine, as the person, with all their rights; so the person is asked first (17.3). In `embedded` mode none runs: no server's tool is offered, nobody is asked, `Summary.lacks` has `{name}.*` for each server, and a call of one of its tools fails at once, §17.5, `{call}: MCP servers do not run inside a Linux machine yet.` (The Rust has a third mode, `connect`, which the lanes do not have: `... on another dry yet.`)

### 17.3 The question: may it start

Once for each server and run, before the model is asked with its tools. The question is a `Want` `person` whose call is `{"id": "mcp-{name}-{n}", "name": "mcp-server", "with": {"name", "command", "passes"}}`: `n` is the number of turns in the run when it is asked, so a yes meant for an earlier asking never reaches a later one; `with.command` is the command exactly as the file has it; `passes` is left out when the file names none. The page shows it as `Summary.asks`, `doing` is `asking`, and `POST allow` answers it as it answers a call (`stale` for any other id).

It is asked **when**: the model is next (§3 rule 4), no step waits, and the phase the run is in offers a tool of a server that `run.servers` has no answer about, the first such server in the file's order, one question at a time (so with two servers the second is asked after the first is answered); or a step waits whose call names a tool of such a server (a call made after a `goto-phase` in the same answer), before anything else is done with that step. A phase offers a tool of a server when its `- tools:` line names one (`{server}.…`), or, with no such line (also without phases), when the server's own `tools` line is not empty.

`allowed {yes}` for it sets `servers[{name}] = yes`. On no every waiting step of that server's tools gets `came_back` = the sentence of 17.4 (`said no`) and `failed = true`; their `allowed` stays null. A yes lasts for the run, through a stop and a restart. A no lasts until the person next speaks: `said` removes every no, so the question is asked again when next needed, under a new id. The person may speak while a question waits that no step waits for (the model is next); it is then asked anew, under its new id. While a step waits for it, `said` is refused as for any step.

### 17.4 Starting and listing, and what the model is offered

A server is started lazily, by the host, and only after a yes: the first time a request to the model needs its tool list (the server was never listed by this lane since it started or since the instance was stopped), or a call needs it. Start = the process (§17.8 says how), the greeting, then `tools/list` (every page); the list is kept in memory for the life of the instance, also while the server is ended: it is asked for once. While the host does this for a request, `doing` is `thinking`. If a server cannot be started or listed, the instance fails (`failed`, `why` = the sentence of 17.6, §10), the run is unchanged and the model is not asked; `again` tries once more. Nothing of the lists is written to the run.

A tool gets a card only when the engine's file names it somewhere: the server's own `tools` line (a name, or `*`), or any phase's `- tools:` line (`calc.add`, `calc.*`). The card, for the tool `add` of the server `calc`:

| field | value |
|---|---|
| `name` | `calc.add` |
| `about` | the tool's description trimmed; when empty `The tool add of the MCP server calc. Its server says nothing more about it.`; more than 500 characters: its first 499 and `…` |
| `takes` | the tool's `inputSchema` as it came, but each property's `description` of more than 300 characters is its first 299 and `…`; no `inputSchema`, or one that is no object: `{"type":"object","properties":{}}` |
| `asks` | false |

A tool in the list with no name (or an empty one) is left out; a name listed twice has one card. Characters are counted as code points. A card is offered in a phase as the phase's `- tools:` line says (`calc.add`; `calc.*` for all of that server's; `goto-phase` always); with no such line, a server's tool is offered when the server's own `tools` line names it (or `*`), and dry's own all of them (§6). The cards of a request are, in order: dry's own (the engine's `## tools` in file order), `goto-phase`, then each server's in the file's order (servers the phase offers a tool of and the person said yes to), each in the order the server listed them. A server the person said no to has none. So `goto-phase` is not last any more where servers are offered.

After the phase section, the system text has, for each server that the phase would offer a tool of and the person said no to, this sentence (joined by `\n` when there are several; the system text is the instructions, a blank line, the phase section when there is one, a blank line, these): `The person said no to starting the MCP server {server}, so its tools are not available. Do the work another way, or say what you could not do.` The Prompt of a moment has these cards; their size counts in §7.

### 17.5 A call

A call whose name is `server.tool` of one of the engine's servers (the first dot splits it; the server's name is one of `## mcp`, the tool part is not empty) is judged when it is heard, in this order, first match wins (the failed step has `came_back` = the reason). Its values are **not** checked: the server alone knows its schema.

1. no server runs in this mode: `{call}: {why}`, `{why}` of 17.2.
2. the phase does not offer it: with a `- tools:` line in the phase, `{call} is not a tool of the {phase} phase. Its tools are: {names}.`; else `{call} is not a tool this engine's file names of the MCP server {server}. The tools are: {names}.` (said also in a phase with no line for a tool that another phase names).
3. the person said no to the server: the sentence of 17.4 (`said no`).

`{names}`: the names of the cards offered in the phase, in the order above, then each name the file writes for the phase that is not among them (`calc.add`, or `calc.*`; with no `- tools:` line in the phase: each `server.tool` of the servers' own lines), joined by `, `. (So `calc.*` follows the cards it stands for.) A tool name that is no server's (`fly.x`, or `calc.` with no tool) is `There is no tool named {x}. The tools are: {names}.` as §5 says.

Else the step waits: the person is not asked about it (`allowed` stays null), and the host does it: `doing` is `working`, `tool` = `calc.add`. The host:

1. the person's yes is looked up in the run again; no yes: `{call}: not run. On this machine the person is asked before an MCP server starts, and nobody said yes to {server}.`
2. starts the server and lists it when it does not run (17.4, 17.6 for a server that ended).
3. a tool the server did not list: `The MCP server {server} has no tool named {tool}. Its tools are: {the list, as calc.add, calc.die}.` (not sent to the server).
4. `tools/call` with `{"name": "{tool}", "arguments": {values}}`, `{}` for null values; values that are no object go as they are.
5. the result: the text parts of `content`, each as it is, and for any other part one line `({type} content)` (`(other content)` when it has no `type`), joined by `\n`; no parts at all or only empty text: `(the tool gave back nothing)`; then cut as §9 cuts (48 KiB). `failed` is true when `isError` is `true`, else false. An error answer instead of a result is a failed result whose words are the error's `message`. The step hears `came_back`.

### 17.6 A server that ends, and one that cannot be started

What the host says, in the sentences of the model's result (a call) or of `why` (a start). `{how}`: `with exit code {n}`, `by a signal`, or `stopped by the person`.

| what happened | the sentence |
|---|---|
| ended with a request out (greeting, list or call) | `The MCP server {server} ended before it answered ({how}).` and, when it wrote a line to its errors, ` The last it wrote: {its last line that is not blank, trimmed}` (the end of its errors is kept, 4 KiB) |
| it ended in a call | the sentence above, then a space and: `It is started again when you next call one of its tools.` or, when it was started again in this turn already, `It was started again once in this turn already, so it stays ended until the person next speaks.` |
| the call finds it ended already (it ended between two calls) | it is started again first (as below) |
| ended again in the same turn after being started again | `The MCP server {server} ended again after it was started again in this turn, so it stays ended until the person next speaks. Do the work another way, or say what you could not do.` (nothing is started) |
| the program is written to after it ended | `The MCP server {server} could not be asked: mcp-{server}: its program has ended, so nothing reads what it is told.` |
| refused the greeting (an error answer) | `The MCP server {server} refused the greeting: {message}` |
| refused the list | `The MCP server {server} did not list its tools: {message}` |
| it wrote more than 200 lines (the 201st ends it) that are no MCP message while one request was out | `The MCP server {server} wrote 200 lines that are not MCP messages and no answer, so it was not waited for any longer.` |

A **turn** here is counted in the person's turns (how many the run has). A server is started again at most once in a turn after it ended; it is found ended also when it ended by itself between two calls. Starting again needs no list (it is kept) and no question (the yes is in the run). In a call every sentence above is the step's result, `failed`; in a start (while the model is to be asked) it is `why`.

### 17.7 Names on the wire

A server's tool is `server.tool` everywhere in a lane, and in the Prompt. The hosted APIs take no dot in a tool's name, so on the way out (every API of §16 that sends tools, in `tools` and in the calls of earlier turns) the **first** dot is written `__`, and on the way back the **first** `__` is read as that dot: `calc.add` ↔ `calc__add`, `git.log.short` ↔ `git__log.short`, `files.read__all` ↔ `files__read__all`. dry's own tools have neither, and a server's name has neither, so the first `__` of a name that comes back is the one written here.

### 17.8 The conversation with a server

The server is started with `sh -c {command}` in the work folder, in a process group of its own, with the input, output and errors as pipes, with the environment of §17.1. A line it writes is a message when it is JSON (one object): a request (`id` and `method`), a notification (`method`), or an answer (`id`, `result` or `error`). A line that is no JSON, or a number or text alone, is passed by (a banner, a log line). One request is out at a time, and each is waited for **without any time limit** (the Rust has none: only the person's stop ends the wait, §17.9). Ids count from 1 for each start of a server, one for each request (a page after the first too).

| step | line written (one line, no `params` when none) |
|---|---|
| greeting | `{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"dry","version":"{any}"}}}`, its answer is waited for (the version it answers with is accepted whatever it is), then the notification `{"jsonrpc":"2.0","method":"notifications/initialized"}` |
| list | `{"jsonrpc":"2.0","id":2,"method":"tools/list"}`; an answer with `nextCursor` (a non-empty text) is followed by `tools/list` with `params {"cursor": …}` under the next id, at most 50 pages |
| call | `{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"add","arguments":{"a":2,"b":3}}}` |

An answer under another id is passed by. A notification is passed by (`notifications/tools/list_changed` too: the list is not asked for again). A request of the server's own: `ping` is answered `{}`, any other with the error `Method not found: dry's MCP client does not do {method}.`. A line that is JSON but no message (a list, a number, an object with neither `method` nor `id`) is passed by like any line, and counted with them (17.6); a notification or an answer under another id is not counted. The server's output ending is the server ending. A stop closes its input first (a good server ends), a moment later its whole process group is killed.

### 17.9 The person stops, the instance goes, the lane stops

- **Stop** (§10): the wait for the server is given up, every server of the instance is ended (the answer, if it still comes, is dropped), and the steps without a result get `The person stopped the run before this answered. It may have run.` The yes stays: the next words need no question, the server is started again when needed, and its list asked for again (nothing of a server is kept after a stop).
- **Delete**, and the lane's stop: its servers are ended. A lane killed without a chance to end them leaves servers whose input closes, so a server that reads its input ends too.
- **Start again** of the lane: `servers` (the answers) is read back with the run, no server runs and none was listed. A server is started and listed again when a request or a call needs it. A step that waited for a server's tool was never `allowed`, so it is **made again** (the Rust's reason, "safe to do again", is true of the file tools only); the lane's §10 rule closes only steps with `allowed == true`. A question that waited still waits, with the same id.

### 17.10 What is checked

`conformance/fake-mcp.ts` is a small server (standard input and output only, no HTTP: the Rust has none) with the tools `echo`, `fail`, `slow`, `crash`, `who`, `pid`, `env`, `nothing`, `parts`, `reject`, `big`, `long`, `log.short`, `read__all`; it writes `{name}.pid` and `{name}.log` (each line it was told) into its folder, which the `files` endpoint shows. Its flags: `--name`, `--pages`, `--banner`, `--mute` (never answers), `--exit CODE` (ends when first spoken to). `conformance/mcp-check.ts` checks this section, with its own scripted model (`mcp-scripts.ts`, port 8091; the other checks are not touched). The lanes are started for it with `LANE_SHARED=shared/mcp` (engines `adder`, `narrow`, `phased`, `muted`, `gone`, `noisy`; `parts` and `tools.json` are links to `shared/`), `DRY_MODEL_FILE=shared/mcp/models/mcp.md`, and `FAKE_MCP` (the path of `fake-mcp.ts`), `FAKE_SECRET` and `FAKE_OTHER` (test words) in the environment of the lane and of the check. `--restarted` is the check after a restart; `--refusals "<command>"` starts the lane with each engine file of 17.1 that must stop it.
