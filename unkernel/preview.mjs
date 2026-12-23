// The preview: a web app that runs in an instance, shown in the page and
// looked at by the agent.
//
//   the app's server, in the instance (127.0.0.1:8000 there)
//        ▲ ask(port, request)                  one HTTP request, done by tools.js (vm.connect)
//        │
//   this file, in dry's page ── the app's HTML, with its styles, scripts and pictures put into it ──► the frame
//        ▲                                                                                             │
//        └── postMessage: "fetch /api/items", "go to /about", "an error: …" ◄─────────────────────────┘
//
// The app is not trusted. Its frame is `<iframe sandbox="allow-scripts …">`
// WITHOUT allow-same-origin, filled by `srcdoc`: the browser gives it an
// origin of its own that equals no other.
//
// | the app can | the app cannot |
// |---|---|
// | run its scripts, show itself inside its frame | read or change dry's page, or what dry keeps in this browser (localStorage, IndexedDB, files) |
// | ask the servers of its own instance, by this file | reach another tab, move dry's page to another address, use the camera, microphone or place |
// | fetch from the internet what any web page may (a CDN's script) | send the person's cookies of dry's site along |
// | say that a link to another site was pressed | open a window or a tab, or put up a dialog: dry shows the address, and its own button opens it |
//
// Why no service worker, the usual way: one never sees the requests of a
// frame with an origin of its own, so it would need allow-same-origin, and
// then the app could read all that dry keeps. So its files are put into its
// HTML here, and what it asks for later goes through messages. What that
// costs the app: `window.location` itself is this frame's (its scripts are
// given `dryLocation` in its place, below), no WebSocket, no worker from a
// file, no frame inside it, and its localStorage lasts as long as dry's page.

import { script } from "./names.mjs";

// The address the app's own files have inside the frame. No such host can
// exist (RFC 2606), so whatever was not put into the page reaches nobody.
const INSIDE = "https://preview.invalid";
const LOCAL = /^(localhost|127\.0\.0\.1|0\.0\.0\.0|\[::1\])$/;
const MOST_ERRORS = 50;
const MOST_TEXT = 4000;
const MOST_LINES = 150;
const MOST_REDIRECTS = 10;
// A longer address is not offered to the person: they could not read it.
const MOST_ADDRESS = 2000;
// A file larger than this is not put into the page.
const MOST_BYTES = 20 * 1024 * 1024;
// What an app may keep in its localStorage: what a browser gives a site.
const MOST_KEPT = 5e6;
// How long the server is given for a page or one file of it, the page to
// load, and the page to answer a question.
const STARTS = 30000;
const LOADS = 15000;
const ANSWERS = 8000;
// The app has settled when nothing was asked for this long.
const QUIET = 350;
const MOST_QUIET = 5000;
// The frame's size while no pane shows it; a phone's width.
const WIDTH = 1024;
const HEIGHT = 768;
const PHONE = 390;

const late = (milliseconds) => new Promise((done) => setTimeout(done, milliseconds));
const within = (promise, milliseconds, why) => Promise.race([promise, late(milliseconds).then(() => Promise.reject(new Error(why)))]);
const text = (bytes) => new TextDecoder().decode(bytes);
const ENDLESS = /^(multipart\/x-mixed-replace|text\/event-stream)/i;
const header = (answer, wanted) => answer.headers.find(([name]) => name.toLowerCase() === wanted)?.[1] ?? "";

// All of an answer's body, unless it is too large or `signal` ends the reading first.
async function whole({ body }, signal) {
  const [pieces, reader] = [[], body?.getReader()];
  let size = 0;
  const stop = () => reader?.cancel().catch(() => {}); // nobody reads it
  signal.addEventListener("abort", stop);
  try {
    while (reader) {
      const { value, done } = await reader.read();
      signal.throwIfAborted();
      if (done) break;
      size += value.length;
      if (size > MOST_BYTES) throw new Error("too large for the preview");
      pieces.push(value);
    }
  } catch (problem) {
    stop();
    throw problem.name === "TimeoutError" ? new Error(`not all of it came in ${STARTS / 1000} s`) : problem;
  } finally {
    signal.removeEventListener("abort", stop);
  }
  return new Uint8Array(await new Blob(pieces).arrayBuffer());
}

function base64(bytes) {
  let letters = "";
  for (let at = 0; at < bytes.length; at += 8192) letters += String.fromCharCode(...bytes.subarray(at, at + 8192));
  return btoa(letters);
}

const dataOf = (bytes, type) => `data:${type || "application/octet-stream"};base64,${base64(bytes)}`;
const codeOf = (code) => dataOf(new TextEncoder().encode(code), "text/javascript");
// (`<` as an escape: `</script>` in it would end the script it is written into.)
const json = (value) => JSON.stringify(value).replaceAll("<", "\\u003c");

// ── What a script is given ─────────────────────────────────────────────

// `from "./x.js"`, `import "./x.js"`, `import("./x.js")`.
const IMPORTS = /(\bfrom\s*|\bimport\s*\(\s*|\bimport\s*)(["'])((?:\.{0,2}\/|https?:\/\/)[^"'\n]+)\2/g;

// `String.replace` with a function that waits.
async function replaced(whole, pattern, by) {
  const found = [...whole.matchAll(pattern)];
  const parts = await Promise.all(found.map(by));
  let [out, at] = ["", 0];
  found.forEach((one, n) => {
    out += whole.slice(at, one.index) + parts[n];
    at = one.index + one[0].length;
  });
  return out + whole.slice(at);
}

// ── One page of the app ────────────────────────────────────────────────

// One page's HTML, with every file of the app's own that it names put into
// it. `read(url)` gives a file: { status, type, bytes }.
class Page {
  constructor(read, url, failed) {
    this.read = read;
    this.url = url; // http://localhost:8000/about
    this.base = url;
    this.failed = failed;
    this.files = new Map(); // address → Promise of what was read
    this.modules = {}; // the import map: address inside the frame → the module, as data
  }

  // The app's own address of `written`; null for one elsewhere (a CDN) or
  // of no file (data:, mailto:).
  own(written, base = this.base) {
    try {
      const url = new URL(written.trim(), base);
      if (url.origin === INSIDE) return new URL(url.pathname + url.search, this.url);
      return url.protocol === "http:" && LOCAL.test(url.hostname) ? url : null;
    } catch {
      return null;
    }
  }

  // `isMaybe`: it may never be asked for, so its absence is no error yet.
  file(url, isMaybe = false) {
    const key = url.href.replace(/#.*/, "");
    if (!this.files.has(key)) this.files.set(key, this.fetched(url, isMaybe));
    return this.files.get(key);
  }

  async fetched(url, isMaybe) {
    try {
      const file = await this.read(url);
      if (file.status >= 400 && isMaybe) return null;
      if (file.status >= 400) this.failed(`${url.pathname}: the server answered ${file.status}`);
      else return file;
    } catch (problem) {
      this.failed(`${url.pathname}: ${problem.message}`);
    }
    return null;
  }

  async data(written, base) {
    const url = this.own(written, base);
    const file = url && (await this.file(url));
    return file ? dataOf(file.bytes, file.type) : null;
  }

  // A style sheet with the files it names put in, its imports first.
  async css(sheet, base) {
    const whole = await replaced(sheet, /@import\s+(?:url\(\s*)?["']?([^"')\s;]+)["']?\s*\)?\s*([^;]*);/g, async ([all, path, media]) => {
      const url = this.own(path, base);
      const file = url && (await this.file(url));
      if (!file) return all;
      const inner = await this.css(text(file.bytes), url);
      return media.trim() ? `@media ${media} {\n${inner}\n}` : inner;
    });
    return replaced(whole, /url\(\s*(["']?)([^"')]+)\1\s*\)/g, async ([all, , path]) => {
      const data = path.startsWith("data:") ? null : await this.data(path, base);
      return data ? `url("${data}")` : all;
    });
  }

  // A module's text; what it imports is named by its address inside the
  // frame, and read in turn into the import map.
  async module(code, base) {
    const wanted = [];
    const out = script(code).replace(/\bimport\.meta\.url\b/g, json(INSIDE + base.pathname)).replace(IMPORTS, (all, before, quote, path) => {
      const url = this.own(path, base);
      if (!url) return all;
      wanted.push([url, before.includes("(")]);
      return `${before}${quote}${INSIDE}${url.pathname}${url.search}${quote}`;
    });
    // (`import(…)` may stand in a comment or a text, as in React's own warnings: a file that is
    // not there is told only when the page asks for it, by the page's own error.)
    for (const [url, isMaybe] of wanted) await this.addModule(url, isMaybe);
    return out;
  }

  async addModule(url, isMaybe) {
    const name = INSIDE + url.pathname + url.search;
    if (name in this.modules) return;
    this.modules[name] = codeOf(""); // named before it is read: two may import each other
    const file = await this.file(url, isMaybe);
    if (file) this.modules[name] = codeOf(await this.module(text(file.bytes), url));
    else delete this.modules[name];
  }

  async write(html, start) {
    // (A document made so runs no script and fetches nothing.)
    const page = new DOMParser().parseFromString(html, "text/html");
    this.base = new URL(page.querySelector("base[href]")?.getAttribute("href") ?? "", this.url);
    // Its own content policy would refuse what is put in here; a preload would ask preview.invalid.
    for (const gone of page.querySelectorAll('base, meta[http-equiv="Content-Security-Policy" i], link[rel~="preload"], link[rel~="modulepreload"], link[rel~="icon"]')) gone.remove();
    await this.styles(page);
    await this.pictures(page);
    const maps = [...page.querySelectorAll('script[type="importmap"]')];
    for (const one of page.querySelectorAll("script:not([type=importmap])")) await this.script(one);
    for (const one of page.querySelectorAll("*")) {
      for (const { name, value } of [...one.attributes]) if (name.startsWith("on")) one.setAttribute(name, script(value));
    }
    this.addMap(page, maps);
    const first = page.createElement("script");
    first.textContent = `(${inside})(${json(start)})`;
    const base = page.createElement("base");
    base.href = INSIDE + this.base.pathname;
    const quiet = page.createElement("meta");
    [quiet.name, quiet.content] = ["referrer", "no-referrer"];
    page.head.prepend(quiet, base, first);
    return `<!DOCTYPE html>\n${page.documentElement.outerHTML}`;
  }

  async styles(page) {
    const each = (what, act) => Promise.all([...page.querySelectorAll(what)].map(act));
    await each('link[rel~="stylesheet"][href]', async (link) => {
      const url = this.own(link.getAttribute("href"));
      const file = url && (await this.file(url));
      if (!file) return;
      const style = page.createElement("style");
      for (const { name, value } of link.attributes) if (!["href", "rel", "type", "integrity", "crossorigin"].includes(name)) style.setAttribute(name, value);
      style.textContent = await this.css(text(file.bytes), url);
      link.replaceWith(style);
    });
    await each("style", async (style) => (style.textContent = await this.css(style.textContent, this.base)));
    await each("[style*='url(']", async (one) => one.setAttribute("style", await this.css(one.getAttribute("style"), this.base)));
  }

  async pictures(page) {
    for (const what of ["src", "poster", "data"]) {
      const holders = ["img", "source", "video", "audio", "input", "embed", "object", "track"].map((name) => `${name}[${what}]`).join(", ");
      for (const one of page.querySelectorAll(holders)) {
        const data = await this.data(one.getAttribute(what));
        if (data) one.setAttribute(what, data);
      }
    }
    for (const one of page.querySelectorAll("[srcset]")) {
      const sizes = one.getAttribute("srcset").split(/,\s+/).map(async (part) => {
        const [path, ...size] = part.trim().split(/\s+/);
        return [(await this.data(path)) ?? path, ...size].join(" ");
      });
      one.setAttribute("srcset", (await Promise.all(sizes)).join(", "));
    }
  }

  async script(one) {
    const isModule = one.type === "module";
    if (!isModule && one.type && !/javascript|ecmascript/i.test(one.type)) return; // data, not code
    const written = one.getAttribute("src");
    const url = written && this.own(written);
    if (written && !url) return; // from elsewhere: the frame fetches it itself
    if (!url) {
      one.textContent = isModule ? await this.module(one.textContent, this.base) : script(one.textContent);
      return;
    }
    one.removeAttribute("integrity");
    if (isModule) {
      await this.addModule(url);
      one.removeAttribute("src");
      one.textContent = `import ${json(INSIDE + url.pathname + url.search)};`;
      return;
    }
    const file = await this.file(url);
    if (file) one.src = codeOf(script(text(file.bytes)));
  }

  // One import map: the modules read here, and what the app's own maps name.
  addMap(page, maps) {
    const map = { imports: { ...this.modules } };
    for (const one of maps) {
      one.remove();
      try {
        for (const [name, path] of Object.entries(JSON.parse(one.textContent).imports ?? {})) {
          const url = this.own(path);
          const mine = url && INSIDE + url.pathname + url.search;
          map.imports[name] = mine ? (this.modules[mine] ?? mine) : path;
        }
      } catch (problem) {
        this.failed(`the page's import map: ${problem.message}`);
      }
    }
    if (!Object.keys(map.imports).length) return;
    const written = page.createElement("script");
    written.type = "importmap";
    written.textContent = json(map);
    page.head.prepend(written);
  }
}

// ── The preview ────────────────────────────────────────────────────────

// The app's cookies, by the port of its server: { name → { value, hidden } }.
class Cookies {
  ports = new Map();

  of(port) {
    if (!this.ports.has(port)) this.ports.set(port, {});
    return this.ports.get(port);
  }

  keep(port, line, fromPage) {
    const [pair, ...rest] = String(line).slice(0, 4096).split(";");
    const at = pair.indexOf("=");
    if (at < 1) return;
    const name = pair.slice(0, at).trim();
    const said = rest.map((one) => one.trim().toLowerCase());
    const after = (start) => said.find((one) => one.startsWith(start))?.slice(start.length);
    const [age, until] = [after("max-age="), after("expires=")];
    const isOver = age !== undefined ? Number(age) <= 0 : until !== undefined && Date.parse(until) <= Date.now();
    if (isOver) delete this.of(port)[name];
    else this.of(port)[name] = { value: pair.slice(at + 1).trim(), hidden: !fromPage && said.includes("httponly") };
  }

  // As a request sends them; `shown`: only those a script may see.
  line(port, shown) {
    return Object.entries(this.of(port)).filter(([, one]) => !shown || !one.hidden).map(([name, one]) => `${name}=${one.value}`).join("; ");
  }
}

// One preview. `ask(port, { method, path, headers, body, cookies, signal })` does
// one request in the instance and gives { status, headers: [[name, value]],
// cookies: ["a=b; Path=/"], body: a stream or null }.
export function preview(ask) {
  const cookies = new Cookies();
  const stores = new Map(); // port → { local, session }: what the app keeps
  const waiting = new Map(); // a question's number → what takes its answer
  const carried = new Map(); // a request of the app's → what stops it
  const state = {
    port: null,
    path: "/",
    status: null,
    errors: [],
    width: WIDTH,
    height: HEIGHT,
    place: null, // where the person sees it: { left, top, width, height, phone }; null: nowhere
    pages: 0, // how many pages were asked for
    opening: Promise.resolve(), // done when the last one is shown
    link: null, // the address of another site whose link was pressed: the person may open it
    busy: 0, // requests of the app that are not answered yet
    last: 0, // when the last one was
  };
  let [box, frame, loaded, asked] = [null, null, () => {}, 0];
  let reading = new AbortController(); // ends what is still read for the page before

  const failed = (words) => {
    state.errors.push(String(words).slice(0, 500));
    if (state.errors.length > MOST_ERRORS) state.errors.shift();
  };
  const kept = (port) => {
    if (!stores.has(port)) stores.set(port, { local: {}, session: {} });
    return stores.get(port);
  };

  async function request(url, { method = "GET", headers = [], body, signal } = {}) {
    const port = Number(url.port || 80);
    const sent = headers.filter(([name]) => !/^(cookie|host|origin|referer|content-length)$/i.test(name));
    const answer = await ask(port, { method, path: url.pathname + url.search, headers: sent, body, cookies: cookies.line(port, false), signal });
    for (const line of answer.cookies) cookies.keep(port, line, false);
    return answer;
  }

  function endless(answer, type) {
    answer.body?.cancel().catch(() => {}); // nobody reads it
    return new Error(`the answer never ends (${type.split(";")[0]}), so the preview leaves it out`);
  }

  // One file of a page; `ends`: when another page is opened.
  async function read(url, ends) {
    const signal = AbortSignal.any([ends, AbortSignal.timeout(STARTS)]);
    const answer = await within(request(url, { signal }), STARTS, "the server gives no answer");
    const type = header(answer, "content-type");
    if (ENDLESS.test(type)) throw endless(answer, type);
    return { status: answer.status, type, bytes: await whole(answer, signal) };
  }

  // Ask for a page, going on where the server sends one on.
  async function followed(url, how) {
    for (let tried = 0; tried < MOST_REDIRECTS; tried++) {
      const answer = await request(url, how);
      const on = [301, 302, 303, 307, 308].includes(answer.status) && header(answer, "location");
      if (!on) return { url, answer };
      answer.body?.cancel().catch(() => {}); // nobody reads it
      const next = new URL(on, url);
      if (!LOCAL.test(next.hostname)) throw new Error(`the app sends on to another site, ${next.origin}: the preview stays in the instance`);
      if (answer.status < 307) how = { signal: how?.signal };
      url = next;
    }
    throw new Error(`${url.pathname} is sent on without end`);
  }

  // Whether an app's scripts run in a frame of this page: the frame has this page's own content
  // policy, and dry's server sends one that names its scripts (crates/server/src/static_files.rs).
  // Tried with one: the policy is not loosened for the app, since it guards the page's own secrets.
  function mayRun() {
    const probe = document.createElement("script");
    probe.textContent = "document.currentScript.dataset.ran = 1";
    document.head.append(probe);
    probe.remove();
    return "ran" in probe.dataset;
  }

  // Open a page of the app: ask for it, put its files into it, show it.
  function go(port, path, how) {
    const mine = ++state.pages;
    const from = new URL(path, `http://localhost:${port}/`);
    reading.abort();
    reading = new AbortController();
    const ends = reading.signal;
    Object.assign(state, { port: Number(from.port || 80), path: from.pathname + from.search, status: null, errors: [], link: null });
    const comes = async () => {
      const { url, answer } = await within(followed(from, { ...how, signal: ends }), STARTS, `the server on port ${state.port} gives no answer: it may be suspended, or busy`);
      const type = header(answer, "content-type");
      if (ENDLESS.test(type)) throw endless(answer, type);
      return { url, answer, type, bytes: await whole(answer, AbortSignal.any([ends, AbortSignal.timeout(STARTS)])) };
    };
    state.opening = (async () => {
      if (!mayRun()) throw new Error("the live preview does not work here: this page came from dry's own server, which lets no script but its own run. The app itself runs all the same; its page can be seen where dry is opened from its website");
      const came = await comes().catch((problem) => {
        if (mine === state.pages) throw problem;
      });
      if (mine !== state.pages) return; // another was asked for meanwhile
      const { url, answer, type, bytes } = came;
      Object.assign(state, { port: Number(url.port || 80), path: url.pathname + url.search, status: answer.status });
      if (answer.status >= 400) failed(`${state.path}: the server answered ${answer.status}`);
      const start = { address: url.href, inside: INSIDE, cookies: cookies.line(state.port, true), ...kept(state.port) };
      const written = await new Page((file) => read(file, ends), url, (words) => mine === state.pages && failed(words)).write(htmlOf(bytes, type), start);
      if (mine === state.pages) await show(written);
    })();
    return state.opening;
  }

  // The page's HTML; what is none, on a page of its own.
  function htmlOf(bytes, type) {
    if (/html/i.test(type) || (!type && /^\s*</.test(text(bytes.subarray(0, 200))))) return text(bytes);
    if (type.startsWith("image/")) return `<img src="${dataOf(bytes, type.split(";")[0])}">`;
    const words = document.createElement("pre");
    const isText = /^(text|application\/(json|xml|javascript))/.test(type);
    words.textContent = isText ? text(bytes.subarray(0, 1e6)) : `A file of ${bytes.length} bytes (${type || "of no said kind"}).`;
    return words.outerHTML;
  }

  // A new frame for each page: one filled again would add to the browser's
  // own Back, and what the page before still says would be taken for this one's.
  async function show(html) {
    if (!box) {
      box = document.createElement("div");
      box.className = "dry-preview";
      document.body.append(box);
    }
    const before = frame;
    frame = document.createElement("iframe");
    frame.setAttribute("sandbox", "allow-scripts allow-forms");
    frame.referrerPolicy = "no-referrer";
    frame.title = "Preview";
    for (const take of waiting.values()) take({ problem: "the app went to another page" });
    for (const stop of carried.values()) stop.abort();
    waiting.clear();
    // (The page before could still say so while this one was read.)
    Object.assign(state, { busy: 0, last: Date.now(), link: null });
    const isLoaded = new Promise((done) => (loaded = done));
    frame.srcdoc = html;
    box.append(frame);
    before?.remove();
    lay();
    await Promise.race([isLoaded, late(LOADS)]);
  }

  // Where the frame stands: on the pane when the person sees it, else
  // behind dry's canvas, where it still runs for the agent. (Outside the
  // window the browser would stop drawing it.)
  function lay() {
    if (!box) return;
    const { place, width, height } = state;
    const at = place ?? { left: 0, top: 0, width, height };
    const how = place ? "z-index:5" : "z-index:-1;opacity:0;pointer-events:none";
    box.style.cssText = `position:fixed;left:${at.left}px;top:${at.top}px;width:${at.width}px;height:${at.height}px;overflow:hidden;background:#fff;${how}`;
    if (!frame) return;
    const wide = place?.phone ? Math.min(PHONE, place.width) : at.width;
    frame.style.cssText = `border:0;background:#fff;display:block;margin:0 auto;height:100%;width:${wide}px`;
    frame.inert = !place; // not reached with the Tab key while it is not seen
  }

  // ── What the frame says ───────────────────────────────────────────

  const tell = (to, what) => to.contentWindow?.postMessage(what, "*");

  addEventListener("message", ({ source, data }) => {
    if (!frame || source !== frame.contentWindow || typeof data !== "object" || data === null) return;
    switch (data.what) {
      case "answer":
        waiting.get(data.number)?.(data);
        waiting.delete(data.number);
        break;
      case "loaded":
        loaded();
        break;
      case "error":
        failed(data.text);
        break;
      case "at":
        state.path = String(data.path).slice(0, 2000);
        break;
      case "cookie":
        cookies.keep(state.port, data.line, true);
        break;
      case "keep":
        if (["local", "session"].includes(data.which) && JSON.stringify(data.values).length < MOST_KEPT) kept(state.port)[data.which] = data.values;
        break;
      case "elsewhere":
        elsewhere(data.url);
        break;
      case "go":
        go(state.port, String(data.url), { method: data.method, headers: data.headers, body: data.body }).catch((problem) => failed(problem.message));
        break;
      case "fetch":
        carry(frame, data);
        break;
      case "stop":
        carried.get(data.number)?.abort();
        break;
    }
  });

  // The app says a link to another site was pressed. It may say so at any
  // time, so nothing is opened here: the address is kept for dry's own pane,
  // which shows all of it beside its button. Only while the person sees the
  // preview and is in it; and one that waits there is not changed under
  // their hand.
  function elsewhere(written) {
    if (!state.place || document.activeElement !== frame || state.link) return;
    const url = URL.canParse(written) ? new URL(written) : null;
    if (!["http:", "https:"].includes(url?.protocol)) return;
    // (`https://bank.com@evil.com/` goes to evil.com.)
    [url.username, url.password] = ["", ""];
    if (url.href.length <= MOST_ADDRESS) state.link = url.href;
  }

  // One request of the app's own scripts; its answer is passed on as it comes.
  async function carry(to, { number, url, method, headers, body }) {
    const stop = new AbortController();
    carried.set(number, stop);
    state.busy++;
    const done = () => {
      if (to === frame && state.busy > 0) state.busy--;
      state.last = Date.now();
    };
    let isDone = false;
    try {
      const { answer } = await followed(new URL(url), { method, headers, body, signal: stop.signal });
      if (answer.status >= 400) failed(`${method} ${new URL(url).pathname}: the server answered ${answer.status}`);
      tell(to, { what: "head", number, status: answer.status, headers: answer.headers });
      if (header(answer, "content-type").includes("event-stream")) {
        isDone = true; // it never ends: nothing waits for it
        done();
      }
      for (const reader = answer.body?.getReader(); reader; ) {
        const { value, done: isOver } = await reader.read();
        if (isOver) break;
        tell(to, { what: "piece", number, bytes: value });
      }
      tell(to, { what: "end", number });
    } catch (problem) {
      if (!stop.signal.aborted) failed(`${method} ${url}: ${problem.message}`);
      tell(to, { what: "end", number, problem: String(problem.message) });
    }
    carried.delete(number);
    if (!isDone) done();
  }

  // Ask the frame, and wait for its answer.
  async function inFrame(does, given = {}) {
    if (!frame) throw new Error("no page is open in the preview");
    const number = ++asked;
    const answer = new Promise((take) => waiting.set(number, take));
    tell(frame, { what: "do", number, does, given });
    const came = await within(answer, ANSWERS, "the app does not answer: one of its scripts may run without end");
    if (came.problem) throw new Error(String(came.problem).slice(0, 500));
    return came.value ?? {};
  }

  // Wait until the app asks for nothing more.
  async function settled() {
    const from = Date.now();
    await late(60);
    while (Date.now() - from < MOST_QUIET && (state.busy > 0 || Date.now() - state.last < QUIET)) await late(50);
  }

  // What the agent is told of the page that is open now. With a width, it
  // is that wide for as long as it is looked at.
  async function seen({ picture = true, width } = {}) {
    await settled();
    if (width) state.width = Math.min(Math.max(Math.round(Number(width)) || WIDTH, 200), 2000);
    const place = state.place;
    if (width) state.place = null;
    lay();
    await late(80); // for the app to follow its new width
    try {
      const look = await inFrame("look", { text: MOST_TEXT, lines: MOST_LINES });
      const drawn = picture ? await pictured() : { picture: null, picture_problem: null };
      return {
        port: state.port,
        path: state.path,
        status: state.status,
        title: String(look.title ?? "").slice(0, 200),
        text: String(look.text ?? "").slice(0, MOST_TEXT),
        cut: Boolean(look.cut),
        errors: [...state.errors],
        outline: Array.from(look.outline ?? [], (line) => String(line).slice(0, 300)).slice(0, MOST_LINES),
        width: Number(look.width) || 0,
        height: Number(look.height) || 0,
        ...drawn,
      };
    } finally {
      // (Where the pane is now, when it was moved or hidden meanwhile.)
      if (width && place && !state.place && !state.hidden) state.place = place;
      lay();
    }
  }

  async function pictured() {
    try {
      const { picture } = await inFrame("picture", { width: frame.clientWidth });
      // (The app could answer anything: only a picture is passed on.)
      if (/^data:image\/png;base64,[A-Za-z0-9+/=]+$/.test(picture)) return { picture, picture_problem: null };
      return { picture: null, picture_problem: "the browser gave no picture" };
    } catch (problem) {
      return { picture: null, picture_problem: `no picture could be made: ${problem.message}` };
    }
  }

  return {
    state,
    go,
    seen,
    // Press or fill something, and wait for what follows from it, a new page included.
    async act(does, given) {
      const came = await inFrame(does, given);
      await late(150);
      await state.opening.catch((problem) => failed(problem.message));
      return String(came.said ?? "");
    },
    // The person's pane is here now; null: it is not shown.
    lay(place) {
      state.hidden = !place;
      state.place = place;
      lay();
    },
    close() {
      state.pages++;
      reading.abort();
      box?.remove();
      [box, frame] = [null, null];
      Object.assign(state, { port: null, path: "/", status: null, errors: [], link: null });
    },
  };
}

// ── Inside the frame ───────────────────────────────────────────────────

// Runs in the frame before any script of the app: it is written into the
// page as text, so it uses nothing from outside itself.
function inside(start) {
  const dry = window.parent;
  const say = (what) => dry.postMessage(what, "*");
  const here = new URL(start.address);
  const INSIDE = start.inside;
  const LOCAL = /^(localhost|127\.0\.0\.1|0\.0\.0\.0|\[::1\])$/;

  // The app's own address of `written`, or null for one elsewhere.
  const own = (written) => {
    try {
      const url = new URL(String(written), document.baseURI);
      if (url.origin === INSIDE) return new URL(url.pathname + url.search + url.hash, here);
      return url.protocol === "http:" && LOCAL.test(url.hostname) ? url : null;
    } catch {
      return null;
    }
  };

  // ── Errors ──
  const fetching = new Set(); // elements whose file is on its way (below)
  const text = (one) => {
    if (one instanceof Error) return (one.stack?.includes(one.message) ? one.stack : `${one.name}: ${one.message}`).replace(/data:[^\s)]{60,}/g, "script");
    try {
      return typeof one === "object" ? JSON.stringify(one) : String(one);
    } catch {
      return String(one);
    }
  };
  const wrong = (...parts) => say({ what: "error", text: parts.map(text).join(" ").slice(0, 500) });
  const loud = console.error.bind(console);
  console.error = (...parts) => {
    wrong(...parts);
    loud(...parts);
  };
  addEventListener("error", (event) => {
    if (!(event.target instanceof Element)) return wrong(event.error ?? event.message);
    if (fetching.has(event.target)) return event.stopImmediatePropagation();
    const from = event.target.src || event.target.href || "";
    wrong(`<${event.target.localName}> did not load${from.startsWith("data:") ? "" : `: ${from}`}`);
  }, true);
  addEventListener("unhandledrejection", (event) => wrong("not handled:", event.reason));

  // ── Where the app is: location and history ──
  const past = [{ state: null, url: here.href }];
  let at = 0;
  const tellPath = () => say({ what: "at", path: here.pathname + here.search + here.hash });
  const moved = (url, state, isSame) => {
    if (!isSame) past.splice(++at, past.length);
    past[at] = { state, url: url.href };
    here.href = url.href;
    tellPath();
  };
  const go = (url) => {
    const next = own(url);
    if (!next) return say({ what: "elsewhere", url: new URL(url, document.baseURI).href });
    const isHere = next.pathname + next.search === here.pathname + here.search;
    if (!next.hash || !isHere) return say({ what: "go", url: next.href });
    const before = here.href;
    moved(next, null, false);
    document.getElementById(decodeURIComponent(next.hash.slice(1)))?.scrollIntoView();
    dispatchEvent(new HashChangeEvent("hashchange", { oldURL: before, newURL: next.href }));
  };
  const place = { assign: go, replace: go, reload: () => say({ what: "go", url: here.href.replace(/#.*/, "") }), toString: () => here.href };
  for (const name of ["href", "pathname", "search", "hash"]) {
    Object.defineProperty(place, name, {
      get: () => here[name],
      set: (value) => {
        if (name === "href") return go(value);
        const next = new URL(here.href);
        next[name] = value;
        go(next.href);
      },
    });
  }
  for (const name of ["host", "hostname", "origin", "port", "protocol"]) Object.defineProperty(place, name, { get: () => here[name] });
  Object.defineProperty(window, "dryLocation", { get: () => place, set: go });
  const step = (by) => {
    if (!past[at + by]) return;
    at += by;
    here.href = past[at].url;
    tellPath();
    dispatchEvent(new PopStateEvent("popstate", { state: past[at].state }));
  };
  Object.assign(History.prototype, {
    pushState: (state, _, url) => moved(own(url ?? here.href) ?? here, state, false),
    replaceState: (state, _, url) => moved(own(url ?? here.href) ?? here, state, true),
    back: () => step(-1),
    forward: () => step(1),
    go: (by) => (by ? step(by) : place.reload()),
  });
  Object.defineProperty(History.prototype, "state", { get: () => past[at].state });
  Object.defineProperty(History.prototype, "length", { get: () => past.length });

  // ── What the app keeps ──
  // (An origin of its own has no localStorage and no cookies: dry's page holds them.)
  const storage = (which) => {
    const values = { ...start[which] };
    const changed = () => say({ what: "keep", which, values });
    const does = {
      getItem: (name) => values[String(name)] ?? null,
      setItem: (name, value) => {
        values[String(name)] = String(value);
        changed();
      },
      removeItem: (name) => {
        delete values[String(name)];
        changed();
      },
      clear: () => {
        for (const name of Object.keys(values)) delete values[name];
        changed();
      },
      key: (n) => Object.keys(values)[n] ?? null,
    };
    // (`Proxy`: `localStorage.name` and `localStorage["name"] = …` work as the real one's do.)
    return new Proxy({}, {
      get: (_, name) => (name === "length" ? Object.keys(values).length : does[name] ?? values[name]),
      set: (_, name, value) => (does.setItem(name, value), true),
      deleteProperty: (_, name) => (does.removeItem(name), true),
      ownKeys: () => Object.keys(values),
      has: (_, name) => name in values,
      getOwnPropertyDescriptor: (_, name) => (name in values ? { value: values[name], enumerable: true, configurable: true, writable: true } : undefined),
    });
  };
  const [local, session] = [storage("local"), storage("session")];
  Object.defineProperty(window, "localStorage", { get: () => local });
  Object.defineProperty(window, "sessionStorage", { get: () => session });
  let cookies = start.cookies;
  Object.defineProperty(document, "cookie", {
    get: () => cookies,
    set: (line) => {
      const pair = String(line).split(";")[0].trim();
      const others = cookies.split("; ").filter((one) => one && one.split("=")[0] !== pair.split("=")[0]);
      const isOver = /max-age=(0|-)|expires=thu, 01 jan 1970/i.test(line);
      cookies = (isOver ? others : [...others, pair]).join("; ");
      say({ what: "cookie", line: String(line) });
    },
  });

  // ── Requests ──
  const waiting = new Map(); // a request's number → what takes its head, its pieces and its end
  let asked = 0;
  const web = window.fetch.bind(window);
  window.fetch = async (input, init) => {
    const url = own(input instanceof Request ? input.url : input);
    if (!url) return web(input, init);
    const request = input instanceof Request ? new Request(input, init) : new Request(INSIDE + url.pathname + url.search, init);
    if (request.signal.aborted) throw request.signal.reason;
    const body = ["GET", "HEAD"].includes(request.method) ? undefined : await request.arrayBuffer();
    const number = ++asked;
    return new Promise((done, refuse) => {
      let pieces;
      const stream = new ReadableStream({ start: (to) => (pieces = to), cancel: () => (waiting.delete(number), say({ what: "stop", number })) });
      const fail = (problem) => {
        waiting.delete(number);
        refuse(problem);
        try {
          pieces.error(problem);
        } catch { /* it had ended */ }
      };
      request.signal.addEventListener("abort", () => {
        say({ what: "stop", number });
        fail(request.signal.reason);
      });
      waiting.set(number, (came) => {
        if (came.what === "piece") return pieces.enqueue(came.bytes);
        if (came.what === "end") {
          if (came.problem) return fail(new TypeError(`Failed to fetch: ${came.problem}`));
          waiting.delete(number);
          return pieces.close();
        }
        const hasNone = [204, 205, 304].includes(came.status);
        const answer = new Response(hasNone ? null : stream, { status: came.status, headers: came.headers });
        Object.defineProperty(answer, "url", { value: url.href });
        done(answer);
      });
      say({ what: "fetch", number, url: url.href, method: request.method, headers: [...request.headers], body });
    });
  };

  // The older way to ask, over the same fetch.
  window.XMLHttpRequest = class XMLHttpRequest extends EventTarget {
    static UNSENT = 0;
    static OPENED = 1;
    static HEADERS_RECEIVED = 2;
    static LOADING = 3;
    static DONE = 4;
    readyState = 0;
    status = 0;
    statusText = "";
    responseType = "";
    response = null;
    responseText = "";
    responseURL = "";
    timeout = 0;
    withCredentials = false;
    upload = new EventTarget();
    #how = ["GET", ""];
    #headers = [];
    #answer = null;
    #stop = new AbortController();
    open(method, url) {
      this.#how = [method, url];
      this.#now(1);
    }
    setRequestHeader(name, value) {
      this.#headers.push([name, value]);
    }
    getResponseHeader(name) {
      return this.#answer?.headers.get(name) ?? null;
    }
    getAllResponseHeaders() {
      return [...(this.#answer?.headers ?? [])].map(([name, value]) => `${name}: ${value}\r\n`).join("");
    }
    overrideMimeType() {}
    abort() {
      this.#stop.abort();
      this.#tell("abort");
      this.#tell("loadend");
    }
    #tell(name) {
      const event = new ProgressEvent(name);
      this[`on${name}`]?.(event);
      this.dispatchEvent(event);
    }
    #now(state) {
      this.readyState = state;
      this.#tell("readystatechange");
    }
    async send(body) {
      const [method, url] = this.#how;
      try {
        const answer = await window.fetch(url, { method, headers: this.#headers, body: body ?? undefined, signal: this.#stop.signal });
        this.#answer = answer;
        [this.status, this.statusText, this.responseURL] = [answer.status, answer.statusText, answer.url];
        this.#now(2);
        await this.#read(answer);
        this.#now(4);
        this.#tell("load");
      } catch {
        if (this.#stop.signal.aborted) return;
        this.#now(4);
        this.#tell("error");
      }
      this.#tell("loadend");
    }
    async #read(answer) {
      if (this.responseType === "arraybuffer") this.response = await answer.arrayBuffer();
      else if (this.responseType === "blob") this.response = await answer.blob();
      else {
        const words = await answer.text();
        [this.response, this.responseText] = [words, words];
        if (this.responseType !== "json") return;
        try {
          this.response = JSON.parse(words);
        } catch {
          this.response = null;
        }
      }
    }
  };

  const WebEvents = window.EventSource;
  window.EventSource = class EventSource extends EventTarget {
    static CONNECTING = 0;
    static OPEN = 1;
    static CLOSED = 2;
    readyState = 0;
    #stop = new AbortController();
    constructor(url, how) {
      super();
      if (!own(url)) return new WebEvents(url, how);
      this.url = own(url).href;
      this.#listen();
    }
    #tell(event) {
      this[`on${event.type}`]?.(event);
      this.dispatchEvent(event);
    }
    #heard(part) {
      const field = (name) => part.split(/\r?\n/).filter((line) => line.startsWith(`${name}:`)).map((line) => line.slice(name.length + 1).replace(/^ /, ""));
      if (field("data").length) this.#tell(new MessageEvent(field("event")[0] || "message", { data: field("data").join("\n"), lastEventId: field("id")[0] ?? "" }));
    }
    async #listen() {
      while (this.readyState !== 2) {
        try {
          const answer = await window.fetch(this.url, { headers: { accept: "text/event-stream" }, signal: this.#stop.signal });
          this.readyState = 1;
          this.#tell(new Event("open"));
          let rest = "";
          for (const reader = answer.body.pipeThrough(new TextDecoderStream()).getReader(); ; ) {
            const { value, done } = await reader.read();
            if (done) break;
            const parts = (rest + value).split(/\r?\n\r?\n/);
            rest = parts.pop();
            parts.forEach((part) => this.#heard(part));
          }
        } catch { /* told below, and tried again, as a browser does */ }
        if (this.readyState === 2) return;
        this.readyState = 0;
        this.#tell(new Event("error"));
        await new Promise((done) => setTimeout(done, 3000));
      }
    }
    close() {
      this.readyState = 2;
      this.#stop.abort();
    }
  };
  // A socket to the app's own server is not carried. One a development
  // server reloads the page with (Vite's, Bun's) never opens and says
  // nothing, so the page goes on without it; any other fails as one does
  // when nobody answers.
  const WebSocketThere = window.WebSocket;
  window.WebSocket = class WebSocket extends EventTarget {
    static CONNECTING = 0;
    static OPEN = 1;
    static CLOSING = 2;
    static CLOSED = 3;
    readyState = 0;
    bufferedAmount = 0;
    binaryType = "blob";
    constructor(url, kinds) {
      super();
      const to = new URL(url, document.baseURI);
      if (!LOCAL.test(to.hostname) && to.hostname !== new URL(INSIDE).hostname) return new WebSocketThere(url, kinds);
      this.url = to.href;
      if (/^vite-/.test([kinds].flat()[0] ?? "") || /hmr/i.test(to.pathname)) return;
      wrong(`a WebSocket to the app's own server (${to.pathname}) is not carried in the preview`);
      setTimeout(() => {
        this.readyState = 3;
        for (const event of [new Event("error"), new CloseEvent("close", { code: 1006 })]) {
          this[`on${event.type}`]?.(event);
          this.dispatchEvent(event);
        }
      });
    }
    send() {
      if (this.readyState === 0) throw new DOMException("the socket is not open", "InvalidStateError");
    }
    close() {
      this.readyState = 3;
    }
  };

  // ── Files a script names later ──
  // The browser would ask preview.invalid for them, which is nobody: they
  // are asked for here, and put in when they come.
  const isOwn = (written) => typeof written === "string" && !/^(data|blob):/.test(written) && own(written);
  const put = async (one, written, set) => {
    fetching.add(one);
    try {
      const answer = await window.fetch(own(written).href);
      const isEndless = /^multipart\/x-mixed-replace/i.test(answer.headers.get("content-type")); // a camera's pictures
      if (isEndless) answer.body.cancel();
      if (!answer.ok || isEndless) throw new Error(String(answer.status));
      const [blob, reader] = [await answer.blob(), new FileReader()];
      const data = await new Promise((done) => {
        reader.onload = () => done(reader.result);
        reader.readAsDataURL(blob);
      });
      fetching.delete(one);
      set(data);
    } catch {
      fetching.delete(one);
      one.dispatchEvent(new Event("error"));
    }
  };
  for (const kind of [HTMLImageElement, HTMLScriptElement, HTMLMediaElement]) {
    const real = Object.getOwnPropertyDescriptor(kind.prototype, "src");
    Object.defineProperty(kind.prototype, "src", {
      ...real,
      set(written) {
        if (isOwn(String(written))) put(this, String(written), (data) => real.set.call(this, data));
        else real.set.call(this, written);
      },
    });
    const setAttribute = kind.prototype.setAttribute;
    kind.prototype.setAttribute = function (name, value) {
      if (name.toLowerCase() === "src" && isOwn(String(value))) this.src = value;
      else setAttribute.call(this, name, value);
    };
  }
  const NAMES_ONE = "img[src], source[src], video[src], audio[src], link[rel=stylesheet][href]";
  const added = (one) => {
    if (one.localName !== "link") {
      const written = one.getAttribute("src");
      if (isOwn(written)) put(one, written, (data) => one.setAttribute("src", data));
      return;
    }
    if (!isOwn(one.getAttribute("href"))) return;
    fetching.add(one);
    window.fetch(own(one.getAttribute("href")).href).then((answer) => answer.text()).then((css) => {
      const style = document.createElement("style");
      style.textContent = css;
      one.after(style);
      fetching.delete(one);
      one.dispatchEvent(new Event("load"));
    });
  };
  new MutationObserver((changes) => {
    for (const node of changes.flatMap((change) => [...change.addedNodes])) {
      if (node.nodeType !== Node.ELEMENT_NODE) continue;
      if (node.matches(NAMES_ONE)) added(node);
      node.querySelectorAll(NAMES_ONE).forEach(added);
    }
  }).observe(document, { childList: true, subtree: true });

  // ── Links, forms and dialogs ──
  addEventListener("click", (event) => {
    const link = event.composedPath().find((one) => one instanceof Element && one.matches("a[href], area[href]"));
    if (!link || event.defaultPrevented) return;
    const written = link.getAttribute("href");
    if (/^\s*javascript:/i.test(written)) return;
    event.preventDefault();
    if (link.hasAttribute("download")) return wrong(`${written}: the preview downloads no file`);
    go(written.startsWith("#") ? here.href.replace(/#.*/, "") + written : link.href);
  });
  const send = async (form, button) => {
    const of = (name) => button?.getAttribute(`form${name}`) || form.getAttribute(name);
    const fields = new FormData(form, button);
    const method = (of("method") || "get").toUpperCase();
    if (method === "DIALOG") return form.closest("dialog")?.close(button?.value);
    const url = own(of("action") || here.href);
    if (!url) return wrong("the preview sends no form to another site");
    const simple = () => new URLSearchParams([...fields].map(([name, value]) => [name, String(value.name ?? value)]));
    if (method === "GET") {
      url.search = simple();
      return say({ what: "go", url: url.href });
    }
    const request = new Request(INSIDE, { method, body: of("enctype") === "multipart/form-data" ? fields : simple() });
    say({ what: "go", url: url.href, method, headers: [["content-type", request.headers.get("content-type")]], body: await request.arrayBuffer() });
  };
  addEventListener("submit", (event) => {
    if (event.defaultPrevented) return;
    event.preventDefault();
    send(event.target, event.submitter);
  });
  HTMLFormElement.prototype.submit = function () {
    send(this);
  };
  window.open = (url) => {
    if (url) go(url);
    return null;
  };
  // No dialog of the browser's comes up from here (the frame's sandbox): it
  // would stand over dry, and nobody may be looking. Each is answered at once,
  // as by a person who agrees, and told with the errors.
  window.alert = (words) => wrong(`alert: ${words}`);
  window.confirm = (words) => {
    wrong(`confirm, answered yes: ${words}`);
    return true;
  };
  window.prompt = (words, value) => {
    wrong(`prompt, answered ${JSON.stringify(value ?? "")}: ${words}`);
    return value ?? "";
  };
  window.print = () => wrong("the preview prints nothing");

  // ── What the agent asks ──
  const CAN = "a[href], button, input:not([type=hidden]), select, textarea, summary, label, [role=button], [role=link], [role=tab], [onclick], [contenteditable=true]";
  const isVisible = (one) => {
    const { width, height } = one.getBoundingClientRect();
    const { visibility, opacity } = getComputedStyle(one);
    return width > 0 && height > 0 && visibility !== "hidden" && Number(opacity) > 0;
  };
  const wordsOf = (one) => (one.innerText ?? one.textContent ?? "").replace(/\s+/g, " ").trim();
  const isAlone = (named) => document.querySelectorAll(named).length === 1;
  // The shortest name that finds this element again.
  const selector = (one) => {
    const [id, name] = [one.id && `#${CSS.escape(one.id)}`, one.getAttribute("name")];
    if (id && isAlone(id)) return id;
    const named = name && `${one.localName}[name="${CSS.escape(name)}"]`;
    if (named && isAlone(named)) return named;
    const above = one.parentElement;
    if (!above || one === document.body) return one.localName;
    const alike = [...above.children].filter((other) => other.localName === one.localName);
    const last = alike.length > 1 ? `${one.localName}:nth-of-type(${alike.indexOf(one) + 1})` : one.localName;
    return `${selector(above)} > ${last}`;
  };
  const colour = (value) => {
    const [r, g, b, a = 1] = (value.match(/[\d.]+/g) ?? []).map(Number);
    if (r === undefined || a === 0) return null;
    return `#${[r, g, b].map((n) => Math.round(n).toString(16).padStart(2, "0")).join("")}`;
  };
  const isTicked = (one) => one.type === "checkbox" || one.type === "radio";
  // One line of the outline; null for an element that shows nothing itself.
  const line = (one) => {
    const style = getComputedStyle(one);
    const back = colour(style.backgroundColor);
    const says = [...one.childNodes].filter((node) => node.nodeType === Node.TEXT_NODE).map((node) => node.data).join(" ").replace(/\s+/g, " ").trim();
    const can = one.matches(CAN);
    if (!says && !can && !back && !one.matches("img, canvas, svg, video")) return null;
    const { x, y, width, height } = one.getBoundingClientRect();
    const parts = [one.localName];
    if (can) parts.push(`[${selector(one)}]`);
    parts.push(`at ${Math.round(x)},${Math.round(y)} size ${Math.round(width)}x${Math.round(height)} ${colour(style.color)}`);
    if (back) parts.push(`on ${back}`);
    parts.push(`${Math.round(parseFloat(style.fontSize))}px`);
    if (says) parts.push(JSON.stringify(says.slice(0, 80)));
    if (one.matches("input, select, textarea")) parts.push(`value=${JSON.stringify(isTicked(one) ? one.checked : one.value)}`);
    if (one.placeholder) parts.push(`hint=${JSON.stringify(one.placeholder)}`);
    return parts.join(" ");
  };
  const outline = (most) => {
    const lines = [];
    for (const one of document.body?.querySelectorAll("*") ?? []) {
      if (lines.length >= most) break;
      if (one.matches("script, style, option, br, svg *") || !isVisible(one)) continue;
      const said = line(one);
      if (said) lines.push(said);
    }
    return lines;
  };
  const found = (named, wanted) => {
    if (named) {
      const one = document.querySelector(named);
      if (!one) throw new Error(`nothing on the page is ${named}`);
      return one;
    }
    const want = String(wanted ?? "").replace(/\s+/g, " ").trim().toLowerCase();
    if (!want) throw new Error("give a selector, or the words on it");
    const names = (one) => [wordsOf(one), one.value, one.getAttribute("aria-label"), one.title, one.placeholder, one.name].filter(Boolean).map((words) => String(words).trim().toLowerCase());
    const able = [...document.querySelectorAll(CAN)].filter(isVisible);
    const one = able.find((one) => names(one).includes(want))
      ?? able.find((one) => names(one).some((words) => words.includes(want)))
      ?? [...document.querySelectorAll("body *")].filter((one) => isVisible(one) && wordsOf(one).toLowerCase() === want).pop();
    if (!one) throw new Error(`nothing that can be pressed or filled says ${JSON.stringify(want)}`);
    return one;
  };

  const look = ({ text: most, lines }) => {
    const all = (document.body?.innerText ?? "").replace(/\n{3,}/g, "\n\n").trim();
    return { title: document.title, text: all.slice(0, most), cut: all.length > most, outline: outline(lines), width: innerWidth, height: innerHeight };
  };
  const press = ({ selector: named, text: words }) => {
    const one = found(named, words);
    const said = `pressed ${one.localName} ${JSON.stringify(wordsOf(one).slice(0, 60) || one.value || selector(one))}`;
    one.scrollIntoView({ block: "center" });
    const how = { bubbles: true, cancelable: true, composed: true };
    for (const name of ["pointerdown", "mousedown", "pointerup", "mouseup"]) one.dispatchEvent(new (name.startsWith("pointer") ? PointerEvent : MouseEvent)(name, how));
    one.focus?.();
    one.click();
    return { said };
  };
  const fill = ({ selector: named, label, text: words = "" }) => {
    let one = found(named, label);
    if (one.localName === "label") one = one.control ?? one;
    const enters = words.endsWith("\n") && one.localName !== "textarea";
    const value = enters ? words.replace(/\n+$/, "") : words;
    one.focus?.();
    if (isTicked(one)) {
      if (one.checked === /^(|false|no|off)$/i.test(value)) one.click();
    } else if (one.localName === "select") {
      const option = [...one.options].find((option) => option.value === value || option.text.trim().toLowerCase() === value.trim().toLowerCase());
      if (!option) throw new Error(`${value} is not one of: ${[...one.options].map((option) => option.text.trim()).join(", ")}`);
      one.value = option.value;
    } else if (one.isContentEditable) one.textContent = value;
    else if (one.matches("input, textarea")) {
      // (The element's own setter: a library that watches `value` must see it as typed.)
      Object.getOwnPropertyDescriptor(Object.getPrototypeOf(one), "value").set.call(one, value);
    } else throw new Error(`${selector(one)} takes no text`);
    one.dispatchEvent(new InputEvent("input", { bubbles: true, data: value }));
    one.dispatchEvent(new Event("change", { bubbles: true }));
    const key = (name) => one.dispatchEvent(new KeyboardEvent(name, { key: "Enter", code: "Enter", keyCode: 13, bubbles: true, cancelable: true }));
    if (enters && key("keydown")) one.form?.requestSubmit();
    if (enters) key("keyup");
    return { said: `filled ${selector(one)}` };
  };

  // What a copy of the page does not carry by itself: what was typed, and
  // what was drawn.
  const asItIs = (from, to) => {
    const mark = (name, is) => (is ? to.setAttribute(name, "") : to.removeAttribute(name));
    if (from.localName === "textarea") to.textContent = from.value;
    else if (from.localName === "option") mark("selected", from.selected);
    else if (from.localName === "input") {
      to.setAttribute("value", from.value);
      mark("checked", from.checked);
    } else if (from.localName === "canvas") {
      const drawn = document.createElement("img");
      try {
        drawn.setAttribute("src", from.toDataURL());
      } catch { /* it holds another site's picture: it stays empty */ }
      drawn.setAttribute("style", `width:${from.clientWidth}px;height:${from.clientHeight}px`);
      to.replaceWith(drawn);
    }
  };
  // The page as a picture: its elements and styles as they are now, inside
  // an SVG, drawn on a canvas. The browser fetches nothing for such an SVG,
  // so a CDN's style sheet is read and put in first.
  const picture = async ({ width }) => {
    const root = document.documentElement;
    const height = Math.min(Math.max(root.scrollHeight, innerHeight), 2000);
    const copy = root.cloneNode(true);
    const [live, still] = [[...root.querySelectorAll("*")], [...copy.querySelectorAll("*")]];
    live.forEach((from, n) => asItIs(from, still[n]));
    await Promise.all([...copy.querySelectorAll('link[rel~="stylesheet"][href]')].map(async (link) => {
      const style = document.createElement("style");
      style.textContent = await web(link.getAttribute("href")).then((answer) => answer.text()).catch(() => "");
      link.replaceWith(style);
    }));
    for (const gone of copy.querySelectorAll("script, base, meta, noscript, link, title")) gone.remove();
    const clear = "rgba(0, 0, 0, 0)";
    const back = [root, document.body].map((one) => (one ? getComputedStyle(one).backgroundColor : clear)).find((colour) => colour !== clear) ?? "#fff";
    // (Letters that XML may not hold are left out. In the SVG `:root` is the SVG itself, so it has the page's letter size.)
    const written = new XMLSerializer().serializeToString(copy).replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f]/g, "");
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" style="font-size:${getComputedStyle(root).fontSize}"><rect width="100%" height="100%" fill="${back}"/><foreignObject width="100%" height="100%">${written}</foreignObject></svg>`;
    const drawn = new Image();
    await new Promise((done, refuse) => {
      drawn.onload = done;
      drawn.onerror = (event) => {
        event.stopImmediatePropagation?.();
        refuse(new Error("the browser did not draw the page"));
      };
      drawn.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
    });
    const canvas = document.createElement("canvas");
    [canvas.width, canvas.height] = [width, height];
    canvas.getContext("2d").drawImage(drawn, 0, 0);
    return { picture: canvas.toDataURL("image/png") };
  };

  const does = { look, press, fill, picture };
  addEventListener("message", async (event) => {
    if (event.source !== dry) return;
    event.stopImmediatePropagation(); // not for the app
    const { what, number, does: name, given } = event.data;
    if (what !== "do") return waiting.get(number)?.(event.data);
    try {
      say({ what: "answer", number, value: await does[name](given) });
    } catch (problem) {
      say({ what: "answer", number, problem: problem.message });
    }
  });

  addEventListener("DOMContentLoaded", () => {
    // `<meta http-equiv="refresh" content="5; url=/x">`: the browser itself would go to preview.invalid.
    const meta = document.querySelector('meta[http-equiv="refresh" i]');
    const [, seconds, url] = /^\s*(\d+)\s*(?:[;,]\s*(?:url\s*=\s*)?["']?([^"']*))?/i.exec(meta?.content ?? "") ?? [];
    meta?.remove();
    if (seconds !== undefined) setTimeout(() => (url ? go(url) : place.reload()), Number(seconds) * 1000);
  });
  addEventListener("load", () => {
    if (here.hash) document.getElementById(decodeURIComponent(here.hash.slice(1)))?.scrollIntoView();
    say({ what: "loaded" });
  });
}
