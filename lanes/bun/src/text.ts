// Text helpers. JavaScript strings count UTF-16 units; the contract counts
// UTF-8 bytes (sizes, cuts) and code points (what a person reads). These
// functions are the one place that knows the difference.

/** What `work` gives, or `otherwise` when it throws: for a thing that may well not be there. */
export function tryOr<T>(work: () => T, otherwise: T): T {
  try {
    return work();
  } catch {
    return otherwise;
  }
}

/** A continuation byte is the middle of a character: 0b10xxxxxx. */
const isMiddleOfCharacter = (byte: number | undefined) => byte !== undefined && (byte & 0xc0) === 0x80;

/** The first `most` bytes, cut between two characters. */
export function firstBytes(text: string, most: number): string {
  const bytes = Buffer.from(text);
  let end = Math.min(most, bytes.length);
  while (end > 0 && isMiddleOfCharacter(bytes[end])) end--;
  return bytes.subarray(0, end).toString();
}

/** The last `most` bytes as text, leaving out a character cut in two at the start. */
export function lastBytes(bytes: Buffer, most: number): string {
  let start = Math.max(0, bytes.length - most);
  while (isMiddleOfCharacter(bytes[start])) start++;
  return bytes.subarray(start).toString();
}

/** The first `most` code points, no mark. */
export const firstPoints = (text: string, most: number) => Array.from(text).slice(0, most).join("");

/** The first `most` code points, with `…` as the last one when cut. */
export function shortened(text: string, most: number): string {
  return Array.from(text).length <= most ? text : `${firstPoints(text, most - 1)}…`;
}

/** Rust's `str::lines()`: a last line break does not start another line; `\r\n` is one break. */
export function linesOf(text: string): string[] {
  if (text === "") return [];
  const lines = text.split("\n").map((line) => (line.endsWith("\r") ? line.slice(0, -1) : line));
  if (text.endsWith("\n")) lines.pop();
  return lines;
}
