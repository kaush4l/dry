// A program that is the model, for `api: command` (CONTRACT.md section 16): what `claude -p` is
// to dry. It reads the whole prompt on its input, and writes its answer on its output.
//
//   sh -c "bun ../conformance/fake-command.ts"        (shared/models/mock-command.md)
//
// It answers the scripts of scripts.ts as the mock does, in words alone: a program has tools
// of its own, so a call a script makes is not made. It fails the way a program fails (an exit
// code and what it wrote as errors), and tells the mock what it was given and which process it
// is, so that a check can look.

import { KEY, replyFor } from "./mock-model";
import { fromCommandText } from "./wires";
import { basename } from "node:path";

const prompt = await Bun.stdin.text();
const reply = replyFor(fromCommandText(prompt));

// Tell the mock what was asked: the prompt as it came, and this process's number.
const MOCK = process.env["MOCK_URL"] ?? "http://127.0.0.1:8090";
await fetch(`${MOCK}/v1/command`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ prompt, pid: process.pid }) }).catch(() => {});

const words = (reply.words ?? "")
  .replaceAll("{key}", KEY)
  .replaceAll(/\{has:([A-Z_]+)\}/g, (_, name: string) => (process.env[name] ? "yes" : "no"))
  .replaceAll("{cwd}", basename(process.cwd()));

// As slow as the script is: a program writes nothing until it has the whole answer.
const pieces = (reply.words ?? "").match(/\S+\s*/g)?.length ?? 0;
if (reply.slow) await Bun.sleep(reply.slow * pieces);

if (reply.exit) {
  process.stderr.write(reply.stderr ?? "");
  process.exit(reply.exit);
}
// A program ends its answer with a line break, which is not part of the answer.
process.stdout.write(`${words}\n`);
