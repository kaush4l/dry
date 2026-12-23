# dry, the Bun lane

The whole application in one language, TypeScript, on Bun alone. It follows `../CONTRACT.md` and serves its own chat page.

## Run

```text
cd lanes && bun install          # once, the workspace root
cd bun && bun run start          # http://127.0.0.1:8083  (chat page at /, Swagger UI at /docs)
bun test                         # the engine, the model APIs, path safety, restart from disk
bunx tsc --noEmit                # types
bun ../conformance/check.ts bun  # the shared check (needs the mock model on 8090)
                                 # the MCP checks: see conformance/mcp-check.ts (they start the lane as lanes.sh says)
```

Settings are the environment variables of contract section 13 (`PORT`, `LANE_SHARED`, `LANE_STATE`, `DRY_MODEL_FILE`, `OTEL_EXPORTER_OTLP_ENDPOINT`). The check wants `DRY_MODEL_FILE=../shared/models/mock.md`. The endpoint file's `api` is `chat`, `messages`, `responses` or `command`; for the other three the check is `bun ../conformance/check.ts bun --api messages` (also `responses`, `command`) with the lane started on `mock-messages.md` (and so on) and `DRY_MOCK_KEY` set.

## How it fits

```text
api.ts (thin) ─► instances.ts ─► instance.ts: step() ─► agent.ts: want / hear   (pure)
                                       │                       ▲ prompts.ts, phases.ts
                                       ├─ model.ts   asks the model in the endpoint's API (§16):
                                       │    chat here; model-messages.ts, model-responses.ts, model-command.ts
                                       │    stream.ts sends and reads the events of the first three; wire.ts what they share
                                       ├─ tools.ts   does a tool ── workfolder.ts (path safety), artifacts.ts
                                       ├─ mcp.ts     starts and speaks to the MCP servers (§17); served.ts decides (pure)
                                       └─ telemetry.ts  spans, kept in memory and sent over OTLP
```

One table of routes in `api.ts` both answers requests and writes `/openapi.json`; the zod schemas in `domain.ts` are the types and the OpenAPI schemas.

## Debug

- VS Code: install the **Bun for Visual Studio Code** extension, open this folder, and start `src/main.ts` with its "Debug" button (or a launch configuration of type `bun`).
- Anywhere: `bun --inspect src/main.ts`, then open the debugger URL it prints (`bun --inspect-wait` waits for you before the first line).

## To see X, put a breakpoint at Y

| to see | file | function |
|---|---|---|
| what the run waits for | `src/agent.ts` | `waits` (then `want`) |
| how something said changes the run | `src/agent.ts` | `hear` |
| a model answer become steps, ids repaired | `src/agent.ts` | `heardReply`, `withOwnIds` |
| the pieces of an answer put together, a call's values parsed | `src/model.ts`, `src/wire.ts` | `ChatReader`, `valuesOf` |
| why a call was refused | `src/agent.ts` | `refusalOf` |
| the whole host, one step | `src/instance.ts` | `step` |
| the phase now, and the section the model reads | `src/phases.ts` | `phaseNow`, `section` |
| the exact prompt the model is sent | `src/prompts.ts` | `buildPrompt` |
| when a run is too long | `src/prompts.ts` | `tooLong`, `size` |
| which API is spoken | `src/model.ts` | `ask` |
| the request on the wire, `chat` | `src/model.ts` | `chatWire`, `ChatReader.add` |
| the request on the wire, Anthropic `messages` | `src/model-messages.ts` | `messagesWire`, `MessagesReader.add`, `MessagesReader.reply` |
| the request on the wire, OpenAI `responses` | `src/model-responses.ts` | `responsesWire`, `ResponsesReader.add`, `ResponsesReader.reply` |
| the text a `command` program is given, and how it fails | `src/model-command.ts` | `commandText`, `askProgram` |
| the key, the events read, the errors found, the order of failures | `src/stream.ts` | `exchange`, `dataOf`, `errorOf` |
| a Prompt's artifacts taken apart for `messages` and `responses` | `src/wire.ts` | `apart` |
| the endpoint file read and refused | `src/engine-files.ts` | `parseEndpoint` |
| a tool running | `src/tools.ts` | `runTool` |
| a server's tool being done, or why it was not | `src/instance.ts`, `src/mcp.ts` | `doIt`, `Servers.call` |
| the question before a server starts, and its answer | `src/served.ts`, `src/agent.ts` | `serverToAsk`, `questionAbout`, `heardAboutServer` |
| a server started, greeted and listed (once) | `src/mcp.ts` | `Servers.ready`, `Servers.start`, `Servers.list` |
| a server that died, started again once a turn | `src/mcp.ts` | `Servers.ready`, `McpServer.watch` |
| the JSON-RPC lines to and from a server | `src/mcp.ts` | `McpServer.request`, `McpServer.heard` |
| a server's tool becoming a card | `src/served.ts` | `cardOfTool`, `serverCards` |
| why a server's call was refused | `src/agent.ts` | `refusalOfServerCall` |
| a result of a server in words | `src/served.ts` | `wordsOfResult` |
| `calc.add` ↔ `calc__add` on the model's wire | `src/served.ts`, `src/model.ts` | `toWire`, `fromWire`, `ask` |
| the `## mcp` of an engine file read and refused | `src/engine-files.ts` | `readServerLine`, `readServerSetting`, `checkServerTool` |
| servers ended (stop, delete, lane stop) | `src/mcp.ts`, `src/main.ts` | `Servers.stopAll`, `McpServer.stop` |
| a path being checked | `src/workfolder.ts` | `look` |
| the artifacts put last | `src/artifacts.ts` | `laidOut` |
| a moment being recorded | `src/instance.ts` | `apply` |
| held words | `src/instance.ts` | `say`, `hearHeld` |
| a request arriving, who may call | `src/server.ts` | `answerFor`, `mayCall` |
| a request body being read | `src/api.ts` | `readBody` |
| a span being made | `src/telemetry.ts` | `inSpan` |
| the instances read back from disk | `src/instances.ts` | `restore` |
