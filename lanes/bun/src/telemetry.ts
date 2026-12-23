// CONTRACT section 12: OpenTelemetry. Spans go to an in-memory store (for /v1/traces)
// and, when OTEL_EXPORTER_OTLP_ENDPOINT is set, out over OTLP/HTTP. The trace context
// travels by AsyncLocalStorage, which Bun supports, so a span started inside a handler
// is the parent of everything that handler starts.
import { type Context, type Span as OtelSpan, SpanKind, SpanStatusCode, context, propagation, trace } from "@opentelemetry/api";
import { OTLPTraceExporter } from "@opentelemetry/exporter-trace-otlp-http";
import { resourceFromAttributes } from "@opentelemetry/resources";
import { BatchSpanProcessor, type ReadableSpan, type SpanProcessor } from "@opentelemetry/sdk-trace-base";
import { NodeTracerProvider } from "@opentelemetry/sdk-trace-node";
import type { Span, Trace } from "./domain.ts";

const MOST_KEPT = 5000;
const KINDS = { server: SpanKind.SERVER, client: SpanKind.CLIENT, internal: SpanKind.INTERNAL };

const kept: Span[] = [];

const millis = (time: [number, number]) => time[0] * 1000 + time[1] / 1e6;

/** An ended span as the API shows it. */
function shown(span: ReadableSpan): Span {
  return {
    trace_id: span.spanContext().traceId,
    span_id: span.spanContext().spanId,
    parent_id: span.parentSpanContext?.spanId ?? null,
    name: span.name,
    kind: (Object.keys(KINDS) as Span["kind"][]).find((name) => KINDS[name] === span.kind) ?? "internal",
    start: new Date(millis(span.startTime)).toISOString(),
    ms: millis(span.endTime) - millis(span.startTime),
    failed: span.status.code === SpanStatusCode.ERROR,
    attributes: { ...span.attributes },
  };
}

/** Keeps the newest 5000 ended spans. */
const store: SpanProcessor = {
  onStart() {},
  onEnd(span) {
    kept.push(shown(span));
    if (kept.length > MOST_KEPT) kept.shift();
  },
  forceFlush: async () => {},
  shutdown: async () => {},
};

export function startTelemetry(): void {
  const endpoint = process.env["OTEL_EXPORTER_OTLP_ENDPOINT"];
  const spanProcessors: SpanProcessor[] = [store];
  if (endpoint) spanProcessors.push(new BatchSpanProcessor(new OTLPTraceExporter({ url: `${endpoint.replace(/\/+$/, "")}/v1/traces` }), { scheduledDelayMillis: 500 }));
  new NodeTracerProvider({ resource: resourceFromAttributes({ "service.name": "dry-bun" }), spanProcessors }).register();
}

/** The context a request brings in: its `traceparent`, when it has one. */
export function contextOf(headers: Headers): Context {
  const carrier: Record<string, string> = {};
  headers.forEach((value, name) => (carrier[name] = value));
  return propagation.extract(context.active(), carrier);
}

export type Attributes = Record<string, string | number | boolean>;

/** Run `work` inside a new span (a child of `parent`, or of the active one). A throw marks the span failed. */
export async function inSpan<T>(name: string, kind: "server" | "client" | "internal", attributes: Attributes, work: (span: OtelSpan) => Promise<T>, parent: Context = context.active()): Promise<T> {
  const span = trace.getTracer("dry-bun").startSpan(name, { kind: KINDS[kind], attributes }, parent);
  try {
    return await context.with(trace.setSpan(parent, span), () => work(span));
  } catch (why) {
    span.setStatus({ code: SpanStatusCode.ERROR, message: String((why as Error).message ?? why) });
    throw why;
  } finally {
    span.end();
  }
}

/** The ids of the span being run, for a moment to point at. */
export function activeIds(): { trace_id: string; span_id: string } {
  const ids = trace.getActiveSpan()?.spanContext();
  return { trace_id: ids?.traceId ?? "", span_id: ids?.spanId ?? "" };
}

/** Mark the span being run as failed (a host failure: model not reached, answer cut off). */
export function failActive(why: string): void {
  trace.getActiveSpan()?.setStatus({ code: SpanStatusCode.ERROR, message: why });
}

/** Newest first, one line for each trace. */
export function listTraces(limit: number): Trace[] {
  const traces = Object.entries(Object.groupBy(kept, (span) => span.trace_id)).map(([trace_id, group]) => {
    const spans = group!;
    const root = spans.find((span) => span.parent_id === null || !spans.some((other) => other.span_id === span.parent_id)) ?? spans[0]!;
    const start = Math.min(...spans.map((span) => Date.parse(span.start)));
    const end = Math.max(...spans.map((span) => Date.parse(span.start) + span.ms));
    return { trace_id, name: root.name, start: new Date(start).toISOString(), ms: end - start, spans: spans.length, failed: spans.some((span) => span.failed) };
  });
  return traces.sort((a, b) => b.start.localeCompare(a.start)).slice(0, limit);
}

/** The spans of one trace, by start. */
export function spansOf(traceId: string): Span[] {
  return kept.filter((span) => span.trace_id === traceId).sort((a, b) => a.start.localeCompare(b.start));
}
