// The database's bytes in IndexedDB, for shared.rs. One database of the browser's for a file:
//
//   pieces   { n, version, bytes }              the file in pieces, each with the version that wrote it
//   about    { version, size, applied }         one row: how often it was written, how long the file
//                                               is, and each tab's last change that is in it
//
// `exchange` reads what is new, asks shared.rs what to write, and writes it, in one transaction. The
// browser runs such transactions one after another, whichever tab they come from: so nothing is
// ever written over something its writer had not read.

const databases = new Map(); // name → Promise of the browser's database

function open(name) {
  if (!databases.has(name)) {
    const asked = new Promise((done, failed) => {
      const request = indexedDB.open(name, 1);
      request.onupgradeneeded = () => {
        request.result.createObjectStore("pieces", { keyPath: "n" }).createIndex("version", "version");
        request.result.createObjectStore("about");
      };
      request.onsuccess = () => {
        // The browser may close it by itself: a page long in the background, a full disk, data
        // the person removed. (Another page that removes it waits until it is closed here.)
        request.result.onclose = () => forget(name, asked);
        request.result.onversionchange = () => {
          request.result.close();
          forget(name, asked);
        };
        done(request.result);
      };
      request.onerror = () => failed(request.error);
    });
    asked.catch(() => forget(name, asked)); // the next exchange tries again
    databases.set(name, asked);
  }
  return databases.get(name);
}

function forget(name, asked) {
  if (databases.get(name) === asked) databases.delete(name);
}

// A transaction on the database; opened again when the browser has closed it without a word.
async function begin(name) {
  const start = (database) => database.transaction(["pieces", "about"], "readwrite");
  const asked = open(name);
  try {
    return start(await asked);
  } catch {
    forget(name, asked);
    return start(await open(name));
  }
}

// `merge(version, size, applied, places, pieces)` is given the pieces written after `since`, and
// gives null, or { size, count, applied, places, pieces } to write. Gives the version the file has
// then, once it is kept.
export async function exchange(name, since, merge) {
  const all = await begin(name);
  return new Promise((done, failed) => {
    const [pieces, abouts] = [all.objectStore("pieces"), all.objectStore("about")];
    let version;
    let hasWritten = false;
    all.oncomplete = () => {
      if (hasWritten) between(name)?.postMessage(version);
      done(version);
    };
    all.onabort = () => {
      // It may be the connection that is lost: the next exchange opens it anew.
      all.db.close();
      databases.delete(name);
      failed(all.error ?? new Error("the browser gave up the write"));
    };
    abouts.get("file").onsuccess = ({ target }) => {
      const about = target.result ?? { version: 0, size: 0, applied: {} };
      version = about.version;
      // A file older than what this tab read is another one, begun anew: all of it is new here.
      const known = version < since ? -1 : since;
      pieces.index("version").getAll(IDBKeyRange.lowerBound(known, true)).onsuccess = ({ target }) => {
        const found = target.result;
        let write;
        try {
          write = merge(version, about.size, JSON.stringify(about.applied), Float64Array.from(found, (one) => one.n), found.map((one) => one.bytes));
        } catch (problem) {
          failed(problem);
          return all.abort();
        }
        if (!write) return;
        hasWritten = true;
        version += 1;
        write.places.forEach((n, at) => pieces.put({ n, version, bytes: write.pieces[at] }));
        pieces.delete(IDBKeyRange.lowerBound(write.count)); // the file may be shorter now
        abouts.put({ version, size: write.size, applied: JSON.parse(write.applied) }, "file");
      };
    };
  });
}

const channels = new Map(); // name → how its tabs tell each other
function between(name) {
  if (!channels.has(name)) channels.set(name, globalThis.BroadcastChannel ? new BroadcastChannel(name) : null);
  return channels.get(name);
}

// Call `changed` whenever another tab wrote the file.
export function listen(name, changed) {
  between(name)?.addEventListener("message", () => changed());
}

// Wait until no other tab is in the same turn; gives the function that ends this one.
export function turn(name) {
  if (!navigator.locks) return Promise.resolve(() => {});
  return new Promise((done) => navigator.locks.request(name, () => new Promise((end) => done(end))));
}

// The same without waiting: nothing when another tab has it.
export function turnNow(name) {
  if (!navigator.locks) return Promise.resolve(() => {});
  return new Promise((done) => navigator.locks.request(name, { ifAvailable: true }, (lock) => (lock ? new Promise((end) => done(end)) : done())));
}

// This tab is open, for as long as it is: said by a lock of this name.
export function alive(name) {
  if (!navigator.locks) return Promise.resolve();
  return new Promise((done) => {
    navigator.locks.request(name, () => {
      done();
      return new Promise(() => {});
    });
  });
}

// Which of these names no open tab holds. Where that cannot be known: none.
export async function gone(names) {
  if (!navigator.locks) return [];
  const { held } = await navigator.locks.query();
  return names.filter((name) => !held.some((lock) => lock.name === name));
}

export const later = (milliseconds) => new Promise((done) => setTimeout(done, milliseconds));
