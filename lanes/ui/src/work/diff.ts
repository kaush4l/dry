import type { Run, Turn } from "../../contract.ts";

export type RunDiff = {
  newTurns: number[];
  changed: { index: number; fields: string[] }[];
  flags: string[];
};

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

/** Names of the fields that differ between two turns of the same index. */
function turnFields(a: Turn, b: Turn): string[] {
  if (a.kind !== b.kind) return ["kind"];
  const x = a as unknown as Record<string, unknown>;
  const y = b as unknown as Record<string, unknown>;
  return Object.keys({ ...x, ...y }).filter((k) => !same(x[k], y[k]));
}

/** What changed from `before` to `after`: new turns, changed turns, top-level flags. */
export function diffRuns(before: Run, after: Run): RunDiff {
  const newTurns: number[] = [];
  const changed: RunDiff["changed"] = [];
  after.turns.forEach((t, i) => {
    const old = before.turns[i];
    if (!old) { newTurns.push(i); return; }
    const fields = turnFields(old, t);
    if (fields.length > 0) changed.push({ index: i, fields });
  });
  const flags: string[] = [];
  if (before.stopped !== after.stopped) flags.push("stopped");
  if (before.shorten !== after.shorten) flags.push("shorten");
  if (before.engine !== after.engine) flags.push("engine");
  return { newTurns, changed, flags };
}
