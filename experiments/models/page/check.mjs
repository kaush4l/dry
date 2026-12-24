// check.mjs: Whisper and Kokoro in a headless Chrome of its own, on one thread each, timed.
//
//   node page/check.mjs <folder of sounds.sh> <folder for what Kokoro says>      (after `sh page/build.sh`)
//
// The model's files come from ~/Library/Caches/dry-models (or DRY_MODELS), through a server of this program
// that only this computer can reach. No packages: node speaks to Chrome over its debugging socket.
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { createReadStream, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { extname, join } from "node:path";

const CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const HERE = new URL(".", import.meta.url).pathname;
const [sounds, saidTo] = process.argv.slice(2);
if (!sounds || !saidTo) throw new Error("node page/check.mjs <folder of sounds> <folder for what is said>");
mkdirSync(saidTo, { recursive: true });
const PLACES = { built: join(HERE, "built"), models: process.env.DRY_MODELS ?? join(homedir(), "Library/Caches/dry-models"), sound: sounds };
const TYPES = { ".js": "text/javascript", ".wasm": "application/wasm" };

// 32-bit samples as a wav file any player opens.
function wav(samples) {
  const file = Buffer.alloc(44 + samples.length * 2);
  file.write("RIFF"); file.writeUInt32LE(36 + samples.length * 2, 4); file.write("WAVEfmt ", 8);
  file.writeUInt32LE(16, 16); file.writeUInt16LE(1, 20); file.writeUInt16LE(1, 22); file.writeUInt32LE(24000, 24);
  file.writeUInt32LE(48000, 28); file.writeUInt16LE(2, 32); file.writeUInt16LE(16, 34); file.write("data", 36); file.writeUInt32LE(samples.length * 2, 40);
  samples.forEach((sample, n) => file.writeInt16LE(Math.trunc(Math.max(-1, Math.min(1, sample)) * 32767), 44 + n * 2));
  return file;
}

const server = createServer(async (ask, answer) => {
  const [, place, ...rest] = decodeURIComponent(new URL(ask.url, "http://x").pathname).split("/");
  if (ask.method === "POST" && place === "said" && /^[\w-]+$/.test(rest[0])) {
    const parts = [];
    for await (const part of ask) parts.push(part);
    const body = Buffer.concat(parts);
    writeFileSync(join(saidTo, `${rest[0]}.wav`), wav(new Float32Array(body.buffer.slice(body.byteOffset, body.byteOffset + body.length))));
    return answer.writeHead(204).end();
  }
  if (!place) return answer.writeHead(200, { "content-type": "text/html" }).end("<!doctype html><title>models</title>");
  const file = place === "worker.js" ? join(HERE, "worker.js") : PLACES[place] && !rest.includes("..") && join(PLACES[place], ...rest);
  if (!file || !existsSync(file)) return answer.writeHead(404).end();
  answer.writeHead(200, { "content-type": TYPES[extname(file)] ?? "application/octet-stream" });
  createReadStream(file).pipe(answer);
});
await new Promise((done) => server.listen(0, "127.0.0.1", done));

const home = mkdtempSync(join(tmpdir(), "dry-models-"));
const chrome = spawn(CHROME, ["--headless=new", `--user-data-dir=${home}`, "--remote-debugging-port=0", "--no-first-run", "--mute-audio", "about:blank"]);
let failed = 0;
try {
  const address = await new Promise((done, no) => {
    let said = "";
    chrome.stderr.on("data", (more) => { said += more; const at = said.match(/ws:\S+/); if (at) done(at[0]); });
    chrome.on("exit", () => no(new Error("Chrome did not start: " + said)));
  });
  const socket = new WebSocket(address);
  await new Promise((done) => (socket.onopen = done));
  let count = 0, session;
  const waiting = new Map();
  socket.onmessage = ({ data }) => {
    const said = JSON.parse(data);
    if (!said.id) return;
    const [done, no] = waiting.get(said.id);
    waiting.delete(said.id);
    said.error ? no(new Error(said.error.message)) : done(said.result);
  };
  const call = (method, params = {}) => new Promise((done, no) => { waiting.set(++count, [done, no]); socket.send(JSON.stringify({ id: count, method, params, sessionId: session })); });
  const { targetId } = await call("Target.createTarget", { url: `http://127.0.0.1:${server.address().port}/` });
  session = (await call("Target.attachToTarget", { targetId, flatten: true })).sessionId;
  const js = async (expression) => {
    const { result, exceptionDetails } = await call("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    return result.value;
  };
  while (!(await js("location.protocol === 'http:' && document.readyState === 'complete'"))) await new Promise((done) => setTimeout(done, 50));
  console.log(`${await js("navigator.userAgent.match(/Chrome\\S+/)[0]")}, threads allowed: ${await js("crossOriginIsolated")}`);
  // A worker of its own for each role, ended after it, as the app would.
  const work = (order) => js(`new Promise((done, no) => {
    const worker = new Worker("/worker.js", { type: "module" });
    worker.onmessage = ({ data }) => { worker.terminate(); done(data); };
    worker.onerror = (why) => no(new Error(why.message));
    worker.postMessage(${JSON.stringify(order)});
  })`);
  const lines = (name) => readFileSync(join(HERE, "../sentences", name), "utf8").trim().split("\n");
  const mb = (bytes) => Math.round(bytes / 1e6);

  for (const [language, voice] of [["en", "samantha"], ["es", "monica"]]) {
    const files = readdirSync(sounds).filter((name) => name.startsWith(`${language}-${voice}-`)).sort();
    const got = await work({ role: "hear", language, files });
    if (got.failed || !files.length) { failed++; console.log(`hear ${language}: ${got.failed ?? "no sound files"}`); continue; }
    console.log(`\nhear ${language}: loaded in ${Math.round(got.load)} ms, ${mb(got.memory)} MB at most`);
    for (const one of got.heard) console.log(`  ${one.seconds.toFixed(1)} s: picture and encoder ${Math.round(one.look)} ms, words ${Math.round(one.decode)} ms: ${one.words}`);
    writeFileSync(join(saidTo, `heard-in-page-${language}.txt`), got.heard.map((one) => one.words + "\n").join(""));
  }
  for (const language of ["en", "es"]) {
    const got = await work({ role: "say", language, lines: lines(`say-${language}.txt`) });
    if (got.failed) { failed++; console.log(`say ${language}: ${got.failed}`); continue; }
    console.log(`\nsay ${language}: loaded in ${Math.round(got.load)} ms, ${mb(got.memory)} MB at most`);
    for (const one of got.said) console.log(`  ${one.seconds.toFixed(2)} s of sound in ${(one.took / 1000).toFixed(2)} s, ${((one.seconds * 1000) / one.took).toFixed(2)} times as fast as speech: ${one.line}`);
  }
} finally {
  chrome.kill();
  server.close();
}
process.exit(failed ? 1 : 0);
