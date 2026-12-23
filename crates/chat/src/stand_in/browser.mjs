// browser.mjs: for the tests that ask the real model: shows a page with this Mac's Chrome, as the
// instance's preview does. One JSON line in, one out. Usage: node browser.mjs {a folder of its own}
//
//   {"url", "width"}         opens a page        ┐
//   {"press": {…}}           presses something   ├─► {"words", "failed", "picture"}
//   {"fill": {…}, "text"}    fills in a field    ┘   {…}: {"selector"} or {"words"}

import { spawn } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { createInterface } from "node:readline";

const CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const folder = process.argv[2];
const chrome = spawn(CHROME, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${folder}`, "--no-first-run", "about:blank"], { stdio: "ignore" });
process.on("exit", () => chrome.kill());

const pause = (ms) => new Promise((done) => setTimeout(done, ms));
const portFile = `${folder}/DevToolsActivePort`;
while (!existsSync(portFile)) await pause(50);
await pause(200);
const port = readFileSync(portFile, "utf8").split("\n")[0];
const page = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((target) => target.type === "page");
const socket = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((done) => (socket.onopen = done));

let sent = 0;
let errors = [];
const waiting = new Map();
const send = (method, params = {}) => new Promise((done) => {
  waiting.set(++sent, done);
  socket.send(JSON.stringify({ id: sent, method, params }));
});
socket.onmessage = ({ data }) => {
  const { id, result, method, params } = JSON.parse(data);
  if (id) waiting.get(id)?.(result);
  if (method === "Runtime.exceptionThrown") errors.push(params.exceptionDetails.exception?.description ?? params.exceptionDetails.text);
  if (method === "Runtime.consoleAPICalled" && params.type === "error") errors.push(params.args.map((arg) => arg.value ?? arg.description).join(" "));
  if (method === "Log.entryAdded" && params.entry.level === "error" && !params.entry.url?.endsWith("/favicon.ico")) errors.push(`${params.entry.text} ${params.entry.url ?? ""}`);
  // A dialog stops the page until it is answered.
  if (method === "Page.javascriptDialogOpening") send("Page.handleJavaScriptDialog", { accept: true });
};
const run = async (expression) => (await send("Runtime.evaluate", { expression, returnByValue: true }))?.result?.value;
for (const domain of ["Runtime", "Page", "Log"]) await send(`${domain}.enable`);

// In the page: the thing meant, by its selector, its own words, or its label's.
const find = `(on) => {
  if (on.selector) return document.querySelector(on.selector);
  const words = on.words.trim().toLowerCase();
  const said = (el) => [el.innerText, el.value, el.ariaLabel, el.placeholder, el.title, ...[...(el.labels ?? [])].map((label) => label.innerText)].filter(Boolean).map((text) => String(text).trim().toLowerCase());
  const all = [...document.querySelectorAll("button, a, input, select, textarea, label, summary, [role=button], [onclick]")];
  return all.find((el) => said(el).includes(words)) ?? all.find((el) => said(el).some((text) => text.includes(words)));
}`;
const outline = `[...document.querySelectorAll("button, a, input, select, textarea")].filter((el) => el.offsetParent).slice(0, 40).map((el) => el.tagName.toLowerCase() + (el.id ? "#" + el.id : "") + (el.type ? "[" + el.type + "]" : "") + " " + (el.innerText || el.ariaLabel || el.labels?.[0]?.innerText || el.placeholder || "").trim()).join("\\n")`;
const fillIn = (text) => `el.focus(); Object.getOwnPropertyDescriptor(Object.getPrototypeOf(el), "value").set.call(el, ${JSON.stringify(text)}); el.dispatchEvent(new Event("input", { bubbles: true })); el.dispatchEvent(new Event("change", { bubbles: true }));`;

async function opened({ url, width }) {
  errors = [];
  await send("Emulation.setDeviceMetricsOverride", { width, height: 800, deviceScaleFactor: 1, mobile: width < 600 });
  const { errorText } = await send("Page.navigate", { url });
  return errorText && `${url} does not open: ${errorText}`;
}

async function touched({ press, fill, text }) {
  const on = JSON.stringify(press ?? fill);
  const found = await run(`(() => { const el = (${find})(${on}); if (!el) return false; ${press ? "el.click();" : fillIn(text)} return true; })()`);
  return !found && `nothing on the page is ${on}. There is:\n${await run(outline)}`;
}

async function done(asked) {
  const problem = asked.url ? await opened(asked) : await touched(asked);
  if (problem) return { words: problem, failed: true };
  await pause(700);
  const { data } = await send("Page.captureScreenshot", { format: "png" });
  const words = [
    `${await run("location.href")} "${await run("document.title")}", ${await run("innerWidth")} px wide`,
    errors.length ? `Errors:\n${errors.join("\n")}` : "No errors.",
    await run("document.documentElement.scrollWidth > innerWidth ? 'It is wider than the screen: ' + document.documentElement.scrollWidth + ' px.' : 'Nothing is wider than the screen.'"),
    `Text:\n${((await run("document.body.innerText")) ?? "").slice(0, 4000)}`,
    `To press or fill in:\n${await run(outline)}`,
  ];
  return { words: words.join("\n"), failed: false, picture: `data:image/png;base64,${data}` };
}

for await (const line of createInterface({ input: process.stdin })) {
  console.log(JSON.stringify(await done(JSON.parse(line)).catch((problem) => ({ words: String(problem), failed: true }))));
}
process.exit(0);
