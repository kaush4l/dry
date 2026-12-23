// CONTRACT section 11: the HTTP API, thin. One table of routes serves both ways:
// it answers requests and it writes /openapi.json, so the two cannot disagree.
import { z } from "zod";
import * as domain from "./domain.ts";
import { Problem } from "./instance.ts";
import type { Instances } from "./instances.ts";
import { cardsFor } from "./agent.ts";
import type { Shared } from "./domain.ts";
import { listTraces, spansOf } from "./telemetry.ts";
import { textFiles } from "./workfolder.ts";

type Route = {
  method: "GET" | "POST" | "DELETE";
  path: string;
  op: string; // operationId
  tag: "instances" | "engines" | "observe";
  summary: string;
  body?: keyof typeof bodies; // name of the schema of the request body
  answer: string; // name of the schema of the answer, `Name[]` for a list
  status?: number;
  handler: (call: Call) => Response | Promise<Response>;
};
export type Call = { params: Record<string, string>; query: URLSearchParams; body: any; request: Request };

const MIB = 1024 * 1024;
const bodies = { Start: domain.Start, Words: domain.Words, Answer: domain.Answer, Pace: domain.Pace, CameBack: domain.CameBack };
const done = (words: string) => Response.json({ done: words });

/** The routes. `app` holds everything they need. */
export function routes(app: { instances: Instances; shared: Shared; events: (request: Request) => Response; hello: unknown }): Route[] {
  const { instances, shared } = app;
  const id = (call: Call) => instances.get(call.params["id"]!);
  const route = (method: Route["method"], path: string, op: string, tag: Route["tag"], summary: string, answer: string, handler: Route["handler"], extra: Partial<Route> = {}): Route => ({ method, path, op, tag, summary, answer, handler, ...extra });
  const on = (path: string, op: string, summary: string, act: (call: Call) => string | void, body?: Route["body"]) =>
    route("POST", `/v1/instances/${path}`, op, "instances", summary, "Done", (call) => done(act(call) ?? "Done."), { body });
  return [
    route("GET", "/v1/hello", "hello", "engines", "Which lane this is", "Hello", () => Response.json(app.hello)),
    route("GET", "/v1/engines", "listEngines", "engines", "The engines, by name", "Engine[]", () => Response.json(shared.engines)),
    route("GET", "/v1/tools", "listTools", "engines", "The tools' cards for a mode", "Card[]", (call) => {
      const mode = z.enum(["native", "embedded"]).safeParse(call.query.get("mode") ?? "native");
      if (!mode.success) throw new Problem(400, "bad_request", "`mode` is native or embedded.");
      return Response.json(cardsFor(shared.tools.map((tool) => tool.name), shared, mode.data).cards);
    }),
    route("GET", "/v1/instances", "listInstances", "instances", "Every instance, oldest first", "Summary[]", () => Response.json(instances.list())),
    route("POST", "/v1/instances", "startInstance", "instances", "Start an instance of an engine", "Summary", (call) => Response.json(instances.start(call.body), { status: 201 }), { body: "Start", status: 201 }),
    route("GET", "/v1/instances/{id}", "openInstance", "instances", "One instance with its run", "Shown", (call) => Response.json(id(call).shown())),
    route("DELETE", "/v1/instances/{id}", "removeInstance", "instances", "Stop an instance and delete it", "Done", (call) => {
      instances.remove(call.params["id"]!);
      return done("Removed.");
    }),
    on("{id}/say", "say", "Say something to the instance", (call) => id(call).say(call.body.words), "Words"),
    on("{id}/stop", "stop", "Stop the run", (call) => id(call).stop()),
    on("{id}/allow", "allow", "Answer yes or no to the call that waits", (call) => id(call).allow(call.body.call, call.body.yes), "Answer"),
    on("{id}/again", "again", "Try the failed step once more", (call) => id(call).again()),
    on("{id}/shorten", "shorten", "Shorten the run with the model's notes", (call) => id(call).shorten()),
    on("{id}/step", "step", "Do one step of a paused instance", (call) => id(call).press()),
    on("{id}/pace", "setPace", "Run by itself, or one step at a time", (call) => id(call).setPace(call.body.pace), "Pace"),
    on("{id}/came-back", "cameBack", "The page's machine gives back a command's result", (call) => id(call).cameBack(call.body.call, call.body.words, call.body.failed, call.body.files), "CameBack"),
    route("GET", "/v1/instances/{id}/files", "listFiles", "observe", "The text files of the work folder", "Files", (call) => Response.json({ files: textFiles(id(call).work) })),
    route("GET", "/v1/instances/{id}/moments", "listMoments", "observe", "The moments, oldest first", "Moment[]", (call) => Response.json(id(call).moments.map((one) => one.moment))),
    route("GET", "/v1/instances/{id}/moments/{seq}", "openMoment", "observe", "One moment with the run before and after", "MomentShown", (call) => {
      const found = id(call).moments.find((one) => one.moment.seq === Number(call.params["seq"]));
      if (!found) throw new Problem(404, "not_found", `No moment ${call.params["seq"]}.`);
      return Response.json(found);
    }),
    route("GET", "/v1/events", "events", "observe", "Server-sent events: every change as it happens", "Events", (call) => app.events(call.request)),
    route("GET", "/v1/traces", "listTraces", "observe", "The newest traces", "Trace[]", (call) => Response.json(listTraces(Number(call.query.get("limit") ?? 50) || 50))),
    route("GET", "/v1/traces/{trace_id}", "openTrace", "observe", "The spans of one trace, by start", "Span[]", (call) => Response.json(spansOf(call.params["trace_id"]!))),
  ];
}

/** The route a request is for, with the values in its path. */
export function match(table: Route[], method: string, path: string): { route: Route; params: Record<string, string> } | null {
  const parts = path.split("/");
  for (const route of table) {
    const pattern = route.path.split("/");
    if (route.method !== method || pattern.length !== parts.length) continue;
    const params: Record<string, string> = {};
    try {
      const same = pattern.every((part, at) => (part.startsWith("{") ? (params[part.slice(1, -1)] = decodeURIComponent(parts[at]!)) !== "" : part === parts[at]));
      if (same) return { route, params };
    } catch {
      return null; // a path that cannot be decoded (`%zz`) is a path to nothing
    }
  }
  return null;
}

/** The request's body as JSON, checked against the route's schema. Sentences are for the person who called. */
export async function readBody(request: Request, route: Route): Promise<unknown> {
  if (!route.body) return undefined;
  const most = route.body === "CameBack" ? 8 * MIB : 64 * 1024;
  const tooLarge = new Problem(413, "too_large", `The body is over ${most / 1024} KiB.`);
  if (Number(request.headers.get("content-length")) > most) throw tooLarge; // refused before a byte is read
  const pieces: Uint8Array[] = [];
  let total = 0;
  for await (const piece of request.body ?? []) {
    total += piece.length;
    if (total > most) throw tooLarge; // a body that gave no length is counted as it comes
    pieces.push(piece);
  }
  let json: unknown;
  try {
    json = JSON.parse(Buffer.concat(pieces).toString("utf8"));
  } catch {
    throw new Problem(400, "bad_request", "The body is not JSON.");
  }
  const parsed = bodies[route.body].safeParse(json);
  if (parsed.success) return parsed.data;
  const issue = parsed.error.issues[0]!;
  throw new Problem(400, "bad_request", `${issue.path.join(".") || "The body"}: ${issue.message}.`);
}

// --- /openapi.json ---

const ref = (name: string) => ({ $ref: `#/components/schemas/${name}` });
const schemaOf = (name: string) => (name.endsWith("[]") ? { type: "array", items: ref(name.slice(0, -2)) } : name === "Events" ? { type: "string" } : ref(name));

export function openApi(table: Route[]): unknown {
  const registry = z.toJSONSchema(z.globalRegistry, { target: "openapi-3.0", uri: (name: string) => `#/components/schemas/${name}` } as never) as { schemas: Record<string, Record<string, unknown>> };
  for (const schema of Object.values(registry.schemas)) delete schema["$id"];
  for (const union of ["Turn", "Heard"]) registry.schemas[union]!["discriminator"] = { propertyName: "kind" };
  const paths: Record<string, Record<string, unknown>> = {};
  for (const route of table) {
    const params = [...route.path.matchAll(/\{(\w+)\}/g)].map((found) => ({ name: found[1], in: "path", required: true, schema: { type: "string" } }));
    const problem = { description: "A Problem", content: { "application/json": { schema: ref("Problem") } } };
    (paths[route.path] ??= {})[route.method.toLowerCase()] = {
      operationId: route.op, summary: route.summary, tags: [route.tag], parameters: params,
      ...(route.body ? { requestBody: { required: true, content: { "application/json": { schema: ref(route.body) } } } } : {}),
      responses: {
        [String(route.status ?? 200)]: { description: "The answer", content: { [route.answer === "Events" ? "text/event-stream" : "application/json"]: { schema: schemaOf(route.answer) } } },
        default: problem,
      },
    };
  }
  return { openapi: "3.0.3", info: { title: "dry lane: bun", version: "1" }, servers: [{ url: "." }], paths, components: { schemas: registry.schemas } };
}
