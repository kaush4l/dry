// A small hand-made tracer for the web lane (service "dry-web").
// One SERVER span per proxied request; its trace id and span id are sent on as
// `traceparent` so the backend's spans hang under it. Telemetry must never break
// a request, so every public function catches its own errors.

import { ROOT_CONTEXT, SpanKind, SpanStatusCode, TraceFlags, trace } from "@opentelemetry/api";
import type { Span, Tracer } from "@opentelemetry/api";
import { BasicTracerProvider, BatchSpanProcessor } from "@opentelemetry/sdk-trace-base";
import type { SpanProcessor } from "@opentelemetry/sdk-trace-base";
import { OTLPTraceExporter } from "@opentelemetry/exporter-trace-otlp-http";
import { resourceFromAttributes } from "@opentelemetry/resources";

// Next may load this file once for instrumentation and again for route code,
// so the tracer lives on globalThis to make sure there is only one provider.
const KEY = Symbol.for("dry.web.tracer");
type Holder = { tracer: Tracer | null };
const holder: Holder = ((globalThis as Record<symbol, unknown>)[KEY] ??= { tracer: null }) as Holder;

/** Paths the contract keeps out of traces (section 12). Checked on the path after /lane/{name}. */
const UNTRACED = [/^\/v1\/traces(\/|$)/, /^\/v1\/events(\/|$)/, /^\/healthz(\/|$)/, /^\/openapi\.json$/, /^\/docs(\/|$)/];

export function isUntraced(path: string): boolean {
  return UNTRACED.some((pattern) => pattern.test(path));
}

/** Starts the provider once. OTLP export only when OTEL_EXPORTER_OTLP_ENDPOINT is set. */
export function initTracing(): void {
  try {
    if (holder.tracer) return;
    const processors: SpanProcessor[] = [];
    if (process.env.OTEL_EXPORTER_OTLP_ENDPOINT) {
      processors.push(new BatchSpanProcessor(new OTLPTraceExporter()));
    }
    const provider = new BasicTracerProvider({
      resource: resourceFromAttributes({ "service.name": "dry-web" }),
      spanProcessors: processors,
    });
    holder.tracer = provider.getTracer("dry-web");
  } catch (error) {
    console.error("dry-web: tracing did not start:", error);
  }
}

const TRACEPARENT = /^00-([0-9a-f]{32})-([0-9a-f]{16})-[0-9a-f]{2}$/;

/** Turns /v1/instances/helper-1/say into /v1/instances/{id}/say so span names stay few. */
function nameOf(path: string): string {
  return path
    .replace(/^(\/v1\/instances\/)[^/]+/, "$1{id}")
    .replace(/^(\/v1\/instances\/\{id\}\/moments\/)[^/]+/, "$1{seq}")
    .replace(/^(\/v1\/traces\/)[^/]+/, "$1{trace_id}");
}

export type ProxySpan = {
  /** The header to send to the backend. */
  traceparent: string;
  /** Ends the span once; later calls do nothing. */
  end(status: number | null, failed: boolean): void;
};

/**
 * Starts the span for one proxied request. `path` is the backend path (after the
 * lane prefix). Returns null when this path is not traced or tracing is not working;
 * the caller then forwards the browser's own traceparent, if any, untouched.
 */
export function startProxySpan(
  method: string,
  lane: string,
  path: string,
  incoming: string | null,
): ProxySpan | null {
  try {
    if (isUntraced(path)) return null;
    initTracing();
    if (!holder.tracer) return null;

    let parentContext = ROOT_CONTEXT;
    const match = incoming?.trim().toLowerCase().match(TRACEPARENT);
    if (match && !/^0+$/.test(match[1]) && !/^0+$/.test(match[2])) {
      parentContext = trace.setSpanContext(ROOT_CONTEXT, {
        traceId: match[1],
        spanId: match[2],
        traceFlags: TraceFlags.SAMPLED,
        isRemote: true,
      });
    }

    const span: Span = holder.tracer.startSpan(
      `${method} /lane/${lane}${nameOf(path)}`,
      {
        kind: SpanKind.SERVER,
        attributes: {
          "http.request.method": method,
          "url.path": `/lane/${lane}${path}`,
          "dry.lane": lane,
        },
      },
      parentContext,
    );
    const { traceId, spanId } = span.spanContext();
    let ended = false;
    return {
      traceparent: `00-${traceId}-${spanId}-01`,
      end(status, failed) {
        if (ended) return;
        ended = true;
        try {
          if (status !== null) span.setAttribute("http.response.status_code", status);
          if (failed || (status !== null && status >= 500)) {
            span.setStatus({ code: SpanStatusCode.ERROR });
          }
          span.end();
        } catch {
          // telemetry never breaks a request
        }
      },
    };
  } catch {
    return null;
  }
}
