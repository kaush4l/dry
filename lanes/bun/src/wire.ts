// What every model API module shares (CONTRACT section 16): the answer, the failure, and the parts of a Prompt each wire sends apart.
import type { Call, Growing, Message, Prompt, Used } from "./domain.ts";
import { tryOr } from "./text.ts";

/** What the model said, as the engine hears it (`replied`). `with` is still the model's own text or object. */
export type Reply = { words: string; thought: string; calls: Call[]; used: Used | null; firstPieceMs: number };

/** The model could not be asked or did not answer well; the words are what the person reads. */
export class ModelFailed extends Error {}

/** One API's way of putting an answer together, event by event, from the events of its stream. */
export type Reader = {
  /** Take one event of the stream. True when it brought something the person can watch (words, thought, a call's name). */
  add(event: Record<string, unknown>): boolean;
  /** The answer so far, for the page. */
  growing(): Growing;
  /** The finished answer. Throws `ModelFailed` when the stream did not end as the API ends one, or hit the answer limit. `doneSeen`: a `[DONE]` came. */
  reply(doneSeen: boolean): Omit<Reply, "firstPieceMs">;
};

/** How an API is reached: the path, its own headers, how the key goes, and the body. */
export type Wire = { path: string; headers: Record<string, string>; keyIn: "bearer" | "x-api-key"; body: Record<string, unknown> };

/** A tool turn that failed starts with this in the Prompt. */
export const FAILED = "Failed: ";

const LEAD = "Your artifacts now:\n\n";

/** The Prompt's messages without the artifacts (section 8 puts them at the end of the last user message), and the artifacts alone, "" when there are none. */
export function apart(prompt: Prompt): { messages: Message[]; artifacts: string } {
  const last = prompt.messages.at(-1);
  if (last?.role !== "user") return { messages: prompt.messages, artifacts: "" };
  if (last.content.startsWith(LEAD)) return { messages: prompt.messages.slice(0, -1), artifacts: last.content };
  const at = last.content.lastIndexOf(`\n\n${LEAD}`);
  if (at < 0) return { messages: prompt.messages, artifacts: "" };
  return { messages: [...prompt.messages.slice(0, -1), { ...last, content: last.content.slice(0, at) }], artifacts: last.content.slice(at + 2) };
}

/** Whether the API is made to call a tool: the phase wants a call and there is a card to call. */
export const mustCall = (prompt: Prompt) => prompt.must_call && prompt.tools.length > 0;

/** A text, or "" for anything else (a field that is not there, or not text). */
export const textOf = (value: unknown) => (typeof value === "string" ? value : "");

/** An object, or a record of nothing: what an API gets as a call's values. */
export const objectOrEmpty = (value: unknown): Record<string, unknown> => (value !== null && typeof value === "object" && !Array.isArray(value) ? (value as Record<string, unknown>) : {});

/** A whole number as the tokens said, else null. */
export const tokensOf = (value: unknown) => (Number.isInteger(value) ? (value as number) : null);

/** The sentence for an answer that hit the limit; `keys` are the API's, in backticks. */
export const cutOff = (keys: string) => new ModelFailed(`The model's answer was cut off: it passed the endpoint's answer limit. Raise ${keys} in the endpoint's file.`);
export const unfinished = () => new ModelFailed("The model's answer ended before it was finished.");

/** A call's values as the model gave them: null or blank → {}; JSON text → that JSON; other text stays text; an object stays. */
export function valuesOf(given: unknown): unknown {
  if (given === null || given === undefined) return {};
  if (typeof given !== "string") return given;
  return given.trim() === "" ? {} : tryOr(() => JSON.parse(given), given);
}
