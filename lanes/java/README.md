# dry, the Java lane

The engine of `../CONTRACT.md` as a Spring Boot server on `127.0.0.1:8081`. Java 25, Spring Boot 4.2.1, Spring AI 2.1.1 (its OpenAI client calls a `chat` model; `messages`, `responses` and `command` are plain Java), springdoc 3.3.0, OpenTelemetry SDK. MCP servers (CONTRACT section 17) are a plain stdio JSON-RPC client in `mcp/` (ProcessBuilder and Jackson): Spring AI's MCP client has its own session and transport objects and no process group, no-timeout waits or turn rules, so stepping through it would show its machinery and not the contract. Blocking code on virtual threads, so the debugger's call stack is the story.

## Run

```sh
./mvnw spring-boot:run                       # model from ../shared/models/local.md
DRY_MODEL_FILE=../shared/models/mock.md LANE_STATE=/tmp/dry-state ./mvnw spring-boot:run
./mvnw test                                  # fast; one Spring context (SmokeTest)
./mvnw -q -DskipTests package && java -jar target/dry-lane.jar
bun ../conformance/check.ts java             # with the mock model on :8090 and the lane on :8081
# MCP checks: LANE_SHARED=../shared/mcp DRY_MODEL_FILE=<a copy of ../shared/mcp/models/mcp.md> FAKE_MCP=../conformance/fake-mcp.ts FAKE_SECRET=.. FAKE_OTHER=..
bun ../conformance/mcp-check.ts java    # (also --restarted, and --refusals "<command>"; see the header of mcp-check.ts)
# the other model APIs: start the lane with ../shared/models/mock-messages.md (or -responses, -command), DRY_MOCK_KEY set,
bun ../conformance/check.ts java --api messages   # (or responses, command)
```

Settings: `PORT`, `LANE_SHARED`, `LANE_STATE`, `DRY_MODEL_FILE`, `OTEL_EXPORTER_OTLP_ENDPOINT`. Swagger UI: http://127.0.0.1:8081/docs, the document at `/openapi.json`.

## Debug in IntelliJ

Open the `lanes/java` folder (pom.xml), let it import. Open `dry.lane.Application`, click the green arrow beside `main`, "Debug". In "Edit Configurations" set the environment variables above (and working directory `lanes/java`). Each moment prints one line on the console. To see a whole run before and after a step, stop in `Instance.hear` and look at `old` and `run`.

## To see X, put a breakpoint at Y

| to see | class | method |
|---|---|---|
| what the run waits for | `engine/Agent` | `waits` (and `want`) |
| why words, an answer or a result was refused | `engine/Agent` | `hear`, `notWaitedFor` |
| how an answer becomes turns, ids and failed steps | `engine/Agent` | `answered`, `ownIds`, `refusal`, `goingTo` |
| the phase now, and the phase text | `engine/Phases` | `now`, `section` |
| the prompt the model is sent, shortening | `engine/Prompts` | `ask`, `size`, `tooLong`, `turnsForNotes` |
| the artifacts text | `engine/Artifacts` | `show` |
| the whole host: want, then act, then hear | `host/Instance` | `step` |
| what the worker does next, pace step, the 200-step limit | `host/Instance` | `takeJob` (and `turn`) |
| what is heard from a model answer or a tool, a late one dropped | `host/Instance` | `hearFromHost`, `finish` |
| a moment being made, the log line | `host/Instance` | `hear` |
| held words | `host/Instance` | `say`, `drainHeld` |
| stop and remove (the job is cancelled by interrupting the worker) | `host/Instance` | `stop`, `remove`, `cancel` |
| what the instance is doing (never stored) | `host/Instance` | `doing` |
| the servers an engine's file names (`## mcp`), or a mistake in it | `engine/EngineFiles` | `servers`, `checkServerName`, `variableNames`, `checkPhaseTools` |
| the question "may this server start?", and its yes or no kept in the run | `engine/Agent` | `question`, `startQuestion`, `serverAnswered` (and `waits`, `Waits.START`) |
| which of a server's tools are offered, named in a phase, refused | `engine/Served`, `engine/Agent` | `Served.offers`, `Served.named`, `servedRefusal`, `withServed` |
| servers started and listed before the model is asked (`thinking`) | `host/Instance` | `listServers` (then `Servers.listed`, `Servers.startAndList`) |
| a call of a server's tool, a server that ended, started again once a turn | `host/Instance`, `mcp/Servers` | `runServed`; `Servers.call`, `callIn`, `lookForEnd` |
| the JSON-RPC lines to and from a server | `mcp/Client` | `request`, `greet`, `list`, `call`, `parse`, `answerTheServer` |
| a server's program: started in its own group, lines in a queue, ended | `mcp/Program`, `tools/OwnGroup` | `Program.start`, `read`, `end`; `OwnGroup.command`, `kill` |
| a tool's card from `tools/list`, a result said in words | `mcp/Tool`, `mcp/Result` | `Tool.card`, `Tool.listed`, `Result.of` |
| `calc.add` on the wire is `calc__add` | `mcp/WireNames`, `model/ModelClient` | `out`, `back` (used in `ModelClient.ask`) |
| servers ended: stop, delete, the lane's stop | `host/Instance`, `host/Instances` | `stop`, `remove`, `endServers`; `Instances.close` |
| the model being asked: the span, the key, which API | `model/ModelClient` | `ask` |
| a `chat` request, and its chunks put together | `model/Chat` | `request`, `ask`, `Assembling.add` |
| a `messages` (Anthropic) request, and its answer | `model/Messages` | `body`, `messages`, `answer`, `Block.add` |
| a `responses` (OpenAI) request, and its answer | `model/Responses` | `body`, `input`, `answer` |
| the program that is the model (`command`): what it is given, how it ends | `model/Command` | `text`, `ask` |
| a streamed reply read: the events, `[DONE]`, an error event, ten minutes of silence | `model/ServerSent` | `post`, `read`, `Reading.event`, `errorOf` |
| the artifacts taken out of the last message again | `model/Apart` | `of` |
| the key: read at each ask, where it may go, hidden in the reply | `model/Key` | `read`, `refuseIfShown` |
| a failure's sentence (section 16) | `model/ModelFailed` | `cutOff`, `answered`, `ended` |
| the model file read, or refused at the start | `engine/EngineFiles` | `endpoint`, `problemOfLine`, `endpointOf` |
| a tool running | `tools/Tools` | `run` (then `FileTools`, `RunCommand`, `ArtifactTool`) |
| a path being refused | `tools/SafePath` | `parts`, `inside` |
| what is kept on disk, restart | `host/Instances`, `host/Instance` | `readBack`, `closeUnanswered`, `changed` |
| a request arriving | `api/InstanceApi`, `api/ObserveApi` | the route method; `api/HostFilter` for Host/Origin |
| spans | `api/TraceFilter`, `telemetry/SpanStore` | `doFilterInternal`, `onEnd` |
