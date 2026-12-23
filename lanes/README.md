# The lanes

dry's engine, written again in three languages you can read and step through, with one chat page in front. The aim is to settle **how it should behave** here, where it is easy to see and change, and only then write it in Rust again.

| | folder | address | made with |
|---|---|---|---|
| Java | `java/` | http://localhost:8081/docs | Spring Boot, Spring AI |
| Python | `python/` | http://localhost:8082/docs | FastAPI |
| Bun | `bun/` | http://localhost:8083 | TypeScript alone: server and page in one program |
| Next.js | `web/` | http://localhost:3000 | the page, in front of any of the three |

All three backends follow one page of rules, [CONTRACT.md](CONTRACT.md), and one check proves it.

## Run

You need Java 25, `uv`, `bun` and Node. Once: `bun install` here.

```text
./lanes.sh up                 all four, with the model in shared/models/local.md
./lanes.sh up java web        only some
./lanes.sh status             what runs
./lanes.sh logs java          one line per step the engine makes
./lanes.sh down
```

Then open http://localhost:3000, choose a lane and an engine, and say something.

Another model: change `address` and `model` in `shared/models/local.md` (any server that speaks `chat/completions`), or write `api: messages` or `api: responses` there, or `api: command` and `command: claude -p` for a program on this machine (CONTRACT.md section 16).

## The one loop

```text
./lanes.sh check              build, start, check, kill, start again, check: every lane, the same way
./lanes.sh check java         one lane
./lanes.sh bench              the same work in each backend, timed
```

`check` uses a scripted model, so every lane is asked exactly the same. After the first pass it starts each backend again with the model spoken to as `messages`, `responses` and `command`, and with the model files that must stop a start. It also sets the lanes' records side by side: the run, every step, and every prompt sent to the model must be equal. Close any open page of the lanes first: an open page does the tools of "small Linux" instances, so it would answer for the check.

## The idea, in three words

**run**: everything that was said, asked, called and answered so far. Plain data, the only state.
**want**: reads the run and says what it waits for: the `model`, a `tool`, the `person`, or `nothing`.
**hear**: takes the run and one thing that happened, and gives back the next run.

`want` and `hear` touch nothing else. One function, `step`, does the work between them: it asks the model or runs the tool, and lets the run hear the result. So a wrong behaviour is in `want`, in `hear`, or in `step`.

## Read it in this order

1. `domain`: the words of the program, as data.
2. `agent`: `want`, then `hear`.
3. `instance`: `step`, then what is around it (words held back, stop, the pace).
4. `prompts`, `phases`, `artifacts`: what the model is sent.
5. `model`, `tools`: the two things that reach outside.
6. `api`, `telemetry`: the server.

The same part has the same name in each lane ([CONTRACT.md](CONTRACT.md) section 14), so you can read Java and look the same thing up in Python.

## Watch it work, without a debugger

On http://localhost:3000, open an instance. The work view on the right has:

- **Steps**: every step ever made, with the run before and after, and the exact prompt. Arrow keys go through them.
- **State**: what the run waits for now.
- **Files**: the work folder and the artifacts.
- **Trace**: what took how long, from the request to the tool.

Set the pace to **One step at a time** and nothing happens until you press "Do this step".

**Compare** says the same words to several lanes at once. **API** lists every operation, with Swagger UI for each lane.

## Step through it with a debugger

Open this folder, `lanes`, in the editor. Stop the lane first (`./lanes.sh down java`), since the debugger starts its own.

- **VS Code**: Run and Debug has an entry per lane (`.vscode/launch.json`); it asks which model. The extensions it needs are offered when you open the folder.
- **IntelliJ**: open the `lanes` folder and press **Load** on "Maven build script found" (or right-click `java/pom.xml`, "Add as Maven Project"). Then choose "Java lane" and the debug button; it uses `shared/models/local.md`. "Python lane" needs the Python plugin, which IntelliJ Community lacks; "Next.js page" is in `.run/` too. Tried: a breakpoint in `Instance.step` stops, and Threads & Variables shows `this.run` with its turns.

Put the first breakpoint in `step` of `Instance.java`, `instance.py` or `instance.ts`, and say "hello". From there: `want` shows what it waits for, then the prompt, then the answer, then `hear`, and the run has grown. Each lane's own README has a table "to see X, put a breakpoint at Y".

With the `mock` model, `script:files`, `script:command` or `script:build` in your words play a fixed conversation (all of them are in `conformance/scripts.ts`). Start it with `bun conformance/mock-model.ts`.

## Traces elsewhere

Each lane keeps its newest spans itself (`GET /v1/traces`), so nothing more is needed. To send them to Jaeger, Grafana or another collector as well, set `OTEL_EXPORTER_OTLP_ENDPOINT` (for example `http://localhost:4318`) before `./lanes.sh up`.

## Change a rule

1. Write it in [CONTRACT.md](CONTRACT.md).
2. Write a check for it in `conformance/check.ts`, and see it fail.
3. Change the lanes until `./lanes.sh check` passes.

That page and that check are what the Rust version will be written from.

## What is left out

Terminals (shell, claude and codex sessions), MCP servers, the app's own tools and so the designer engine, pairing with a phone, themes, pets, the command line, sealed instances.
