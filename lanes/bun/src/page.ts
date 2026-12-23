// The chat page. Bun.build bundles it once at start and the server hands the files out
// itself, because every response of this lane must carry the cross-origin isolation headers
// (the page runs a Linux kernel in the browser), which Bun's HTML routes cannot add.
import { basename, resolve } from "node:path";

/** The built files by URL path ("/" is the page). */
export async function buildPage(): Promise<Map<string, Blob>> {
  const built = await Bun.build({ entrypoints: [resolve(import.meta.dir, "../page/index.html")], target: "browser" });
  if (!built.success) throw new Error(`The chat page did not build: ${built.logs.join("\n")}`);
  const files = new Map<string, Blob>();
  for (const output of built.outputs) {
    const name = basename(output.path);
    files.set(`/${name}`, output);
    if (name.endsWith(".html")) files.set("/", output);
  }
  return files;
}
