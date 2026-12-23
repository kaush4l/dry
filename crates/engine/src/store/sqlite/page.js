// The database's bytes in IndexedDB, for page.rs. One database of the browser's per file:
//
//   chunks   { n, version, bytes }              the file in pieces, each with the version that wrote it
//   about    { version, size, applied }         one row: how often it was written, how long the file
//                                               is, and each tab's last change that is in it
//
// `exchange` reads what is new, asks page.rs what to write, and writes it, in one transaction. The
// browser runs such transactions one after another, whichever tab they come from: so nothing is
// ever written over something its writer had not read.

const opened = new Map(); // name → Promise of the browser's database

function open(name) {
  if (!opened.has(name)) {
    const asked = new Promise((done, failed) => {
      const request = indexedDB.open(name, 1);
      request.onupgradeneeded = () => {
        request.result.createObjectStore("chunks", { keyPath: "n" }).createIndex("version", "version");
        request.result.createObjectStore("about");
      };
      request.onsuccess = () => done(request.result);
      request.onerror = () => failed(request.error);
    });
    asked.catch(() => opened.delete(name));
    opened.set(name, asked);
  }
  return opened.get(name);
}

// `merge(version, size, applied, ns, pieces)` is given the pieces written after `since`, and gives
// null or { size, applied, ns, pieces } to write. Done with the version the file has then.
export async function exchange(name, since, merge) {
  const database = await open(name);
  const version = await new Promise((done, failed) => {
    const all = database.transaction(["chunks", "about"], "readwrite");
    const [chunks, abouts] = [all.objectStore("chunks"), all.objectStore("about")];
    let now;
    all.oncomplete = () => done(now);
    all.onabort = () => failed(all.error ?? new Error("the browser gave up the write"));
    abouts.get("file").onsuccess = ({ target }) => {
      const about = target.result ?? { version: 0, size: 0, applied: {} };
      now = about.version;
      chunks.index("version").getAll(IDBKeyRange.lowerBound(since, true)).onsuccess = ({ target }) => {
        const found = target.result;
        let write;
        try {
          write = merge(about.version, about.size, JSON.stringify(about.applied), Float64Array.from(found, (one) => one.n), found.map((one) => one.bytes));
        } catch (problem) {
          all.abort();
          return failed(problem);
        }
        if (!write) return;
        now = about.version + 1;
        write.ns.forEach((n, at) => chunks.put({ n, version: now, bytes: write.pieces[at] }));
        chunks.delete(IDBKeyRange.lowerBound(Math.ceil(write.size / write.piece)));
        abouts.put({ version: now, size: write.size, applied: JSON.parse(write.applied) }, "file");
        all.wrote = true;
      };
    };
    all.addEventListener("complete", () => all.wrote && between(name)?.postMessage(now));
  });
  return version;
}

const channels = new Map();
function between(name) {
  if (!channels.has(name)) channels.set(name, globalThis.BroadcastChannel ? new BroadcastChannel(`${name}/changed`) : null);
  return channels.get(name);
}

// Call `changed` whenever another tab wrote the file.
export function listen(name, changed) {
  between(name)?.addEventListener("message", () => changed());
}

// Wait until no other tab is in the same turn; gives the function that ends it.
export function turn(name) {
  if (!navigator.locks) return Promise.resolve(() => {});
  return new Promise((done) => navigator.locks.request(name, () => new Promise((end) => done(end))));
}

// This tab is open, for as long as it is.
export function alive(name) {
  return new Promise((done) => {
    if (!navigator.locks) return done();
    navigator.locks.request(name, () => (done(), new Promise(() => {})));
  });
}

// The names, of these, no open tab holds (`alive`). Where that cannot be known: none.
export async function gone(names) {
  if (!navigator.locks) return [];
  const held = new Set((await navigator.locks.query()).held.map((lock) => lock.name));
  return names.filter((name) => !held.has(name));
}

export const later = (milliseconds) => new Promise((done) => setTimeout(done, milliseconds));
