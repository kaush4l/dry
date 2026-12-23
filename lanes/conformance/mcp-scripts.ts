// The scripted model of mcp-check.ts: what it answers, and a small server for it on port 8091.
// (mock-model.ts and scripts.ts serve the other checks on 8090 and are not touched by this feature.)
//
// A person's words name a script ("script:echo"); each time the model is asked again within it, the next
// reply of the list is given, as in scripts.ts. Only the API `chat` is spoken: the names of a server's
// tools are written on the wire as CONTRACT.md 17.7 says (`fake__echo` for `fake.echo`).

export type ScriptedCall = { id: string; name: string; with: unknown };
export type Reply = { words?: string; calls?: ScriptedCall[] };

const call = (id: string, name: string, values: unknown = {}): ScriptedCall => ({ id, name, with: values });
const calls = (...them: ScriptedCall[]): Reply => ({ calls: them });

export const SCRIPTS: Record<string, Reply[]> = {
  // adder: one call, then words
  echo: [calls(call("a", "fake__echo", { text: "hello" })), { words: "It said hello." }],
  // adder: every kind of result, and a tool the server does not have
  outcomes: [
    calls(call("a", "fake__fail"), call("b", "fake__reject"), call("c", "fake__nothing"), call("d", "fake__parts"), call("e", "fake__fly"), call("f", "fake__who")),
    { words: "Six results." },
  ],
  // adder, answered no: the model calls the tool all the same
  declined: [calls(call("a", "fake__echo", { text: "hi" })), { words: "I could not do it." }],
  // adder: names with a dot or two underscores of their own
  dotted: [calls(call("a", "fake__log.short"), call("b", "fake__read__all")), { words: "Two odd names." }],
  // adder: the server dies in a call, is started again by the next, dies again, and then stays ended in the turn
  crashing: [
    calls(call("a", "fake__pid")),
    calls(call("b", "fake__crash")),
    calls(call("c", "fake__pid")),
    calls(call("d", "fake__crash")),
    calls(call("e", "fake__echo", { text: "x" })),
    calls(call("f", "fake__echo", { text: "y" })),
    { words: "It stays ended." },
  ],
  // adder, said after crashing: a new turn, so the server is started again
  encore: [calls(call("a", "fake__pid")), { words: "Back." }],
  // adder: a call, then words (also the one to say again)
  pids: [calls(call("a", "fake__pid")), { words: "A pid." }],
  // adder: variables of the server
  envs: [calls(call("a", "fake__env", { name: "FAKE_SECRET" }), call("b", "fake__env", { name: "FAKE_OTHER" }), call("c", "fake__env", { name: "HOME" })), { words: "Three variables." }],
  // adder: a result over 48 KiB
  bigger: [calls(call("a", "fake__big")), { words: "Big." }],
  // adder: a call that takes a while, to look at the instance meanwhile
  slowly: [calls(call("a", "fake__slow", { ms: 700 })), { words: "Slept." }],
  // adder: a call that never comes back
  hang: [calls(call("a", "fake__slow", { ms: 600000 })), { words: "Never said." }],
  // adder: a call that takes 6 s, the one left for the check after a restart
  sleeper: [calls(call("a", "fake__slow", { ms: 6000 })), { words: "Slept." }],
  // adder: one call that works, the one left for the check after a restart
  kept: [calls(call("a", "fake__pid")), { words: "Kept." }],
  // adder: only words
  chat: [{ words: "Only words." }],
  // narrow: two servers
  twoservers: [
    calls(call("a", "fake__who"), call("b", "other__who"), call("c", "fake__echo", { text: "f" }), call("d", "other__echo", { text: "o" }), call("e", "fake__fail")),
    { words: "Two servers." },
  ],
  // phased: the tools of a server by phase
  phases: [
    calls(call("a", "fake__fail"), call("b", "fake__echo", { text: "plan" }), call("c", "goto-phase", { name: "build" })),
    calls(call("d", "read", { path: "." }), call("e", "goto-phase", { name: "prove" })),
    calls(call("f", "fake__echo", { text: "late" })),
    { words: "Phases done." },
  ],
  // noisy: a server that begins with a line that is no JSON
  noise: [calls(call("a", "noisy__echo", { text: "heard" })), { words: "Heard." }],
  // muted, gone: the model is never asked
  silent: [{ words: "Not reached." }],
};

type Message = { role: string; content: string | { text?: string }[] | null };
export type Sent = { body: { messages: Message[]; tools?: { function: { name: string; description: string; parameters: unknown } }[]; tool_choice?: unknown }; text: string };

const textOf = (message: Message): string => (typeof message.content === "string" ? message.content : (message.content ?? []).map((part) => part.text ?? "").join(""));

/** The reply for this conversation: the script the person's newest words name, and how far it is. */
export function replyFor(messages: Message[]): Reply {
  const at = messages.findLastIndex((message) => message.role === "user" && /script:[a-z]+/.test(textOf(message)));
  if (at < 0) return { words: "I heard nothing that names a script." };
  const named = textOf(messages[at]!).match(/script:([a-z]+)/g)!.at(-1)!.slice("script:".length);
  const answered = messages.slice(at).filter((message) => message.role === "assistant").length;
  return SCRIPTS[named]?.[answered] ?? { words: "Done." };
}

/** One reply as the pieces of a chat completions stream (CONTRACT.md 16.2). */
function frames(reply: Reply): object[] {
  const one = (delta: object, finish: string | null = null) => ({ id: "mock", object: "chat.completion.chunk", created: 1, model: "mock", choices: [{ index: 0, delta, finish_reason: finish }] });
  const pieces: object[] = [one({ role: "assistant", content: "" })];
  if (reply.words) pieces.push(one({ content: reply.words }));
  for (const [index, one_] of (reply.calls ?? []).entries()) {
    const values = typeof one_.with === "string" ? one_.with : JSON.stringify(one_.with);
    pieces.push(one({ tool_calls: [{ index, id: one_.id, type: "function", function: { name: one_.name, arguments: values } }] }));
  }
  pieces.push(one({}, reply.calls?.length ? "tool_calls" : "stop"));
  pieces.push({ id: "mock", object: "chat.completion.chunk", created: 1, model: "mock", choices: [], usage: { prompt_tokens: 50, completion_tokens: 5, total_tokens: 55 } });
  return pieces;
}

/** Start the scripted model; `asked` gives what it was sent that holds a token, in order. */
export function serve(port = 8091) {
  const sent: Sent[] = [];
  const server = Bun.serve({
    hostname: "127.0.0.1",
    port,
    idleTimeout: 60,
    routes: {
      "/v1/models": Response.json({ object: "list", data: [{ id: "mock", object: "model" }] }),
      "/v1/chat/completions": {
        POST: async (request) => {
          const text = await request.text();
          const body = JSON.parse(text) as Sent["body"];
          sent.push({ body, text });
          const data = [...frames(replyFor(body.messages)).map((piece) => JSON.stringify(piece)), "[DONE]"];
          return new Response(data.map((piece) => `data: ${piece}\n\n`).join(""), { headers: { "content-type": "text/event-stream" } });
        },
      },
    },
    fetch: () => new Response("not here", { status: 404 }),
  });
  return {
    asked: (words: string): Sent[] => {
      const token = words.match(/tok:[\w-]+/)![0];
      return sent.filter((one) => one.text.includes(token));
    },
    stop: () => server.stop(true),
  };
}

if (import.meta.main) {
  serve(Number(process.env.PORT ?? 8091));
  console.log("mcp scripted model on 8091");
}
