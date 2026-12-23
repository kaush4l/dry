// Markdown to React elements. Only React text nodes are made, never HTML,
// so what the model writes cannot add markup or scripts. Links keep http(s) only.
import { Fragment, type ReactNode } from "react";

const INLINE = /(`[^`]+`)|(\*\*[^*]+\*\*)|(\*[^*\s][^*]*\*)|(\[[^\]]+\]\([^)\s]+\))/g;

export function inline(text: string): ReactNode[] {
  const out: ReactNode[] = [];
  let last = 0, n = 0;
  for (const m of text.matchAll(INLINE)) {
    if (m.index > last) out.push(text.slice(last, m.index));
    const t = m[0], key = n++;
    if (m[1]) out.push(<code key={key}>{t.slice(1, -1)}</code>);
    else if (m[2]) out.push(<strong key={key}>{inline(t.slice(2, -2))}</strong>);
    else if (m[3]) out.push(<em key={key}>{inline(t.slice(1, -1))}</em>);
    else {
      const [, label, url] = /^\[([^\]]+)\]\(([^)]+)\)$/.exec(t) ?? [];
      out.push(url && /^https?:\/\//i.test(url)
        ? <a key={key} href={url} target="_blank" rel="noreferrer noopener">{label}</a> : t);
    }
    last = m.index + t.length;
  }
  if (last < text.length) out.push(text.slice(last));
  return out;
}

export function Markdown({ text }: { text: string }) {
  const lines = text.replace(/\r\n/g, "\n").split("\n");
  const blocks: ReactNode[] = [];
  let i = 0;
  const starts = (l: string) => /^(```|#{1,4}\s|\s*[-*]\s|\s*\d+[.)]\s|>\s?)/.test(l);
  while (i < lines.length) {
    const line = lines[i]!;
    const key = blocks.length;
    if (!line.trim()) { i++; continue; }
    if (line.startsWith("```")) {
      const code: string[] = [];
      for (i++; i < lines.length && !lines[i]!.startsWith("```"); i++) code.push(lines[i]!);
      i++; // the closing fence (or the end: a growing answer may not have it yet)
      blocks.push(<pre key={key} className="md-code"><code>{code.join("\n")}</code></pre>);
    } else if (/^#{1,4}\s/.test(line)) {
      blocks.push(<p key={key} className="md-h">{inline(line.replace(/^#{1,4}\s+/, ""))}</p>);
      i++;
    } else if (/^\s*([-*]|\d+[.)])\s/.test(line)) {
      const ordered = /^\s*\d/.test(line), items: string[] = [];
      for (; i < lines.length && /^\s*([-*]|\d+[.)])\s/.test(lines[i]!); i++) items.push(lines[i]!.replace(/^\s*([-*]|\d+[.)])\s+/, ""));
      const li = items.map((t, k) => <li key={k}>{inline(t)}</li>);
      blocks.push(ordered ? <ol key={key}>{li}</ol> : <ul key={key}>{li}</ul>);
    } else if (line.startsWith(">")) {
      const q: string[] = [];
      for (; i < lines.length && lines[i]!.startsWith(">"); i++) q.push(lines[i]!.replace(/^>\s?/, ""));
      blocks.push(<blockquote key={key}>{inline(q.join(" "))}</blockquote>);
    } else {
      const para: string[] = [];
      for (; i < lines.length && lines[i]!.trim() && (para.length === 0 || !starts(lines[i]!)); i++) para.push(lines[i]!);
      blocks.push(<p key={key}>{para.map((t, k) => <Fragment key={k}>{k > 0 && <br />}{inline(t)}</Fragment>)}</p>);
    }
  }
  return <div className="md">{blocks}</div>;
}
