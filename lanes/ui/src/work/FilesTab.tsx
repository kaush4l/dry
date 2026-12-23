import { useEffect, useState } from "react";
import type { Client, Summary } from "../../contract.ts";
import { useLoad } from "./hooks.ts";

function group(paths: string[]) {
  const art = paths.filter((p) => p.startsWith("artifacts/")).sort();
  const work = paths.filter((p) => !p.startsWith("artifacts/")).sort();
  return [{ title: "Artifacts", paths: art }, { title: "Work folder", paths: work }].filter((g) => g.paths.length > 0);
}

export function FilesTab({ client, instance }: { client: Client; instance: Summary }) {
  const id = instance.id;
  const { data, error, loading, reload } = useLoad(() => client.files(id), `${id}|${instance.version}`, 400, id);
  const [pick, setPick] = useState<string | null>(null);
  const files = data?.files ?? {};
  const paths = Object.keys(files);
  useEffect(() => { setPick(null); }, [id]);
  const open = pick !== null && pick in files ? pick : (group(paths)[0]?.paths[0] ?? null);

  return (
    <div className="wv-files">
      <div className="wv-bar">
        <button type="button" className="btn small" onClick={reload} disabled={loading}>{loading ? "Loading…" : "Refresh"}</button>
        <span className="muted">{paths.length} {paths.length === 1 ? "file" : "files"}</span>
      </div>
      {error && <p className="wv-error" role="alert">{error}</p>}
      {!error && !loading && paths.length === 0 && (
        <p className="muted wv-empty">No files yet. The engine's notes and artifacts show here once it writes them.</p>
      )}
      {paths.length > 0 && (
        <div className="wv-fpanes">
          <nav aria-label="Files" className="wv-flist">
            {group(paths).map((g) => (
              <section key={g.title}>
                <h4>{g.title}</h4>
                <ul>
                  {g.paths.map((p) => (
                    <li key={p}>
                      <button type="button" className={`wv-file${p === open ? " is-on" : ""}`} aria-current={p === open ? "true" : undefined} onClick={() => setPick(p)}>
                        <span className="mono">{p}</span>
                      </button>
                    </li>
                  ))}
                </ul>
              </section>
            ))}
          </nav>
          <div className="wv-fview">
            {open !== null && (
              <>
                <h4 className="mono">{open}</h4>
                <pre className="wv-code" tabIndex={0} aria-label={`Content of ${open}`}>{files[open] || "(empty file)"}</pre>
              </>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
