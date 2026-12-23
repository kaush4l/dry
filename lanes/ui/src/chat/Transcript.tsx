// The run as a conversation: person and model words, thoughts folded, tool
// cards, and the words growing live.
import { useEffect, useRef } from "react";
import type { Growing, Run, Summary } from "../../contract";
import { Markdown } from "../markdown";
import { ToolCard } from "./ToolCard";

export function Transcript({ run, instance, growing, onAllow }: {
  run: Run; instance: Summary; growing: Growing | null; onAllow: (call: string, yes: boolean) => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const stick = useRef(true);
  const top = useRef(0);
  const busy = ["thinking", "working", "asking", "paused"].includes(instance.doing.state);
  // Follow the end while the person has not scrolled up to read. A scroll event
  // comes a frame late, when more may have been added below: so being away from
  // the end is not enough, only moving up is the person's doing.
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    if (stick.current) el.scrollTop = el.scrollHeight;
    top.current = el.scrollTop;
  });
  function scrolled(el: HTMLDivElement) {
    if (el.scrollHeight - el.scrollTop - el.clientHeight < 80) stick.current = true;
    else if (el.scrollTop < top.current) stick.current = false;
    top.current = el.scrollTop;
  }

  return (
    <div className="transcript" ref={box} role="log" aria-live="polite" aria-label="Conversation"
         onScroll={(e) => scrolled(e.currentTarget)}>
      {run.turns.length === 0 && !growing && <p className="empty">Nothing said yet. Write below to start.</p>}
      {run.turns.map((t, i) => {
        if (t.kind === "person") return <div key={i} className="bubble me"><Markdown text={t.words} /></div>;
        if (t.kind === "model") return (
          <div key={i} className="bubble ai">
            {t.thought && <details className="thought"><summary>Thoughts</summary><pre>{t.thought}</pre></details>}
            {t.words && <Markdown text={t.words} />}
            {!t.words && t.calls.length > 0 && <p className="muted">Calls {t.calls.map((c) => c.name).join(", ")}</p>}
          </div>
        );
        if (t.kind === "notes") return (
          <details key={i} className="notes"><summary>Notes that shortened the run</summary><Markdown text={t.words} /></details>
        );
        return <ToolCard key={i} turn={t} running={busy && !run.stopped}
                         asking={instance.asks?.id === t.call.id && t.allowed === null}
                         onAllow={(yes) => onAllow(t.call.id, yes)} />;
      })}
      {growing && (growing.words || growing.thought || growing.calls.length > 0) && (
        <div className="bubble ai live" aria-label="The model is writing">
          {growing.thought && <details className="thought" open><summary>Thinking</summary><pre>{growing.thought}</pre></details>}
          {growing.words && <Markdown text={growing.words} />}
          {growing.calls.length > 0 && <p className="muted">Calling {growing.calls.join(", ")}…</p>}
          <span className="caret" aria-hidden="true" />
        </div>
      )}
      {instance.doing.state === "thinking" && !growing && <div className="bubble ai live"><span className="muted">The model is thinking</span><span className="caret" aria-hidden="true" /></div>}
    </div>
  );
}
