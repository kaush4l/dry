import { useState } from "react";
import type { Prompt } from "../../contract.ts";
import { pretty } from "./hooks.ts";

/** The exact prompt sent to the model, collapsible, with a copy button. */
export function PromptBlock({ prompt }: { prompt: Prompt }) {
  const [copied, setCopied] = useState<"no" | "yes" | "failed">("no");
  const copy = () => {
    navigator.clipboard.writeText(pretty(prompt)).then(
      () => { setCopied("yes"); setTimeout(() => setCopied("no"), 1600); },
      () => setCopied("failed"),
    );
  };
  return (
    <section className="wv-prompt" aria-label="The exact prompt">
      <details>
        <summary>
          The exact prompt <span className="faint">({prompt.messages.length} messages, {prompt.tools.length} tools{prompt.must_call ? ", must call" : ""})</span>
        </summary>
        <div className="wv-promptbody">
          <h4>System</h4>
          <pre>{prompt.system || "(empty)"}</pre>
          <h4>Messages</h4>
          {prompt.messages.length === 0 && <p className="muted">None.</p>}
          {prompt.messages.map((m, i) => (
            <div key={i} className={`wv-msg wv-role-${m.role}`}>
              <span className="chip">{m.role}{m.call_id ? ` · ${m.call_id}` : ""}</span>
              <pre>{m.content || "(no words)"}</pre>
              {m.calls.map((c) => <pre key={c.id} className="wv-callbox">{`${c.name}(${pretty(c.with)})`}</pre>)}
            </div>
          ))}
          <h4>Tools</h4>
          <p className="mono">{prompt.tools.length ? prompt.tools.map((t) => t.name).join(", ") : "none"}</p>
          <h4>Must call a tool</h4>
          <p className="mono">{String(prompt.must_call)}</p>
        </div>
      </details>
      <button type="button" className="btn small" onClick={copy}>
        {copied === "yes" ? "Copied" : copied === "failed" ? "Copy failed" : "Copy prompt"}
      </button>
    </section>
  );
}
