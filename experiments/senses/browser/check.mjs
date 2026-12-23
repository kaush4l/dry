// check.mjs: presses every Try of the page in a headless Chrome of its own and says what came.
//
//   node check.mjs [folder for the pictures]      (after `sh build.sh`)
//
// Nothing of the person's is used: Chrome's own fake camera and microphone, a made-up place, a picture
// of this page's own tab, a paste made here, and stand-ins for the clipboard and the notices, which
// would otherwise reach the person's own. No packages: node speaks to Chrome over its debugging socket.
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";

const CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const HERE = new URL("./dist/", import.meta.url).pathname;
const pictures = process.argv[2];
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm" };
const problems = [];

const server = createServer((ask, answer) => {
  const path = new URL(ask.url, "http://x").pathname;
  const file = path === "/" ? "index.html" : path.slice(1);
  if (!TYPES[extname(file)] || file.includes("..")) return answer.writeHead(404).end();
  answer.writeHead(200, { "content-type": TYPES[extname(file)] }).end(readFileSync(HERE + file));
});
await new Promise((done) => server.listen(0, "127.0.0.1", done));
const page = `http://127.0.0.1:${server.address().port}/?silent`;

// Runs in the page before its own code: keeps every stream so a test can ask whether it was stopped,
// and stands in for what would reach the person.
const BEFORE = `
  window.opened = [];
  for (const name of ["getUserMedia", "getDisplayMedia"]) {
    const real = navigator.mediaDevices[name].bind(navigator.mediaDevices);
    navigator.mediaDevices[name] = async (wanted) => { const got = await real(wanted); opened.push(got); return got; };
  }
  window.copied = [];
  navigator.clipboard.writeText = async (words) => { copied.push(words); };
  window.noticed = [];
  window.Notification = class extends EventTarget {
    static permission = "default";
    static async requestPermission() { return (Notification.permission = "granted"); }
    constructor(title, options) { super(); noticed.push([title, options.body]); setTimeout(() => this.dispatchEvent(new Event("show")), 10); }
  };
`;

async function browser(flags, work) {
  const home = mkdtempSync(join(tmpdir(), "dry-senses-"));
  const chrome = spawn(CHROME, ["--headless=new", `--user-data-dir=${home}`, "--remote-debugging-port=0", "--no-first-run", "--mute-audio", ...flags, "about:blank"]);
  try {
    const address = await new Promise((done, failed) => {
      let said = "";
      chrome.stderr.on("data", (more) => { said += more; const at = said.match(/ws:\S+/); if (at) done(at[0]); });
      chrome.on("exit", () => failed(new Error("Chrome did not start: " + said)));
    });
    const socket = new WebSocket(address);
    await new Promise((done) => (socket.onopen = done));
    let count = 0;
    const waiting = new Map(), hearing = new Map();
    socket.onmessage = ({ data }) => {
      const said = JSON.parse(data);
      if (said.id) { const [done, failed] = waiting.get(said.id); waiting.delete(said.id); said.error ? failed(new Error(said.error.message)) : done(said.result); }
      else hearing.get(said.method)?.(said.params);
    };
    let session;
    const call = (method, params = {}) => new Promise((done, failed) => { waiting.set(++count, [done, failed]); socket.send(JSON.stringify({ id: count, method, params, sessionId: session })); });
    const { targetId } = await call("Target.createTarget", { url: "about:blank" });
    session = (await call("Target.attachToTarget", { targetId, flatten: true })).sessionId;
    const js = async (code) => {
      const { result, exceptionDetails } = await call("Runtime.evaluate", { expression: code, awaitPromise: true, returnByValue: true });
      if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
      return result.value;
    };
    const until = async (code, seconds = 15) => {
      for (const end = Date.now() + seconds * 1000; Date.now() < end; await new Promise((done) => setTimeout(done, 50))) if (await js(code)) return true;
      return false;
    };
    await call("Page.enable");
    await call("Page.addScriptToEvaluateOnNewDocument", { source: BEFORE });
    const at = (name) => `document.querySelector('[data-name="${name}"]')`;
    // A true press at the button's place, so the browser counts it as the person's.
    const press = async (name) => {
      const [x, y] = await js(`(() => { const b = ${at(name)}.querySelector("button"); b.scrollIntoView({block: "center"}); const r = b.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`);
      for (const type of ["mousePressed", "mouseReleased"]) await call("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 });
    };
    const came = async (name) => {
      await until(`${at(name)}.querySelector(".facts, p.refused")`);
      return js(`(() => { const g = ${at(name)}.querySelector(".got"); return { facts: g.querySelector(".facts")?.textContent, words: g.querySelector(".words")?.textContent, refused: g.querySelector(".refused")?.textContent, src: g.querySelector("[src]")?.src, state: ${at(name)}.querySelector("[data-state]").textContent }; })()`);
    };
    await work({ call, js, until, press, came, hear: (method, then) => hearing.set(method, then), open: async () => { await call("Page.navigate", { url: page }); await until(`document.body?.dataset.ready`); } });
  } finally {
    const gone = new Promise((done) => chrome.once("exit", done));
    chrome.kill();
    await gone;
    rmSync(home, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
  }
}

function check(name, is_right, got) {
  if (!is_right) problems.push(name);
  const { src, ...shown } = got ?? {};
  console.log(is_right ? "ok  " : "FAIL", name.padEnd(28), JSON.stringify(shown));
}

function keep(name, address) {
  if (pictures && address) writeFileSync(join(pictures, name), Buffer.from(address.split(",")[1], "base64"));
}

const allStopped = `opened.length > 0 && opened.every((stream) => stream.getTracks().every((track) => track.readyState === "ended")) && !document.querySelector("#on p")`;

await browser(["--use-fake-device-for-media-stream", "--use-fake-ui-for-media-stream"], async ({ call, js, until, press, came, hear, open }) => {
  // Only this one: `grantPermissions` would refuse every other.
  await call("Browser.setPermission", { origin: new URL(page).origin, permission: { name: "geolocation" }, setting: "granted" });
  await call("Emulation.setGeolocationOverride", { latitude: 48.8584, longitude: 2.2945, accuracy: 12 });
  await open();
  check("asks nothing when opened", await js("opened.length === 0"));
  for (const [name, file] of [["camera", "camera.png"], ["film", "film.webm"], ["microphone", "microphone.wav"]]) {
    await press(name);
    const isMarked = await until(`document.querySelector("#on p")`, 5);
    const got = await came(name);
    keep(file, got.src);
    check(name, got.src?.length > 1000 && got.facts, got);
    check(`${name}: shown, then stopped`, isMarked && (await js(allStopped)));
  }
  await call("Page.setInterceptFileChooserDialog", { enabled: true });
  const file = join(tmpdir(), "dry-senses-picked.txt");
  writeFileSync(file, "picked words");
  const chosen = new Promise((done) => hear("Page.fileChooserOpened", done));
  await press("file");
  await call("DOM.setFileInputFiles", { files: [file], backendNodeId: (await chosen).backendNodeId });
  let got = await came("file");
  rmSync(file);
  check("file", got.words === "picked words", got);
  await press("paste");
  await js(`(() => { const holds = new DataTransfer(); holds.setData("text/plain", "pasted words"); document.dispatchEvent(new ClipboardEvent("paste", { clipboardData: holds })); })()`);
  got = await came("paste");
  check("paste", got.words === "pasted words", got);
  await press("place");
  got = await came("place");
  check("place (made up)", got.words === "48.8584, 2.2945", got);
  await press("copy");
  got = await came("copy");
  check("copy (stand-in)", (await js("copied[0]")) === "Hello from dry", got);
  await press("notification");
  got = await came("notification");
  check("notification (stand-in)", (await js("noticed[0][1]")) === "Hello from dry" && got.state === "ready", got);
  await press("speech");
  got = await came("speech");
  check("speech (volume 0)", !!got.facts, got);
  if (pictures) keep("panel.png", "," + (await call("Page.captureScreenshot", { captureBeyondViewport: true })).data);
});

// The screen on its own: a real capture, of this page's own tab and nothing else.
await browser(["--auto-select-tab-capture-source-by-title=dry senses"], async ({ js, press, came, open }) => {
  await open();
  await press("screen");
  const got = await came("screen");
  keep("tab.png", got.src);
  check("screen (its own tab)", got.src?.length > 1000 && got.facts.includes("picked browser"), got);
  check("screen: stopped", await js(allStopped));
});

await browser(["--use-fake-device-for-media-stream"], async ({ call, press, came, open, js }) => {
  const origin = new URL(page).origin;
  for (const name of ["camera", "microphone", "geolocation"]) await call("Browser.setPermission", { origin, permission: { name }, setting: "denied" });
  await open();
  for (const name of ["camera", "microphone", "place"]) {
    await press(name);
    const got = await came(name);
    check(`${name}, refused`, got.refused && got.state.startsWith("refused"), got);
  }
  check("refused: nothing left open", await js(`opened.length === 0 && !document.querySelector("#on p")`));
});

server.close();
console.log(problems.length ? `${problems.length} wrong: ${problems.join(", ")}` : "all right");
process.exit(problems.length ? 1 : 0);
