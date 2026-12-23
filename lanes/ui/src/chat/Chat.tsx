// The left side of an instance: conversation, what needs the person, composer.
import { useState } from "react";
import { ApiError, type Client, type Run, type Growing, type Summary } from "../../contract";
import { Composer } from "./Composer";
import { Transcript } from "./Transcript";

/** Plain words for what the paused instance will do next. */
export function nextWords(instance: Summary, run: Run): string {
  const d = instance.doing;
  if (d.next === "model") return "Next: ask the model.";
  const waiting = run.turns.find((t) => t.kind === "tool" && t.came_back === null);
  const name = waiting && waiting.kind === "tool" ? waiting.call.name : d.tool;
  return name ? `Next: run ${name}.` : "Next: run the tool.";
}

export function Chat({ client, instance, run, growing }: { client: Client; instance: Summary; run: Run; growing: Growing | null }) {
  const [problem, setProblem] = useState<string | null>(null);
  const id = instance.id;
  const act = (f: () => Promise<unknown>) => f().then(() => setProblem(null), (e: unknown) => {
    setProblem(e instanceof ApiError ? e.message : "That did not work.");
    throw e;
  });
  const quiet = (f: () => Promise<unknown>) => act(f).catch(() => undefined);
  const d = instance.doing;
  return (
    <div className="chat">
      <Transcript run={run} instance={instance} growing={growing} onAllow={(c, yes) => void quiet(() => client.allow(id, c, yes))} />
      <div className="chat-status" aria-live="polite">
        {instance.held > 0 && <p className="muted">{instance.held} of your messages {instance.held === 1 ? "is" : "are"} held until this step is done.</p>}
        {d.state === "failed" && (
          <div className="banner bad" role="alert">
            <p>{d.why ?? "The step failed."}</p>
            <button className="btn small" onClick={() => void quiet(() => client.again(id))}>Try again</button>
          </div>
        )}
        {d.state === "paused" && (
          <div className="banner warm">
            <p>{nextWords(instance, run)}</p>
            <button className="btn warm" onClick={() => void quiet(() => client.step(id))}>Do this step</button>
          </div>
        )}
        {d.state === "working" && instance.mode === "embedded" && <p className="muted">Waiting for this page to run {d.tool} in the small Linux.</p>}
        {problem && <p className="bad" role="alert">{problem}</p>}
      </div>
      <Composer instance={instance} onSay={(w) => act(() => client.say(id, w))}
                onStop={() => void quiet(() => client.stop(id))} onShorten={() => void quiet(() => client.shorten(id))}
                onPace={(p) => void quiet(() => client.setPace(id, p))} />
    </div>
  );
}
