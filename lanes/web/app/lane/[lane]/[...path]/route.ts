// The web lane's only door to the backends: /lane/{java|python|bun}/... is passed
// straight through to http://127.0.0.1:{port}/... The browser never talks to a
// backend directly, so the backends need no CORS and stay on 127.0.0.1.

import type { NextRequest } from "next/server";
import { hostAllowed, originAllowed, portOfHost } from "../../../../lib/guard";
import { LANE_NAMES, laneUrl, splitLanePath } from "../../../../lib/lanes";
import { startProxySpan } from "../../../../lib/trace";
import type { ProxySpan } from "../../../../lib/trace";

export const dynamic = "force-dynamic";
export const runtime = "nodejs";

// Headers that belong to one connection, not to the message (RFC 9110 section 7.6.1).
const HOP_BY_HOP = ["connection", "keep-alive", "proxy-authenticate", "proxy-authorization", "te", "trailer", "transfer-encoding", "upgrade"];

function problem(status: number, code: string, error: string): Response {
  return Response.json({ error, code }, { status });
}

/** Headers for the backend: no hop-by-hop, and no Host or Origin (the backend sees its own address). */
function requestHeaders(request: Request, span: ProxySpan | null): Headers {
  const headers = new Headers(request.headers);
  for (const name of [...HOP_BY_HOP, "host", "origin", "content-length"]) headers.delete(name);
  // Ask for plain bytes so the body can be passed on untouched.
  headers.set("accept-encoding", "identity");
  if (span) headers.set("traceparent", span.traceparent);
  // content-length is dropped above and re-set from the body when there is one
  const length = request.headers.get("content-length");
  if (length !== null) headers.set("content-length", length);
  return headers;
}

/** Points a backend redirect back through this lane so the browser stays on the web lane. */
function rewriteLocation(location: string, lane: string, base: string): string {
  if (location.startsWith(`${base}/`)) return `/lane/${lane}${location.slice(base.length)}`;
  if (location.startsWith("/") && !location.startsWith("//")) return `/lane/${lane}${location}`;
  return location;
}

function responseHeaders(upstream: Response, lane: string, base: string): Headers {
  const headers = new Headers(upstream.headers);
  for (const name of HOP_BY_HOP) headers.delete(name);
  // fetch already decoded the body, so the encoding and length no longer match it
  if (headers.has("content-encoding")) {
    headers.delete("content-encoding");
    headers.delete("content-length");
  }
  const location = headers.get("location");
  if (location) headers.set("location", rewriteLocation(location, lane, base));
  if (headers.get("content-type")?.startsWith("text/event-stream")) {
    headers.set("cache-control", "no-cache, no-transform");
    headers.set("x-accel-buffering", "no");
  }
  return headers;
}

/**
 * Passes the body through chunk by chunk and tells `done` when it ended, failed
 * or was cancelled by the browser, so the span covers the whole stream.
 */
function watchBody(body: ReadableStream<Uint8Array>, done: (failed: boolean) => void): ReadableStream<Uint8Array> {
  const reader = body.getReader();
  return new ReadableStream<Uint8Array>({
    async pull(controller) {
      try {
        const chunk = await reader.read();
        if (chunk.done) {
          controller.close();
          done(false);
        } else {
          controller.enqueue(chunk.value);
        }
      } catch (error) {
        controller.error(error);
        done(true);
      }
    },
    cancel(reason) {
      done(false);
      return reader.cancel(reason);
    },
  });
}

async function handle(request: NextRequest): Promise<Response> {
  const host = request.headers.get("host");
  if (!hostAllowed(host)) {
    return problem(403, "host_refused", "This address may only be used as localhost or 127.0.0.1.");
  }
  if (!originAllowed(request.headers.get("origin"), portOfHost(host))) {
    return problem(403, "origin_refused", "Only pages served from this same address may use this lane.");
  }

  const { pathname, search } = request.nextUrl;
  const split = splitLanePath(pathname);
  const lane = split?.lane ?? "";
  const base = laneUrl(lane);
  if (!base) {
    return problem(404, "not_found", `There is no lane named ${lane}. The lanes are: ${LANE_NAMES.join(", ")}.`);
  }

  const path = split!.path; // as the browser wrote it, still percent-encoded
  const span = startProxySpan(request.method, lane, path, request.headers.get("traceparent"));

  const hasBody = request.method !== "GET" && request.method !== "HEAD" && request.body !== null;
  let upstream: Response;
  try {
    upstream = await fetch(`${base}${path}${search}`, {
      method: request.method,
      headers: requestHeaders(request, span),
      body: hasBody ? request.body : undefined,
      // the browser closing the page aborts the backend request too
      signal: request.signal,
      redirect: "manual",
      cache: "no-store",
      // Node needs this to send a streamed body
      ...(hasBody ? { duplex: "half" } : {}),
    } as RequestInit);
  } catch {
    span?.end(null, true);
    return problem(502, "lane_down", `The ${lane} lane is not running. Start it with ./lanes.sh up ${lane}.`);
  }

  const headers = responseHeaders(upstream, lane, base);
  const noBody = upstream.body === null || request.method === "HEAD";
  if (noBody) span?.end(upstream.status, false);
  const body = noBody || !span ? upstream.body : watchBody(upstream.body!, (failed) => span.end(upstream.status, failed));
  return new Response(noBody ? null : body, { status: upstream.status, statusText: upstream.statusText, headers });
}

export const GET = handle;
export const POST = handle;
export const PUT = handle;
export const PATCH = handle;
export const DELETE = handle;
export const HEAD = handle;
export const OPTIONS = handle;
