// What every page runs, on top of the HTML the server rendered:
//
//   the look   /look/events ──► a new theme: the stylesheet again, the pet again (every open page)
//   the pet    dry.wasm (dry_core's pet life) ──► a frame of rectangles ──► the canvas behind the page
//   the log    /instances/{id}/events ──► each new entry of an instance's history, appended
//   a machine  /unkernel/tools.js (Linux in wasm, in this page) ──► bytes ──► dry_core's terminal screen
//
// Plain JavaScript, no framework. Text from the server or the machine is set as text, never as HTML.

const encoder = new TextEncoder();
const decoder = new TextDecoder();

// -- dry_core, in wasm --

const core = WebAssembly.instantiateStreaming(fetch("/dry.wasm"), {}).then(({ instance }) => instance.exports);

function put(rust, bytes) {
  const at = rust.alloc(bytes.length);
  new Uint8Array(rust.memory.buffer, at, bytes.length).set(bytes);
  return [at, bytes.length];
}
const putText = (rust, text) => put(rust, encoder.encode(text));
const out = (rust, len) => new Uint8Array(rust.memory.buffer, rust.out_ptr(), len).slice();
const outText = (rust, len) => decoder.decode(out(rust, len));

// -- The look --

let look = JSON.parse(document.getElementById("look").textContent);
const dark = matchMedia("(prefers-color-scheme: dark)");
const still = matchMedia("(prefers-reduced-motion: reduce)");
const shownVariation = () => (look.variation === "system" ? (dark.matches ? "dark" : "light") : look.variation);

new EventSource("/look/events").onmessage = (message) => {
  look = JSON.parse(message.data);
  document.getElementById("theme").href = `/theme.css?${Date.now()}`;
  pet.start();
};
dark.addEventListener("change", () => look.variation === "system" && pet.start());

// -- The pet: dry_core decides every rectangle; this only paints them --

const pet = {
  canvas: document.getElementById("pet"),
  handle: 0,
  began: performance.now(),
  pointer: null, // {x, y, clicks, inside}, in the window
  timer: 0,

  async start() {
    const rust = await core;
    if (this.handle) rust.pet_drop(this.handle);
    this.handle = 0;
    clearTimeout(this.timer);
    this.canvas.width = this.canvas.height = 0;
    if (look.pet === "none") return;
    this.handle = rust.pet_new(...putText(rust, look.pet), ...putText(rust, look.theme), ...putText(rust, shownVariation()));
    this.began = performance.now();
    this.lane = rust.pet_lane(this.handle);
    this.canvas.classList.toggle("lane", this.lane >= 0);
    this.paint();
  },

  // Where the pet lives, in the window: all of it behind the page, or its lane at the bottom.
  area() {
    const [w, h] = [innerWidth, innerHeight];
    return this.lane >= 0 ? { left: 0, top: h - this.lane, width: w, height: this.lane } : { left: 0, top: 0, width: w, height: h };
  },

  paint() {
    if (!this.handle) return;
    core.then((rust) => {
      const area = this.area();
      const t = (performance.now() - this.began) / 1000;
      const now = new Date();
      const hour = now.getHours() + now.getMinutes() / 60 + now.getSeconds() / 3600;
      const p = this.pointer;
      const len = rust.pet_frame(this.handle, t, area.width, Math.round(area.height), still.matches, hour,
        !!p, p ? p.x - area.left : 0, p ? p.y - area.top : 0, p ? p.clicks : 0, p ? p.inside : false);
      const frame = JSON.parse(outText(rust, len));
      const d = frame.draws;

      // The canvas covers only the pet's own rectangles, not the window: a window-sized canvas at
      // retina scale costs the page's compositor hundreds of MB. It is moved, not redrawn larger,
      // and grows or shrinks in steps of 32 px, so a running cat does not make a new one each frame.
      let [x0, y0, x1, y1] = [Infinity, Infinity, -Infinity, -Infinity];
      for (let i = 0; i < d.length; i += 6) {
        x0 = Math.min(x0, d[i]); y0 = Math.min(y0, d[i + 1]);
        x1 = Math.max(x1, d[i] + d[i + 2]); y1 = Math.max(y1, d[i + 1] + d[i + 3]);
      }
      if (!(x1 > x0)) [x0, y0, x1, y1] = [0, 0, 1, 1];
      [x0, y0] = [Math.floor(x0) - 2, Math.floor(y0) - 2];
      const step = (n) => Math.ceil(n / 32) * 32;
      const [w, h] = [step(x1 - x0 + 4), step(y1 - y0 + 4)];
      const scale = devicePixelRatio || 1;
      if (this.canvas.width !== w * scale || this.canvas.height !== h * scale) {
        this.canvas.width = w * scale;
        this.canvas.height = h * scale;
        this.canvas.style.width = `${w}px`;
        this.canvas.style.height = `${h}px`;
      }
      this.canvas.style.transform = `translate(${area.left + x0}px, ${area.top + y0}px)`;

      const ctx = this.canvas.getContext("2d");
      ctx.setTransform(scale, 0, 0, scale, -x0 * scale, -y0 * scale);
      ctx.clearRect(x0, y0, w, h);
      for (let i = 0; i < d.length; i += 6) {
        ctx.globalAlpha = d[i + 5];
        ctx.fillStyle = frame.colours[d[i + 4]];
        ctx.fillRect(d[i], d[i + 1], d[i + 2], d[i + 3]);
      }
      ctx.globalAlpha = 1;
      clearTimeout(this.timer);
      if (frame.next === null) return; // nothing changes until what it sees does
      if (frame.next <= t) requestAnimationFrame(() => this.paint());
      else this.timer = setTimeout(() => this.paint(), (frame.next - t) * 1000);
    });
  },

  hear(event, pressed, inside) {
    const clicks = (this.pointer?.clicks ?? 0) + (pressed && this.overLane(event) ? 1 : 0);
    this.pointer = { x: event.clientX, y: event.clientY, clicks, inside };
    this.paint();
  },

  // A lane's pet hears a click only on its lane; one behind the page hears every click.
  overLane(event) {
    return this.lane < 0 || event.clientY >= this.area().top;
  },
};
addEventListener("pointermove", (e) => pet.hear(e, false, true));
addEventListener("pointerdown", (e) => pet.hear(e, true, true));
document.documentElement.addEventListener("pointerleave", (e) => pet.hear(e, false, false));
addEventListener("resize", () => pet.paint());
pet.start();

// -- An instance's history, as it grows --

const log = document.getElementById("log");
if (log) {
  const state = document.getElementById("state");
  new EventSource(log.dataset.events).onmessage = (message) => {
    const entry = JSON.parse(message.data);
    const item = document.createElement("li");
    item.className = entry.kind;
    item.append(Object.assign(document.createElement("b"), { textContent: entry.kind }), " ",
                Object.assign(document.createElement("span"), { textContent: entry.shown }));
    log.append(item);
    item.scrollIntoView({ block: "nearest" });
    state.textContent = state.className = ["done", "stopped", "failed"].includes(entry.kind) ? "idle" : "working";
  };
}

// -- An instance's Linux machine: unkernel runs it in this page, dry_core keeps its screen --

const boot = document.getElementById("boot");
if (boot) boot.onclick = () => openMachine(boot.dataset.id);
// `?boot`: start it at once (how the side-by-side measure opens one with no clicks).
if (boot && new URLSearchParams(location.search).has("boot")) openMachine(boot.dataset.id);

async function openMachine(id) {
  const screen = document.getElementById("screen");
  const said = document.getElementById("machine");
  boot.hidden = true;
  screen.style.display = "";
  said.textContent = "starting…";
  const [rust, tools] = await Promise.all([core, import("/unkernel/tools.js")]);

  // As many cells as the screen has room for.
  const cell = (() => {
    const probe = Object.assign(document.createElement("span"), { textContent: "M".repeat(10) });
    screen.append(probe);
    const box = probe.getBoundingClientRect();
    probe.remove();
    return { w: box.width / 10, h: box.height };
  })();
  const size = () => [Math.max(20, Math.floor((screen.clientWidth - 24) / cell.w)), 24];
  let [cols, rows] = size();
  const term = rust.term_new(cols, rows);

  let due = false;
  const render = () => {
    due = false;
    const view = JSON.parse(outText(rust, rust.term_view(term)));
    const [column, line, shown] = view.cursor;
    screen.replaceChildren(...view.lines.flatMap((text, at) => {
      const parts = [];
      if (at === line && shown) {
        const letters = [...text.padEnd(column + 1)];
        parts.push(letters.slice(0, column).join(""),
                   Object.assign(document.createElement("span"), { className: "cursor", textContent: letters[column] }),
                   letters.slice(column + 1).join(""));
      } else parts.push(text);
      if (at < view.lines.length - 1) parts.push("\n");
      return parts;
    }));
  };
  const send = (bytes) => bytes.length && tools.type(id, bytes);

  const wrote = (bytes) => {
    rust.term_write(term, ...put(rust, bytes));
    send(out(rust, rust.term_replies(term)));
    if (!due) {
      due = true;
      requestAnimationFrame(render);
    }
  };
  const ended = (how) => (said.textContent = `ended (${typeof how === "object" ? JSON.stringify(how) : how})`);

  try {
    await tools.open(id, cols, rows, wrote, ended);
    said.textContent = "running";
  } catch (problem) {
    said.textContent = `did not start: ${problem.message}`;
    return;
  }
  // Typing lands in a text box out of sight, as in most web terminals: plain letters arrive as
  // text (so an input method or a dictation works too), other keys by name.
  const keys = Object.assign(document.createElement("textarea"), { className: "keys", autocapitalize: "off", spellcheck: false });
  screen.after(keys);
  screen.addEventListener("pointerdown", () => setTimeout(() => keys.focus()));
  keys.addEventListener("focus", () => screen.classList.add("focused"));
  keys.addEventListener("blur", () => screen.classList.remove("focused"));
  keys.focus();

  // A key, by the name dry_core's keys know it by (enter, ctrl-c, a).
  keys.addEventListener("keydown", (event) => {
    const named = { Enter: "enter", Tab: "tab", Escape: "esc", Backspace: "backspace", ArrowUp: "up",
      ArrowDown: "down", ArrowLeft: "left", ArrowRight: "right", Home: "home", End: "end", PageUp: "pageup",
      PageDown: "pagedown", Insert: "insert", Delete: "delete" }[event.key]
      ?? (/^F([1-9]|1[0-2])$/.test(event.key) ? event.key.toLowerCase() : null);
    const letter = [...event.key].length === 1;
    if (event.metaKey || event.isComposing) return;
    // A letter with no ctrl or alt is text: the input event below sends it.
    if (!named && !(letter && (event.ctrlKey || event.altKey))) return;
    const name = (event.ctrlKey ? "ctrl-" : "") + (event.altKey ? "alt-" : "") + (event.shiftKey && !letter ? "shift-" : "") + (named ?? event.key.toLowerCase());
    event.preventDefault();
    send(out(rust, rust.term_key(term, ...putText(rust, name))));
  });
  keys.addEventListener("input", (event) => {
    if (event.isComposing) return;
    if (keys.value) send(encoder.encode(keys.value));
    keys.value = "";
  });
  keys.addEventListener("compositionend", () => {
    if (keys.value) send(encoder.encode(keys.value));
    keys.value = "";
  });
  keys.addEventListener("paste", (event) => {
    event.preventDefault();
    send(out(rust, rust.term_paste(term, ...putText(rust, event.clipboardData.getData("text")))));
  });
  new ResizeObserver(() => {
    const [c, r] = size();
    if (c === cols && r === rows) return;
    [cols, rows] = [c, r];
    rust.term_resize(term, cols, rows);
    tools.resize(id, cols, rows);
    render();
  }).observe(screen);
}
