// The HTTP server: who may call, the routes of api.ts, Swagger UI, the chat page, the unkernel files.
import { type Span as OtelSpan, SpanStatusCode } from "@opentelemetry/api";
import { realpathSync, statSync } from "node:fs";
import { dirname, join, resolve, sep } from "node:path";
import { match, openApi, readBody, routes } from "./api.ts";
import type { Shared } from "./domain.ts";
import { Problem } from "./instance.ts";
import type { Instances } from "./instances.ts";
import { contextOf, inSpan } from "./telemetry.ts";
import { tryOr } from "./text.ts";
import { Refused } from "./workfolder.ts";

const UNKERNEL = resolve(import.meta.dir, "../../../unkernel-web");
const SWAGGER = dirname(Bun.resolveSync("swagger-ui-dist/package.json", import.meta.dir));
const SWAGGER_FILES = ["swagger-ui.css", "swagger-ui-bundle.js", "swagger-ui-standalone-preset.js", "favicon-32x32.png"];
const NO_SPAN = [/^\/v1\/traces/, /^\/v1\/events$/, /^\/healthz$/, /^\/openapi\.json$/, /^\/docs/];
// The page runs a Linux kernel in the browser, which needs these two on every response.
const ISOLATION = { "cross-origin-opener-policy": "same-origin", "cross-origin-embedder-policy": "require-corp", "cross-origin-resource-policy": "same-origin" };

const problem = (error: Problem) => Response.json({ error: error.message, code: error.code }, { status: error.status });

/** Section 11, "Who may call": only this machine's names, only our own page. */
function mayCall(request: Request, port: number): Problem | null {
  const host = new URL(`http://${request.headers.get("host") ?? ""}`).hostname;
  if (host !== "localhost" && host !== "127.0.0.1") return new Problem(403, "host_refused", "This server answers to localhost and 127.0.0.1 only.");
  const origin = request.headers.get("origin");
  const ours = [`http://localhost:${port}`, `http://127.0.0.1:${port}`, "http://localhost:3000", "http://127.0.0.1:3000"];
  if (origin !== null && !ours.includes(origin)) return new Problem(403, "origin_refused", "Only the lane's own page may call this server.");
  return null;
}

// Relative addresses only: the page is also read behind the web page's proxy, at /lane/bun/docs.
const docsPage = `<!doctype html><html><head><meta charset="utf-8"><title>dry lane: Swagger UI</title><link rel="stylesheet" href="docs/swagger-ui.css"></head>
<body><div id="ui"></div><script src="docs/swagger-ui-bundle.js"></script><script>SwaggerUIBundle({ url: "openapi.json", dom_id: "#ui" })</script></body></html>`;

/** A file of a folder, only when it is really inside that folder. */
function fileInside(root: string, path: string): Response | null {
  const wanted = resolve(root, `.${sep}${path}`);
  if (!tryOr(() => statSync(wanted).isFile(), false)) return null;
  if (!realpathSync(wanted).startsWith(realpathSync(root) + sep)) return null;
  return new Response(Bun.file(wanted));
}

export function startServer(port: number, instances: Instances, shared: Shared, page: Map<string, Blob>, hello: unknown): ReturnType<typeof Bun.serve> {
  const table = routes({ instances, shared, hello, events: (request) => events(request, instances, server) });
  const spec = openApi(table);
  const server = Bun.serve({
    hostname: "127.0.0.1",
    port,
    idleTimeout: 120, // the event stream turns its own timeout off, see `events`
    fetch: async (request) => {
      const refused = mayCall(request, server.port ?? port);
      const answer = refused ? problem(refused) : await answerFor(request).catch(answerOf);
      for (const [name, value] of Object.entries(ISOLATION)) answer.headers.set(name, value);
      return answer;
    },
  });

  async function answerFor(request: Request): Promise<Response> {
    const url = new URL(request.url);
    const path = url.pathname;
    if (path === "/healthz") return Response.json({ ok: true });
    if (path === "/openapi.json") return Response.json(spec);
    if (path === "/docs") return new Response(docsPage, { headers: { "content-type": "text/html; charset=utf-8" } });
    if (path.startsWith("/docs/")) return SWAGGER_FILES.includes(path.slice(6)) ? new Response(Bun.file(join(SWAGGER, path.slice(6)))) : notFound();
    if (path.startsWith("/unkernel/")) return fileInside(UNKERNEL, decodeURIComponent(path.slice(10))) ?? notFound();
    const found = match(table, request.method, path);
    if (!found) return request.method === "GET" && page.has(path) ? new Response(page.get(path)) : notFound();
    const call = async (span?: OtelSpan) => {
      try {
        return await found.route.handler({ params: found.params, query: url.searchParams, body: await readBody(request, found.route), request });
      } catch (why) {
        const answer = answerOf(why);
        if (answer.status >= 500) span?.setStatus({ code: SpanStatusCode.ERROR }); // a 4xx is the caller's mistake, not a failure
        return answer;
      }
    };
    if (NO_SPAN.some((pattern) => pattern.test(path))) return call();
    return inSpan(`${request.method} ${found.route.path}`, "server", { "http.request.method": request.method, "http.route": found.route.path }, call, contextOf(request.headers));
  }
  return server;
}

/** A Problem as it is, anything else as a 500 that says nothing of the inside. */
function answerOf(why: unknown): Response {
  if (why instanceof Problem) return problem(why);
  if (why instanceof Refused) return problem(new Problem(400, "bad_request", why.message));
  if (why instanceof URIError) return notFound(); // a path that cannot be decoded
  console.error(why);
  return problem(new Problem(500, "internal", "Something went wrong inside the lane."));
}

const MOST_BEHIND = 10_000;

const notFound = () => problem(new Problem(404, "not_found", "There is nothing at this address."));

/** The server-sent events (section 11): hello first, then every change, a comment line every 15 s. */
function events(request: Request, instances: Instances, server: { timeout(request: Request, seconds: number): void }): Response {
  server.timeout(request, 0); // no idle timeout: this answer lasts as long as the page watches
  const encoder = new TextEncoder();
  let stop = () => {};
  const stream = new ReadableStream<Uint8Array>({
    start(out) {
      const send = (text: string) => {
        try {
          out.enqueue(encoder.encode(text));
          if ((out.desiredSize ?? 0) < -MOST_BEHIND) { stop(); out.close(); } // it does not read: drop it
        } catch { stop(); }
      };
      const unwatch = instances.watch((event, data) => send(`event: ${event}\ndata: ${JSON.stringify(data)}\n\n`));
      const beat = setInterval(() => send(": still here\n\n"), 15000);
      stop = () => { clearInterval(beat); unwatch(); };
    },
    cancel: () => stop(),
  });
  return new Response(stream, { headers: { "content-type": "text/event-stream", "cache-control": "no-cache" } });
}
