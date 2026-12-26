// The web, for what is in an instance, in both directions:
//
//   ask(vm, port, …)   ──►  a server in the machine: one HTTP request of the preview (preview.mjs)
//   packages()         ◄──  a program in the machine that asks for a package (pip, bun)

import { fetchOver, fetchRoutes } from "./vendor/unkernel/dist/web.mjs";

const latin = (bytes) => new TextDecoder("latin1").decode(bytes);
// (One byte a letter: `fetchOver` writes the head so.)
const bytesOf = (letters) => Uint8Array.from(letters, (letter) => letter.charCodeAt(0));
const MOST_HEAD = 65536;

// One request to the server at `port` of the machine's own 127.0.0.1. The
// browser lets no script send `Cookie` or read `Set-Cookie`, so those two
// are put into the bytes sent, and read from the bytes that come.
export async function ask(vm, port, { method, path, headers, body, cookies, signal }) {
  let head = "";
  const connect = async (to, how) => {
    const { readable, writable } = await vm.connect(to, how);
    let isSent = false;
    const out = new TransformStream({
      transform(bytes, on) {
        // (The first piece starts with the whole head: fetchOver writes it at once.)
        if (cookies && !isSent) {
          const letters = latin(bytes);
          const line = letters.indexOf("\r\n") + 2;
          bytes = bytesOf(`${letters.slice(0, line)}Cookie: ${cookies}\r\n${letters.slice(line)}`);
        }
        isSent = true;
        on.enqueue(bytes);
      },
    });
    out.readable.pipeTo(writable).catch(() => {}); // the request itself says how it failed
    let isPast = false;
    const back = new TransformStream({
      transform(bytes, on) {
        if (!isPast) {
          head += latin(bytes);
          isPast = head.includes("\r\n\r\n") || head.length > MOST_HEAD;
        }
        on.enqueue(bytes);
      },
    });
    return { readable: readable.pipeThrough(back), writable: out.writable };
  };
  const answer = await fetchOver(connect, `http://localhost:${port}${path}`, { method, headers, body, signal });
  const lines = head.split("\r\n\r\n")[0].split("\r\n");
  return {
    status: answer.status,
    headers: [...answer.headers].filter(([name]) => name !== "set-cookie"),
    cookies: lines.filter((line) => /^set-cookie:/i.test(line)).map((line) => line.slice("set-cookie:".length).trim()),
    body: answer.body,
  };
}

// The only places a machine in a page can reach: the package indexes, and
// where their files are. This page asks them itself, with its own fetch()
// over https, and only for reading; every other name a program in the
// machine looks up does not exist for it. A host here must answer any page
// (`Access-Control-Allow-Origin: *`).
//
//   in the machine: http://pypi.org/simple/flask/  ──►  the page: https://pypi.org/simple/flask/
//
// The machine speaks plain http with this page, never leaving it: so its
// programs are told to use http:// for these hosts (guest.mjs), and check
// what comes against the hash the index gives, as always.
export const HOSTS = ["pypi.org", "files.pythonhosted.org", "registry.npmjs.org"];
// What a browser sends to another site without asking it first.
const PLAIN = /^[\w\-+.*/;=, ]{1,128}$/;

export function packages() {
  return fetchRoutes(undefined, Object.fromEntries(HOSTS.map((host) => [host, (request) => fromIndex(host, request)])));
}

// How often this page could not reach an index, and what is said of it: pip and bun show a status and no more,
// so whoever runs a command says it beside what they wrote (work, in tools.js).
export const unreached = { times: 0, words: "" };

async function fromIndex(host, request) {
  const { pathname, search } = new URL(request.url);
  const wanted = request.headers.get("accept") ?? "";
  const headers = { accept: PLAIN.test(wanted) ? wanted : "*/*" };
  const asked = fetch(`https://${host}${pathname}${search}`, { method: request.method, headers, credentials: "omit", referrerPolicy: "no-referrer", signal: request.signal });
  // (No answer at all: this browser has no network, or the page is one that a computer's dry serves, whose
  // content policy lets it ask that computer alone.)
  const answer = await asked.catch((problem) => {
    if (request.signal?.aborted) throw problem;
    unreached.times += 1;
    unreached.words = `this page cannot reach ${host}: there is no network, or the page is served by a computer's own dry, where no packages can be installed`;
    return new Response(null, { status: 403 });
  });
  const type = answer.headers.get("content-type") ?? "application/octet-stream";
  const about = { status: answer.status, headers: { "content-type": type } };
  if (!/json|html/.test(type) || request.method === "HEAD") return new Response(answer.body, about);
  // An index names its files with https: named as the machine asks for them.
  let listed = await answer.text();
  for (const one of HOSTS) listed = listed.replaceAll(`https://${one}/`, `http://${one}/`);
  return new Response(listed, about);
}
