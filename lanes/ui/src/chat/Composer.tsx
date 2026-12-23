// The box at the bottom: say something, stop, shorten, pick the pace.
import { useState } from "react";
import type { Pace, Summary } from "../../contract";

export function Composer({ instance, onSay, onStop, onShorten, onPace }: {
  instance: Summary; onSay: (words: string) => Promise<void>; onStop: () => void; onShorten: () => void; onPace: (p: Pace) => void;
}) {
  const [text, setText] = useState("");
  const [sending, setSending] = useState(false);
  const d = instance.doing.state;
  const running = d === "thinking" || d === "working" || d === "asking" || d === "paused";
  const send = async () => {
    const words = text.trim();
    if (!words || sending) return;
    setSending(true);
    try { await onSay(words); setText(""); } catch { /* the page shows the problem; the words stay */ } finally { setSending(false); }
  };
  return (
    <form className="composer" onSubmit={(e) => { e.preventDefault(); void send(); }}>
      <label className="sr" htmlFor="say">Say something</label>
      <textarea id="say" rows={1} value={text} placeholder={running ? "Say more: it is held until this step is done" : "Say something"}
                onChange={(e) => setText(e.target.value)}
                onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); void send(); } }} />
      <div className="composer-bar">
        <button type="submit" className="btn primary" disabled={!text.trim() || sending}>Send</button>
        <button type="button" className="btn danger" onClick={onStop} disabled={!running}>Stop</button>
        <button type="button" className="btn" onClick={onShorten} title="Ask the model to write notes and drop the old turns">Shorten</button>
        <label className="pace">
          <span className="sr">Pace</span>
          <select value={instance.pace} aria-label="Pace" onChange={(e) => onPace(e.target.value as Pace)}>
            <option value="run">Run on its own</option>
            <option value="step">One step at a time</option>
          </select>
        </label>
        <span className="muted hint">Enter sends, Shift+Enter is a new line</span>
      </div>
    </form>
  );
}
