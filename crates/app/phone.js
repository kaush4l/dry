// The page as an app on a phone's home screen.
//
//   not paired                    ──► says so, and asks for the link the computer shows: until then this
//                                     page has none of its models. (On the home screen the app has a storage
//                                     of its own: what Safari was paired with, it is not.)
//   paired, notices not decided   ──► asks once whether to send them; the browser then asks too
//   notices on                    ──► the browser's address for them goes to the computer, at each start
//   paired no more, or turned off ──► that address is given up, and the computer told so
//   a notice was pressed          ──► the instance or mission it is about is opened
//
// The app says whether it is paired, and gives the words in the language it is shown in (src/web/connect.rs,
// `tell_the_phone`). Settings, Permissions says how the notices stand, and opens the strip (`dryNotices`).
// Plain HTML, not the app's own drawing: a browser asks for leave only in
// answer to a press on the page itself.
(() => {
  const ASKED = "dry.notices"; // "yes" or "no", once the person has said
  const bar = document.getElementById("phone");
  const kept = { get: () => { try { return localStorage.getItem(ASKED); } catch { return null; } }, set: (says) => { try { localStorage.setItem(ASKED, says); } catch {} } };
  let token; // undefined until the app has said
  let said = "{}", words = {}, refused; // the words as they came, and read; why the last code was not taken
  let cannot = !("Notification" in window && "serviceWorker" in navigator && "PushManager" in window);
  let isOn = false; // the computer has this browser's address

  // What is typed here is not for the app beneath.
  for (const kind of ["keydown", "keyup", "keypress", "input", "paste", "copy", "pointerdown", "pointerup", "mousedown", "mouseup", "touchstart", "touchend", "click", "wheel"]) bar.addEventListener(kind, (event) => event.stopPropagation());

  let draw; // what stands in the strip, drawn again when its words are others
  const show = (parts) => {
    draw = () => {
      const held = document.activeElement;
      bar.replaceChildren(...parts());
      if (held && bar.contains(held)) held.focus(); // (what is put in again has lost it)
    };
    draw();
    bar.style.display = "flex";
  };
  const hide = () => { draw = undefined; bar.style.display = "none"; bar.replaceChildren(); };
  const made = (tag, text, more = {}) => Object.assign(document.createElement(tag), { textContent: text, ...more });
  const say = (name, filled = {}) => Object.entries(filled).reduce((text, [place, value]) => text.replaceAll(`{${place}}`, () => value), words[name] ?? "");

  const ask = (by, method, path, body) => fetch(path, { method, keepalive: true, headers: { authorization: `Bearer ${by}`, ...(body && { "content-type": "application/json" }) }, body: body && JSON.stringify(body) }).then(async (answer) => {
    const came = await answer.json();
    if (!answer.ok) throw new Error(came.error ?? answer.status);
    return came;
  });
  const hello = () => fetch("/v1/hello").then((answer) => answer.ok && answer.json()).catch(() => false);
  const bytes = (text) => Uint8Array.from(atob(text.replaceAll("-", "+").replaceAll("_", "/")), (letter) => letter.charCodeAt(0));
  const same = (held, key) => held && new Uint8Array(held).every((byte, at) => byte === key[at]);

  // One after the other: an address is not given up while it is being given.
  let last = Promise.resolve();
  const inTurn = (work) => (last = last.catch(() => {}).then(work));

  async function takeNotices(by) {
    const key = bytes((await ask(by, "GET", "/v1/push")).key);
    const worker = await navigator.serviceWorker.ready;
    let address = await worker.pushManager.getSubscription();
    if (address && !same(address.options.applicationServerKey, key)) {
      await address.unsubscribe();
      address = null;
    }
    address ??= await worker.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: key });
    const { endpoint, keys } = address.toJSON();
    await ask(by, "POST", "/v1/push", { endpoint, p256dh: keys.p256dh, auth: keys.auth });
    isOn = true;
  }

  // Either half ends them: a service says of an address given up that nobody is there.
  async function leaveNotices(by) {
    isOn = false;
    const address = async () => (await (await navigator.serviceWorker?.getRegistration())?.pushManager?.getSubscription())?.unsubscribe();
    await Promise.allSettled([address(), by && ask(by, "POST", "/v1/push/off", {})]);
  }

  // Whether this address may have them at all: not one whose certificate the browser does not know.
  const mayTake = async () => {
    try {
      await navigator.serviceWorker.register("sw.js");
    } catch (problem) {
      cannot = true;
      console.warn(`notices: ${problem.message}`);
    }
    return !cannot;
  };

  async function askForNotices() {
    const { name = "dry" } = await hello() || {};
    if (!token) return;
    let problem, isAtIt = false;
    const no = () => { kept.set("no"); hide(); };
    const yes = async () => {
      isAtIt = true;
      try {
        // (First, and at once: a browser asks only right after a press.)
        const given = await Notification.requestPermission();
        if (given !== "granted") return no();
        kept.set("yes");
        await inTurn(() => token && takeNotices(token));
        return hide();
      } catch (why) {
        problem = why.message;
      }
      isAtIt = false;
      draw?.();
    };
    show(() => [
      made("span", problem === undefined ? say("ask", { name }) : say("failed", { why: problem }), { style: "flex: 1 1 14em" }),
      made("button", say("not-now"), { className: "quiet", onclick: no }),
      made("button", say("turn-on"), { onclick: yes, disabled: isAtIt }),
    ]);
  }

  function askToTurnOff() {
    const off = () => { kept.set("no"); hide(); inTurn(() => leaveNotices(token)); };
    show(() => [
      made("span", say("on"), { style: "flex: 1 1 14em" }),
      made("button", say("keep"), { className: "quiet", onclick: hide }),
      made("button", say("turn-off"), { onclick: off }),
    ]);
  }

  // The code as `dry pair` prints it, ABC-234, or in the link.
  const codeIn = (typed) => (typed.match(/[#&]pair=([^&\s]+)/)?.[1] ?? typed).replace(/[\s-]/g, "").match(/^[A-Za-z0-9]+$/)?.[0].toUpperCase();

  async function askForTheLink() {
    // Only where a computer serves the page: the published one has none to pair with.
    const served = await hello();
    // (A link with a code in it is being taken at this moment.)
    await new Promise((done) => setTimeout(done, 1500));
    if (!served?.protocol || token) return;
    const link = made("input", "", { type: "text", autocomplete: "off", autocapitalize: "characters", spellcheck: false });
    let isNoCode = false;
    const pair = () => {
      const code = codeIn(link.value);
      isNoCode = !code;
      if (code) {
        location.hash = `pair=${code}`; // (the app listens for it)
        link.value = "";
      }
      draw?.();
      link.focus();
    };
    link.onkeydown = (event) => { if (event.key === "Enter") pair(); };
    show(() => {
      const label = made("label", say("not-paired", { name: served.name }));
      const why = isNoCode ? say("no-code") : refused;
      link.placeholder = say("example");
      label.append(link, ...(why ? [made("strong", why, { role: "alert" })] : []));
      return [label, made("button", say("not-now"), { className: "quiet", onclick: hide }), made("button", say("pair"), { onclick: pair })];
    });
  }

  window.dryPaired = (given, its = "{}", why) => {
    const isAsBefore = its === said && (why ?? undefined) === refused;
    if (its !== said) {
      words = JSON.parse(its);
      bar.setAttribute("aria-label", say("device"));
    }
    [said, refused] = [its, why ?? undefined];
    if (given === token) return isAsBefore || draw?.();
    const before = token;
    token = given;
    hide();
    if (!token) {
      inTurn(() => leaveNotices(before));
      return askForTheLink();
    }
    if (cannot) return;
    inTurn(async () => {
      if (!await mayTake() || token !== given) return;
      if (Notification.permission === "granted" && kept.get() !== "no") return takeNotices(given).catch((problem) => console.warn(`notices: ${problem.message}`));
      if (Notification.permission === "default" && !kept.get()) return askForNotices();
    });
  };

  window.dryNotices = {
    stands: () => !token ? "not-paired" : cannot ? "cannot" : Notification.permission === "denied" ? "refused" : isOn ? "on" : "off",
    open: () => { isOn ? askToTurnOff() : askForNotices(); },
  };

  // What a notice was about: an instance by its id, or `mission:` and the name of one.
  const open = async (id) => {
    const [, isMission, name] = id.match(/^(mission:)?([\w-]{1,64})$/) ?? [];
    if (!name) return;
    const call = (tool, given) => window.dry?.call(tool, JSON.stringify(given)).catch((why) => console.warn(`${tool}: ${why}`));
    if (!isMission) return call("set_preferences", { page: "instance", instance: name });
    await call("set_preferences", { page: "super-agent" });
    await call("open_quest", { quest: name });
  };
  const wanted = location.hash.match(/^#open=([^&]+)/)?.[1];
  if (wanted) {
    history.replaceState(null, "", location.pathname + location.search);
    const waits = setInterval(() => { if (window.dry && token) { clearInterval(waits); setTimeout(() => open(decodeURIComponent(wanted)), 500); } }, 200);
    setTimeout(() => clearInterval(waits), 60_000);
  }
  navigator.serviceWorker?.addEventListener("message", (event) => event.data?.open && open(event.data.open));
})();
