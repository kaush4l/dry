"""OpenTelemetry (CONTRACT section 12): spans in memory for `/v1/traces`, and OTLP export when asked for.

A small ASGI middleware of ours makes the server span: it has to name the span after the route
(`POST /v1/instances/{id}/say`), skip the routes nobody wants traced, and not touch the event stream.
"""

import logging
from collections import deque
from datetime import UTC, datetime

from opentelemetry import trace
from opentelemetry.sdk.resources import Resource
from opentelemetry.sdk.trace import ReadableSpan, SpanProcessor, TracerProvider
from opentelemetry.sdk.trace.export import BatchSpanProcessor
from opentelemetry.trace import SpanContext, StatusCode
from starlette.types import Scope

from .domain import Span, Trace

SERVICE = "dry-python"
MOST_KEPT = 5000
UNTRACED = ("/v1/traces", "/v1/events", "/healthz", "/openapi.json", "/docs")


class SpanStore(SpanProcessor):
    """The newest 5000 ended spans, in memory."""

    def __init__(self) -> None:
        self.spans: deque[ReadableSpan] = deque(maxlen=MOST_KEPT)

    def on_end(self, span: ReadableSpan) -> None:
        self.spans.append(span)

    def traces(self, limit: int) -> list[Trace]:
        by_trace: dict[int, list[ReadableSpan]] = {}
        for span in list(self.spans):
            by_trace.setdefault(_context(span).trace_id, []).append(span)
        found = [self._trace(spans) for spans in by_trace.values()]
        return sorted(found, key=lambda one: one.start, reverse=True)[:limit]

    def spans_of(self, trace_id: str) -> list[Span]:
        spans = [span for span in list(self.spans) if f"{_context(span).trace_id:032x}" == trace_id]
        return [_span(span) for span in sorted(spans, key=lambda one: one.start_time or 0)]

    def _trace(self, spans: list[ReadableSpan]) -> Trace:
        ids = {_context(span).span_id for span in spans}
        roots = [span for span in spans if span.parent is None or span.parent.span_id not in ids]
        root = min(roots or spans, key=lambda one: one.start_time or 0)
        start = min(span.start_time or 0 for span in spans)
        end = max(span.end_time or 0 for span in spans)
        return Trace(
            trace_id=f"{_context(root).trace_id:032x}",
            name=root.name,
            start=_iso(start),
            ms=(end - start) / 1e6,
            spans=len(spans),
            failed=any(span.status.status_code == StatusCode.ERROR for span in spans),
        )


def _context(span: ReadableSpan) -> SpanContext:
    assert span.context is not None  # an ended span always has one
    return span.context


def _iso(nanoseconds: int) -> str:
    return datetime.fromtimestamp(nanoseconds / 1e9, UTC).isoformat(timespec="milliseconds").replace("+00:00", "Z")


def _span(span: ReadableSpan) -> Span:
    start, end = span.start_time or 0, span.end_time or 0
    attributes = {
        key: list(value) if isinstance(value, tuple) else value for key, value in (span.attributes or {}).items()
    }
    return Span(
        trace_id=f"{_context(span).trace_id:032x}",
        span_id=f"{_context(span).span_id:016x}",
        parent_id=f"{span.parent.span_id:016x}" if span.parent else None,
        name=span.name,
        kind=span.kind.name.lower() if span.kind.name in ("SERVER", "CLIENT") else "internal",  # type: ignore[arg-type]
        start=_iso(start),
        ms=(end - start) / 1e6,
        failed=span.status.status_code == StatusCode.ERROR,
        attributes=attributes,
    )


def start(otlp_endpoint: str | None) -> SpanStore:
    """Set up the tracer provider: the in-memory store, and the OTLP exporter when an endpoint is given."""
    store = SpanStore()
    provider = TracerProvider(resource=Resource.create({"service.name": SERVICE}))
    provider.add_span_processor(store)
    if otlp_endpoint:
        from opentelemetry.exporter.otlp.proto.http.trace_exporter import OTLPSpanExporter

        exporter = OTLPSpanExporter(endpoint=otlp_endpoint.rstrip("/") + "/v1/traces", timeout=5)
        provider.add_span_processor(BatchSpanProcessor(exporter, schedule_delay_millis=1000))
        logging.getLogger("opentelemetry").setLevel(logging.CRITICAL)  # a failing export must never be noisy
    trace.set_tracer_provider(provider)
    return store


tracer = trace.get_tracer("dry_lane")


def untraced(scope: Scope) -> bool:
    """FastAPI's own telemetry makes the server span (named after the route); these paths get none."""
    return scope.get("path", "").startswith(UNTRACED)
