"""The HTTP API (CONTRACT section 11): thin. Every route asks `Instances` or `Instance` and answers.

Also here: the one shape of every error, `Problem`, and the app with its Swagger UI.
"""

import asyncio
import platform
from collections.abc import AsyncIterator
from contextlib import asynccontextmanager
from typing import Any

import fastapi
import httpx
from fastapi import APIRouter, FastAPI, Request
from fastapi.exceptions import RequestValidationError
from fastapi.responses import HTMLResponse, JSONResponse, StreamingResponse
from starlette.exceptions import HTTPException
from starlette.staticfiles import StaticFiles
from swagger_ui_bundle import swagger_ui_path

from . import telemetry
from .domain import (
    Answer,
    CameBack,
    Card,
    Done,
    Engine,
    Files,
    Hello,
    Mode,
    Moment,
    MomentShown,
    Pace,
    Problem,
    Shown,
    Span,
    Start,
    Summary,
    Trace,
    Words,
    to_json,
)
from .engine_files import Shared, card_of, load_shared, read_endpoint
from .errors import ApiError, not_found
from .guard import Guard, problem
from .instance import DROPPED, Bus
from .instances import Instances
from .settings import Settings

KEEP_ALIVE = 15
PROBLEMS: dict[int | str, dict[str, Any]] = {code: {"model": Problem} for code in (400, 404, 409)}
# Relative addresses: the web page shows this at /lane/python/docs too. The files come from the lane, not a CDN.
SWAGGER_PAGE = """<!doctype html><html><head><title>dry lane: Swagger UI</title>
<link rel="stylesheet" href="docs/ui/swagger-ui.css"></head><body><div id="ui"></div>
<script src="docs/ui/swagger-ui-bundle.js"></script>
<script>SwaggerUIBundle({url: "openapi.json", dom_id: "#ui"})</script></body></html>"""


def install_error_handlers(app: FastAPI) -> None:
    @app.exception_handler(ApiError)
    async def api_error(_: Request, why: ApiError) -> JSONResponse:
        return problem(why.status, why.code, why.message)

    @app.exception_handler(RequestValidationError)
    async def invalid(request: Request, why: RequestValidationError) -> JSONResponse:
        if request.scope.get("too_large"):
            return problem(413, "too_large", "The body is too large.")
        first = why.errors()[0]
        where = ".".join(str(part) for part in first["loc"] if part != "body")
        return problem(400, "bad_request", f"{where}: {first['msg']}." if where else f"{first['msg']}.")

    @app.exception_handler(HTTPException)
    async def http_error(request: Request, why: HTTPException) -> JSONResponse:
        if request.scope.get("too_large"):
            return problem(413, "too_large", "The body is too large.")
        if why.status_code in (404, 405):
            return problem(404, "not_found", f"There is no {request.method} {request.url.path}.")
        return problem(400, "bad_request", "The request cannot be answered.")

    @app.exception_handler(Exception)
    async def broken(_: Request, why: Exception) -> JSONResponse:
        return problem(500, "internal", "The server could not do that. Look at its log.")


# ---------------------------------------------------------------- the routes


def routes(
    shared: Shared, instances: Instances, bus: Bus, store: telemetry.SpanStore, model: str, address: str
) -> APIRouter:
    router = APIRouter(prefix="/v1", responses=PROBLEMS)

    def route(method: str, path: str, operation: str, summary: str, tag: str, **more: Any) -> Any:
        return router.api_route(path, methods=[method], operation_id=operation, summary=summary, tags=[tag], **more)

    @route("GET", "/hello", "hello", "Which lane this is", "engines")
    async def hello() -> Hello:
        language, framework = f"Python {platform.python_version()}", f"FastAPI {fastapi.__version__}"
        return Hello(lane="python", language=language, framework=framework, protocol=1, model=model, address=address)

    @route("GET", "/engines", "listEngines", "The engines, by name", "engines")
    async def list_engines() -> list[Engine]:
        return [shared.engines[name] for name in sorted(shared.engines)]

    @route("GET", "/tools", "listTools", "The tool cards of a mode", "engines")
    async def list_tools(mode: Mode = "native") -> list[Card]:
        return [card_of(spec, mode) for spec in shared.tool_specs]

    @route("GET", "/instances", "listInstances", "All instances, oldest first", "instances")
    async def list_instances() -> list[Summary]:
        return instances.summaries()

    @route("POST", "/instances", "startInstance", "Start an instance", "instances", status_code=201)
    async def start_instance(body: Start) -> Summary:
        return (await instances.start(body)).summary()

    @route("GET", "/instances/{id}", "openInstance", "One instance and its run", "instances")
    async def open_instance(id: str) -> Shown:
        return instances.get(id).shown()

    @route("DELETE", "/instances/{id}", "removeInstance", "Stop and delete an instance", "instances")
    async def remove_instance(id: str) -> Done:
        await instances.remove(id)
        return Done(done="Removed.")

    @route("POST", "/instances/{id}/say", "say", "Say something to the run", "instances")
    async def say(id: str, body: Words) -> Done:
        return Done(done=await instances.get(id).say(body.words))

    @route("POST", "/instances/{id}/stop", "stop", "Stop the run", "instances")
    async def stop(id: str) -> Done:
        await instances.get(id).stop()
        return Done(done="Stopped.")

    @route("POST", "/instances/{id}/allow", "allow", "Answer yes or no to a call", "instances")
    async def allow(id: str, body: Answer) -> Done:
        await instances.get(id).allow(body.call, body.yes)
        return Done(done="Heard.")

    @route("POST", "/instances/{id}/again", "again", "Try the failed step once more", "instances")
    async def again(id: str) -> Done:
        await instances.get(id).again()
        return Done(done="Trying again.")

    @route("POST", "/instances/{id}/shorten", "shorten", "Shorten the run with notes", "instances")
    async def shorten(id: str) -> Done:
        await instances.get(id).shorten()
        return Done(done="Shortening.")

    @route("POST", "/instances/{id}/step", "step", "Take one step of a paused instance", "instances")
    async def step(id: str) -> Done:
        await instances.get(id).step_once()
        return Done(done="One step.")

    @route("POST", "/instances/{id}/pace", "setPace", "Run on, or go step by step", "instances")
    async def set_pace(id: str, body: Pace) -> Done:
        await instances.get(id).set_pace(body.pace)
        return Done(done=f"Pace is {body.pace}.")

    @route(
        "POST", "/instances/{id}/came-back", "cameBack", "The page gives back a tool's result (embedded)", "instances"
    )
    async def came_back(id: str, body: CameBack) -> Done:
        await instances.get(id).came_back(body)
        return Done(done="Heard.")

    @route("GET", "/instances/{id}/files", "listFiles", "The text files of the work folder", "observe")
    async def list_files(id: str) -> Files:
        return Files(files=await asyncio.to_thread(instances.get(id).folder.text_files))

    @route("GET", "/instances/{id}/moments", "listMoments", "The moments of an instance, oldest first", "observe")
    async def list_moments(id: str) -> list[Moment]:
        return [shown.moment for shown in instances.get(id).moments]

    @route("GET", "/instances/{id}/moments/{seq}", "openMoment", "One moment, with the run before and after", "observe")
    async def open_moment(id: str, seq: int) -> MomentShown:
        found = [shown for shown in instances.get(id).moments if shown.moment.seq == seq]
        if not found:
            raise not_found(f"No moment {seq}.")
        return found[0]

    events_answer = {
        200: {
            "description": "hello, instance, growing, moment, gone",
            "content": {"text/event-stream": {"schema": {"type": "string"}}},
        }
    }

    @route(
        "GET",
        "/events",
        "events",
        "Every change, as server-sent events",
        "observe",
        response_model=None,
        responses=events_answer,
    )
    async def events() -> StreamingResponse:
        headers = {"cache-control": "no-cache", "x-accel-buffering": "no"}
        return StreamingResponse(event_stream(instances, bus), media_type="text/event-stream", headers=headers)

    @route("GET", "/traces", "listTraces", "The newest traces", "observe")
    async def list_traces(limit: int = 50) -> list[Trace]:
        return store.traces(limit)

    @route("GET", "/traces/{trace_id}", "openTrace", "The spans of one trace, by start", "observe")
    async def open_trace(trace_id: str) -> list[Span]:
        return store.spans_of(trace_id)

    return router


async def event_stream(instances: Instances, bus: Bus) -> AsyncIterator[str]:
    queue: asyncio.Queue[tuple[str, str]] = asyncio.Queue()
    bus.queues.add(queue)  # subscribe first, so nothing between `hello` and the first wait is missed
    try:
        yield f"event: hello\ndata: {to_json({'instances': instances.summaries()})}\n\n"
        while True:
            try:
                event, data = await asyncio.wait_for(queue.get(), KEEP_ALIVE)
            except TimeoutError:
                yield ": keep-alive\n\n"
                continue
            if (event, data) == DROPPED:
                return
            yield f"event: {event}\ndata: {data}\n\n"
    finally:
        bus.queues.discard(queue)


# ---------------------------------------------------------------- the app


def create_app(settings: Settings) -> FastAPI:
    store = telemetry.start(settings.otlp_endpoint)
    shared = load_shared(settings.shared)
    endpoint = read_endpoint(str(settings.model_file), settings.model_file.read_text(encoding="utf-8"))
    client = httpx.AsyncClient(timeout=httpx.Timeout(600, connect=10), transport=httpx.AsyncHTTPTransport(retries=0))
    bus = Bus()
    instances = Instances(shared, endpoint, settings.state, client, bus)
    instances.load()

    @asynccontextmanager
    async def lifespan(_: FastAPI) -> AsyncIterator[None]:
        instances.resume()
        yield
        await instances.close()
        await client.aclose()

    app = FastAPI(
        title="dry lane: python",
        version="1",
        lifespan=lifespan,
        servers=[{"url": "."}],  # next to this document, so "Try it out" also works at /lane/python/docs
        docs_url=None,  # our own below
        redoc_url=None,
        separate_input_output_schemas=False,
        # FastAPI makes the server span itself; its per-operation spans would sit between it and our turn.
        telemetry={"metrics": False, "logs": False, "operation_spans": False, "exclude": telemetry.untraced},
    )
    app.include_router(routes(shared, instances, bus, store, endpoint.model, endpoint.address))
    install_error_handlers(app)
    app.add_middleware(Guard, port=settings.port)

    @app.get("/healthz", include_in_schema=False)
    async def healthz() -> dict[str, bool]:
        return {"ok": True}

    @app.get("/docs", include_in_schema=False)
    async def docs() -> HTMLResponse:
        return HTMLResponse(SWAGGER_PAGE)

    app.mount("/docs/ui", StaticFiles(directory=str(swagger_ui_path)), name="swagger-ui")

    original = app.openapi

    def openapi() -> dict[str, Any]:
        """FastAPI adds a 422 and its two schemas to every operation; errors here are always `Problem`."""
        schema = original()
        for methods in schema["paths"].values():
            for operation in methods.values():
                operation["responses"].pop("422", None)
        for name in ("HTTPValidationError", "ValidationError"):
            schema.get("components", {}).get("schemas", {}).pop(name, None)
        return schema

    app.openapi = openapi  # type: ignore[method-assign]
    return app
