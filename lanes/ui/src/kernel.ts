// The unkernel bridge: in embedded instances the lane waits, and this page
// does the tools run-command and list-files in a small Linux (the unkernel)
// that runs in the browser, then posts came-back.
//
//   events stream ─► items (embedded summaries) ─► useKernelBridge
//        working + run-command/list-files ─► doStep ─► /unkernel/tools.js run(...)
//        ─► client.cameBack(...)          status: idle / starting / running / failed

import { useEffect, useSyncExternalStore } from "react";
import { ApiError } from "../contract.ts";
import type { CameBack, Client, LaneRef, Run, Summary, ToolTurn } from "../contract.ts";

export type KernelStatus = { state: "idle" | "starting" | "running" | "failed"; text: string };
export type EmbeddedItem = { lane: LaneRef; client: Client; summary: Summary };

export function kernelId(laneName: string, instanceId: string): string {
  return `${laneName}-${instanceId}`;
}
export function waitingStep(run: Run): ToolTurn | null {
  for (const t of run.turns) if (t.kind === "tool" && t.came_back == null) return t;
  return null;
}
export function isKernelTool(name: string | null): boolean {
  return name === "run-command" || name === "list-files";
}

type Tools = { run: (id: string, files: string, name: string, given: string, signal?: AbortSignal) => Promise<string> };
type Locks = { request: (name: string, opts: { ifAvailable: boolean }, cb: (lock: unknown) => Promise<Outcome>) => Promise<Outcome> };
/** What one try came to: nothing to do, done (posted), or failed with a reason. */
export type Outcome = { kind: "skipped" } | { kind: "done" } | { kind: "failed"; reason: string };
export type Deps = { loadTools: () => Promise<Tools>; locks: Locks | null; seen: Set<string> };

const SKIPPED: Outcome = { kind: "skipped" };
const words = (e: unknown) => (e instanceof Error ? e.message : String(e));

async function stillWaiting(item: EmbeddedItem, callId: string): Promise<boolean> {
  const again = await item.client.open(item.summary.id);
  return waitingStep(again.run)?.call.id === callId;
}

/** Post came-back; a 409 means someone else did it, which is fine. */
async function post(item: EmbeddedItem, body: CameBack): Promise<Outcome> {
  try {
    await item.client.cameBack(item.summary.id, body);
  } catch (e) {
    if (e instanceof ApiError && e.status === 409) return SKIPPED;
    throw e;
  }
  return { kind: "done" };
}

/** Run the call in the kernel; the text posted back, or a failure reason. */
async function inKernel(deps: Deps, item: EmbeddedItem, call: ToolTurn["call"], signal: AbortSignal): Promise<CameBack | string> {
  const { lane, summary, client } = item;
  let tools: Tools;
  try {
    tools = await deps.loadTools();
  } catch (e) {
    return `The kernel could not start: ${words(e)}. This page may lack what the small Linux needs (a page with cross-origin isolation, and a browser with WebAssembly).`;
  }
  const files = await client.files(summary.id);
  let result: { words?: unknown; failed?: unknown; files?: { files?: Record<string, string> } };
  try {
    const text = await tools.run(kernelId(lane.name, summary.id), JSON.stringify(files.files), call.name, JSON.stringify(call.with ?? {}), signal);
    result = JSON.parse(text);
    if (!result || typeof result.words !== "string") throw new Error("the answer was not understood");
  } catch (e) {
    return `${call.name}: the kernel failed: ${words(e)}`;
  }
  return { call: call.id, words: result.words as string, failed: result.failed === true, files: result.files?.files ?? null };
}

/** Do the waiting step of one embedded item, once. Never throws. */
export async function doStep(deps: Deps, item: EmbeddedItem, signal: AbortSignal = new AbortController().signal): Promise<Outcome> {
  const { lane, summary, client } = item;
  let key = "";
  let posted = false;
  try {
    const step = waitingStep((await client.open(summary.id)).run);
    if (!step || !isKernelTool(step.call.name) || signal.aborted) return SKIPPED;
    const call = step.call;
    key = `${lane.name}/${summary.id}/${call.id}`;
    if (deps.seen.has(key)) return SKIPPED;
    deps.seen.add(key);
    const work = async (): Promise<Outcome> => {
      const made = await inKernel(deps, item, call, signal);
      if (signal.aborted || !(await stillWaiting(item, call.id))) return SKIPPED;
      const body: CameBack = typeof made === "string" ? { call: call.id, words: made, failed: true, files: null } : made;
      const out = await post(item, body);
      posted = out.kind === "done"; // only when it worked: a failed POST may be tried again
      return typeof made === "string" && out.kind === "done" ? { kind: "failed", reason: made } : out;
    };
    const out = deps.locks
      ? await deps.locks.request(`dry-kernel:${key}`, { ifAvailable: true }, (lock) => (lock ? work() : Promise.resolve(SKIPPED)))
      : await work();
    if (out.kind === "skipped" && !posted) deps.seen.delete(key); // nothing was done: may be tried again
    return out;
  } catch (e) {
    if (key && !posted) deps.seen.delete(key);
    if (signal.aborted) return SKIPPED;
    return { kind: "failed", reason: `The kernel step could not be finished: ${words(e)}` };
  }
}

// ---- the page's side: the job table, in module scope, and the statuses ----

let toolsPromise: Promise<Tools> | null = null;
function loadTools(): Promise<Tools> {
  if (!toolsPromise) {
    const url = "/unkernel/tools.js"; // a variable: the bundlers leave it alone
    toolsPromise = import(/* webpackIgnore: true */ /* @vite-ignore */ url).then((m) => m as Tools);
    toolsPromise.catch(() => { toolsPromise = null; }); // not kept: the next call tries again
  }
  return toolsPromise;
}
const pageLocks = (): Locks | null =>
  typeof navigator !== "undefined" && navigator.locks ? (navigator.locks as unknown as Locks) : null;

const deps: Deps = { loadTools, get locks() { return pageLocks(); }, seen: new Set() };
const jobs = new Map<string, AbortController>();
const booted = new Set<string>();
let latest: EmbeddedItem[] = [];
let statuses: Record<string, KernelStatus> = {};
const listeners = new Set<() => void>();

function setStatus(key: string, s: KernelStatus | null) {
  const next = { ...statuses };
  if (s) next[key] = s; else delete next[key];
  statuses = next;
  listeners.forEach((l) => l());
}

async function startJob(item: EmbeddedItem, key: string) {
  const ac = new AbortController();
  jobs.set(key, ac);
  const kid = kernelId(item.lane.name, item.summary.id);
  const before = statuses[key];
  const tool = item.summary.doing.tool ?? "the tool";
  setStatus(key, booted.has(kid)
    ? { state: "running", text: `Running ${tool} in the small Linux…` }
    : { state: "starting", text: "Starting the small Linux in this page…" });
  const out = await doStep(deps, item, ac.signal);
  if (jobs.get(key) === ac) jobs.delete(key);
  if (out.kind === "failed") setStatus(key, { state: "failed", text: `Failed: ${out.reason}` });
  else {
    if (out.kind === "done") booted.add(kid);
    setStatus(key, before?.state === "failed" && out.kind === "skipped" ? before : { state: "idle", text: "The small Linux is ready." });
  }
  if (out.kind === "done") sync(latest); // a new step may be waiting already
}

function sync(items: EmbeddedItem[]) {
  latest = items;
  const wanted = new Map<string, EmbeddedItem>();
  for (const it of items) {
    const d = it.summary.doing;
    if (it.summary.mode === "embedded" && d.state === "working" && isKernelTool(d.tool)) wanted.set(`${it.lane.name}/${it.summary.id}`, it);
  }
  for (const [key, ac] of jobs) if (!wanted.has(key)) ac.abort();
  for (const [key, it] of wanted) if (!jobs.has(key)) void startJob(it, key);
  const known = new Set(items.map((it) => `${it.lane.name}/${it.summary.id}`));
  for (const key of Object.keys(statuses)) if (!known.has(key)) setStatus(key, null);
}

const subscribe = (l: () => void) => { listeners.add(l); return () => { listeners.delete(l); }; };
const snapshot = () => statuses;

/** Watches the given embedded summaries and does the waiting steps; status by `${lane.name}/${summary.id}`. */
export function useKernelBridge(items: EmbeddedItem[]): Record<string, KernelStatus> {
  useEffect(() => { sync(items); }, [items]);
  return useSyncExternalStore(subscribe, snapshot, snapshot);
}
