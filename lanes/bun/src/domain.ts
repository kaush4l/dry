// CONTRACT section 2: the data, and nothing else. Each zod schema is both the
// TypeScript type (z.infer) and the OpenAPI schema of the same name.
import { z } from "zod";

// `named` gives a schema the name it has in /openapi.json.
const named = <T extends z.ZodType>(id: string, schema: T): T => schema.meta({ id });

export const Used = named("Used", z.object({ read: z.number().int(), wrote: z.number().int() }));
export const Call = named("Call", z.object({ id: z.string(), name: z.string(), with: z.unknown() }));

export const PersonTurn = named("PersonTurn", z.object({ kind: z.literal("person"), words: z.string() }));
// What a model answers: its words, thought and calls, and what it took to say them.
const answer = { words: z.string(), thought: z.string(), calls: z.array(Call), used: Used.nullable() };
export const ModelTurn = named("ModelTurn", z.object({ kind: z.literal("model"), ...answer }));
export const ToolTurn = named(
  "ToolTurn",
  z.object({ kind: z.literal("tool"), call: Call, allowed: z.boolean().nullable(), came_back: z.string().nullable(), failed: z.boolean() }),
);
export const NotesTurn = named("NotesTurn", z.object({ kind: z.literal("notes"), words: z.string(), asked: z.string(), used: Used.nullable() }));
export const Turn = named("Turn", z.discriminatedUnion("kind", [PersonTurn, ModelTurn, ToolTurn, NotesTurn]));

export const Said = named("Said", z.object({ kind: z.literal("said"), words: z.string() }));
export const Replied = named("Replied", z.object({ kind: z.literal("replied"), ...answer }));
export const Allowed = named("Allowed", z.object({ kind: z.literal("allowed"), yes: z.boolean() }));
export const CameBackHeard = named("CameBackHeard", z.object({ kind: z.literal("came_back"), words: z.string(), failed: z.boolean() }));
export const ShortenHeard = named("ShortenHeard", z.object({ kind: z.literal("shorten") }));
export const StoppedHeard = named("StoppedHeard", z.object({ kind: z.literal("stopped") }));
export const Heard = named("Heard", z.discriminatedUnion("kind", [Said, Replied, Allowed, CameBackHeard, ShortenHeard, StoppedHeard]));

// `servers`: a server's name → what the person answered about starting it (CONTRACT 17.3).
export const Run = named("Run", z.object({ engine: z.string(), turns: z.array(Turn), stopped: z.boolean(), shorten: z.boolean(), servers: z.record(z.string(), z.boolean()) }));

export const Message = named("Message", z.object({ role: z.enum(["user", "assistant", "tool"]), content: z.string(), calls: z.array(Call), call_id: z.string().nullable() }));
export const Card = named("Card", z.object({ name: z.string(), about: z.string(), takes: z.record(z.string(), z.unknown()), asks: z.boolean() }));
export const Prompt = named("Prompt", z.object({ system: z.string(), messages: z.array(Message), tools: z.array(Card), must_call: z.boolean() }));

export const Phase = named("Phase", z.object({ name: z.string(), tools: z.array(z.string()).nullable(), response: z.enum(["reply", "call"]), goal: z.string() }));
// An MCP server an engine names (CONTRACT 17.1): `tools` are the names the model is offered where no phase says otherwise, `passes` the names of variables it is given.
export const Server = named("Server", z.object({ name: z.string(), command: z.string(), passes: z.array(z.string()), tools: z.array(z.string()) }));
export const Engine = named(
  "Engine",
  z.object({ name: z.string(), about: z.string(), model: z.string().nullable(), tools: z.array(z.string()), mcp: z.array(Server), instructions: z.string(), phases: z.array(Phase) }),
);

export const Doing = named(
  "Doing",
  z.object({
    state: z.enum(["waiting", "thinking", "working", "asking", "stopped", "failed", "paused"]),
    tool: z.string().nullable(),
    why: z.string().nullable(),
    next: z.enum(["model", "tool"]).nullable(),
  }),
);
export const Summary = named(
  "Summary",
  z.object({
    id: z.string(), name: z.string(), engine: z.string(), mode: z.enum(["native", "embedded"]), pace: z.enum(["run", "step"]),
    doing: Doing, last: z.string(), asks: Call.nullable(), turns: z.number().int(), lacks: z.array(z.string()), used: Used,
    full: z.number().int().nullable(), phase: z.string().nullable(), held: z.number().int(), version: z.number().int(),
  }),
);
export const Growing = named("Growing", z.object({ words: z.string(), thought: z.string(), calls: z.array(z.string()) }));
export const Shown = named("Shown", z.object({ instance: Summary, run: Run, growing: Growing.nullable() }));

export const WantKind = z.enum(["model", "person", "tool", "nothing"]);
export const Moment = named(
  "Moment",
  z.object({
    seq: z.number().int(), at: z.string(), heard: Heard, before: WantKind, after: WantKind,
    turns_before: z.number().int(), turns_after: z.number().int(), phase: z.string().nullable(), ms: z.number().int(),
    trace_id: z.string(), span_id: z.string(),
  }),
);
export const MomentShown = named("MomentShown", z.object({ moment: Moment, run_before: Run, run_after: Run, asked: Prompt.nullable() }));

export const Trace = named("Trace", z.object({ trace_id: z.string(), name: z.string(), start: z.string(), ms: z.number(), spans: z.number().int(), failed: z.boolean() }));
export const Span = named(
  "Span",
  z.object({
    trace_id: z.string(), span_id: z.string(), parent_id: z.string().nullable(), name: z.string(), kind: z.enum(["server", "client", "internal"]),
    start: z.string(), ms: z.number(), failed: z.boolean(), attributes: z.record(z.string(), z.unknown()),
  }),
);
export const Problem = named("Problem", z.object({ error: z.string(), code: z.string() }));

// Request bodies and small answers (section 11).
export const Hello = named("Hello", z.object({ lane: z.string(), language: z.string(), framework: z.string(), protocol: z.number().int(), model: z.string().nullable(), address: z.string() }));
export const Start = named(
  "Start",
  z.object({ engine: z.string(), name: z.string().nullish(), words: z.string().nullish(), mode: z.enum(["native", "embedded"]).nullish(), pace: z.enum(["run", "step"]).nullish() }),
);
export const Words = named("Words", z.object({ words: z.string() }));
export const Answer = named("Answer", z.object({ call: z.string(), yes: z.boolean() }));
export const Pace = named("Pace", z.object({ pace: z.enum(["run", "step"]) }));
export const CameBack = named("CameBack", z.object({ call: z.string(), words: z.string(), failed: z.boolean(), files: z.record(z.string(), z.string()).nullish() }));
export const Done = named("Done", z.object({ done: z.string() }));
export const Files = named("Files", z.object({ files: z.record(z.string(), z.string()) }));

export type Used = z.infer<typeof Used>;
export type Call = z.infer<typeof Call>;
export type ModelTurn = z.infer<typeof ModelTurn>;
export type ToolTurn = z.infer<typeof ToolTurn>;
export type Turn = z.infer<typeof Turn>;
export type Heard = z.infer<typeof Heard>;
export type Run = z.infer<typeof Run>;
export type Message = z.infer<typeof Message>;
export type Card = z.infer<typeof Card>;
export type Prompt = z.infer<typeof Prompt>;
export type Phase = z.infer<typeof Phase>;
export type Server = z.infer<typeof Server>;
export type Engine = z.infer<typeof Engine>;
export type Doing = z.infer<typeof Doing>;
export type Summary = z.infer<typeof Summary>;
export type Growing = z.infer<typeof Growing>;
export type Shown = z.infer<typeof Shown>;
export type Moment = z.infer<typeof Moment>;
export type MomentShown = z.infer<typeof MomentShown>;
export type Trace = z.infer<typeof Trace>;
export type Span = z.infer<typeof Span>;
export type Mode = Summary["mode"];
export type Pace = z.infer<typeof Pace>["pace"];

// Want: what the run waits for. Only in code, never on the wire.
export type Want =
  | { kind: "model"; prompt: Prompt }
  | { kind: "person"; call: Call }
  | { kind: "tool"; call: Call }
  | { kind: "nothing" };

// `Refused` is what hear returns for words it cannot take: the run stays as it was.
export type Hearing = { ok: true; run: Run } | { ok: false; why: string };

// What the host knows about the model's endpoint file (section 10).
export type Api = "chat" | "messages" | "responses" | "command";
// `command` is the program line of a `command` endpoint, `address` and `model` the server of the others; the unused ones are "".
export type Endpoint = { api: Api; command: string; address: string; model: string; limit: number; limitKey: string; holds: number | null; key: string | null };
// A tool from shared/tools.json.
export type ToolDef = { name: string; about: string; takes: { name: string; about: string; required: boolean }[]; by_mode: Partial<Record<Mode, string>>; asks_in: Mode[] };
export type Shared = { engines: Engine[]; tools: ToolDef[]; askForNotes: string; readTheNotes: string };

// What a running MCP server listed (CONTRACT 17.4): all its tool names, and the cards of those the engine's file names.
export type Listed = { names: string[]; cards: Card[] };
// An engine with the cards this host can give it, and the endpoint it asks.
// `cards` are in the engine's order, goto-phase last; `lacks` are the engine's tools this host has not got.
// `listed` is filled by the host (mcp.ts) as servers are listed; want and hear only read it.
export type Agent = { engine: Engine; mode: Mode; cards: Card[]; lacks: string[]; listed: Record<string, Listed>; endpoint: Endpoint; askForNotes: string; readTheNotes: string };
