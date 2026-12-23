# dry, the Python lane

The engine of `../CONTRACT.md` as a FastAPI server on `127.0.0.1:8082`. Python 3.14, uv, pydantic (frozen models), asyncio (one task per instance).

## Run

```sh
uv sync
uv run python -m dry_lane          # model from ../shared/models/local.md
DRY_MODEL_FILE=../shared/models/mock.md LANE_STATE=/tmp/dry-state uv run python -m dry_lane
uv run pytest -q && uv run ruff check . && uv run pyright
bun ../conformance/check.ts python   # with the mock model on :8090 and the lane on :8082
```

The model file's `api` picks how the model is spoken to: `chat` (default `models/local.md`), `messages`, `responses`, or `command` (a local program; see `models/mock-*.md`). `ask` in `model.py` chooses the module; the three HTTP APIs share the reading in `model.py` and differ only in their `wire_*.py`.

MCP servers (CONTRACT section 17) are named in an engine's `## mcp`; the checks are `bun ../conformance/mcp-check.ts python` with `LANE_SHARED=../shared/mcp` (see its header). `tests/test_mcp.py` speaks to `../conformance/fake-mcp.ts` when `bun` is there.

Settings: `PORT`, `LANE_SHARED`, `LANE_STATE`, `DRY_MODEL_FILE`, `OTEL_EXPORTER_OTLP_ENDPOINT`. Swagger UI: http://127.0.0.1:8082/docs.

## Debug

- **VS Code**: Run and Debug, "Python Debugger: Module", module `dry_lane`, working folder `lanes/python`, env as above. Or `uv run python -m debugpy --listen 5678 --wait-for-client -m dry_lane` and attach.
- **IntelliJ / PyCharm**: Run configuration "Python", "Module name" `dry_lane`, working directory `lanes/python`, interpreter `.venv/bin/python`, environment variables as above. Debug it (the shift-F9 bug icon).
- Each moment prints one line on stdout. A breakpoint inside a `match` arm of `Agent.hear` shows the whole run before it.

## To see X, put a breakpoint at Y

| to see | file | function |
|---|---|---|
| what the run waits for | `dry_lane/agent.py` | `Agent.waits` |
| the prompt the model is sent | `dry_lane/agent.py` | `Agent.prompt` |
| how an answer becomes turns, ids, failed steps | `dry_lane/agent.py` | `Agent._answered`, `Agent.refusal` |
| why a person's words were refused | `dry_lane/agent.py` | `Agent._said` |
| the whole host: ask the model or do a tool | `dry_lane/instance.py` | `Instance.step` |
| the loop of a turn, the 200-step limit | `dry_lane/instance.py` | `Instance.turn` |
| held words | `dry_lane/instance.py` | `Instance.say`, `Instance.hear_held` |
| a moment being made | `dry_lane/instance.py` | `Instance.hear` |
| the model asked: key, stream, errors, the failure sentences | `dry_lane/model.py` | `ask`, `read_key`, `event_data`, `error_text` |
| the request for chat, messages, responses | `dry_lane/wire_chat.py`, `wire_messages.py`, `wire_responses.py` | `request_body` (messages: `wire_messages`) |
| a stream becoming an answer, for each of those | the same three files | `Reader.add`, `Reader.replied` |
| a program being the model (`api: command`) | `dry_lane/wire_command.py` | `program_text`, `ask` |
| the model file's rules (section 16.6) | `dry_lane/engine_files.py` | `read_endpoint`, `_endpoint` |
| the artifacts taken out of a prompt again | `dry_lane/prompts.py` | `apart` |
| a tool running | `dry_lane/tools.py` | `do`, `run_command` |
| a path being refused | `dry_lane/folder.py` | `path_parts`, `Folder.place` |
| the phase now, the phase text | `dry_lane/phases.py` | `now`, `section` |
| the artifacts text | `dry_lane/artifacts.py` | `gather`, `laid_out` |
| a request arriving | `dry_lane/api.py` | the route function; `Guard.__call__` for Host/Origin |
| the `## mcp` section of an engine file, and its mistakes | `dry_lane/engine_files.py` | `_servers`, `_server`, `_setting`, `_check_server_tools` |
| the question "may this server start?" (asked once per server and run) | `dry_lane/agent.py` | `Agent.question_for`, `Agent._started` |
| which server tools a phase offers, and the sentence of a refused call | `dry_lane/agent.py` | `Agent.offers_served`, `Agent.served_cards`, `Agent.served_refusal`, `Agent.names` |
| servers started and listed before the model is asked | `dry_lane/instance.py` | `Instance.list_servers`, then `Servers.ensure_listed`, `Servers.list_once` |
| a server's tool called, a server that ended, started again once a turn | `dry_lane/instance.py`, `dry_lane/mcp.py` | `Instance.run_served`, `Servers.call` |
| the JSON-RPC lines to and from a server | `dry_lane/mcp.py` | `Connection.request`, `Connection.answer_to`, `Connection.greet`, `Connection.list_tools` |
| a server's tool as a card, a result as words, `calc.add` as `calc__add` | `dry_lane/mcp.py` | `cards_of`, `words_of`, `to_wire`, `from_wire` |
| servers ended (stop, delete, the lane's stop) | `dry_lane/instance.py`, `dry_lane/mcp.py` | `Instance.halt`, `Instances.close`, `Servers.end_all`, `Connection.close` |
| what is kept on disk, restart | `dry_lane/instances.py` | `Instances.load`, `Instance.changed` |
