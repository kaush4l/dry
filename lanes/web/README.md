# dry web: the chat page in front of any lane

Next.js 16 (App Router, Turbopack) on `127.0.0.1:3000`. The page itself is `@dry/ui` (`../ui`, plain React and CSS, also used by the Bun lane). This server only adds the proxy `/lane/{java|python|bun}/...`.

## Run
```text
bun install                 # in lanes/
cd web && bun run dev       # http://127.0.0.1:3000   (bun run build && bun run start for production)
bun test                    # proxy checks (lib/guard.test.ts); in ../ui: bun test and bunx tsc --noEmit
bun ../conformance/check.ts web   # needs a lane and the mock model running (WEB_LANE=python picks the lane)
```
Backends are found at 8081, 8082, 8083; change with `JAVA_LANE`, `PYTHON_LANE`, `BUN_LANE` (a port or a URL). `OTEL_EXPORTER_OTLP_ENDPOINT` turns on trace export (service `dry-web`).

## Where things are
| what | where |
|---|---|
| proxy (streams, 502 `lane_down`, 404 lane) | `app/lane/[lane]/[...path]/route.ts` |
| Host and Origin check (section 11) | `lib/guard.ts` |
| lane ports | `lib/lanes.ts` |
| server span and `traceparent` | `lib/trace.ts`, `instrumentation.ts` |
| COOP/COEP headers, `@dry/ui` transpiling | `next.config.ts` |
| unkernel files under `/unkernel/` | `public/unkernel` (symlink to `../unkernel-web`) |
| the page | `../ui/App.tsx`; pages in `../ui/src/pages`, chat in `../ui/src/chat`, work view in `../ui/src/work` |
| the types and the fetch client | `../ui/contract.ts` |
| events store | `../ui/src/store.ts` |
| tools of embedded instances, run in the browser | `../ui/src/kernel.ts` |

## Debug
- Page blank or "Not running" tiles: `curl 127.0.0.1:3000/lane/java/v1/hello`. 502 `lane_down` means the lane is off.
- Embedded instance stuck on `working`: open its page (the page does the tool); the line under the title says if the small Linux is starting or failed. The page must be cross-origin isolated (`crossOriginIsolated` is true in the console).
- Follow one step: Work view, Steps, choose it; Trace shows its spans. The same trace id is in the backend log line.
