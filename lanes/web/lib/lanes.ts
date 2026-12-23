// The three backends the web lane forwards to. Each listens on 127.0.0.1.
// An environment variable (JAVA_LANE, PYTHON_LANE, BUN_LANE) can move one:
// its value is a full address (http://127.0.0.1:9000) or just a port (9000).

const DEFAULT_PORTS: Record<string, number> = { java: 8081, python: 8082, bun: 8083 };

export const LANE_NAMES = Object.keys(DEFAULT_PORTS);

/** The base address of a lane without a trailing slash, or null for an unknown name. */
export function laneUrl(name: string): string | null {
  if (!Object.hasOwn(DEFAULT_PORTS, name)) return null;
  const override = process.env[`${name.toUpperCase()}_LANE`]?.trim();
  if (override) {
    if (/^\d+$/.test(override)) return `http://127.0.0.1:${override}`;
    return override.replace(/\/+$/, "");
  }
  return `http://127.0.0.1:${DEFAULT_PORTS[name]}`;
}

/**
 * Splits `/lane/{name}/rest` into the decoded lane name and the rest as the browser
 * wrote it (still percent-encoded). The name is cut by its raw segment, so `%6aava`
 * (java) does not shift the path; the rest always starts with "/".
 */
export function splitLanePath(pathname: string): { lane: string; path: string } | null {
  const m = /^\/lane\/([^/]+)(\/.*)?$/.exec(pathname);
  if (!m) return null;
  let lane = m[1]!;
  try { lane = decodeURIComponent(lane); } catch { /* a bad escape is not a lane: the lookup says 404 */ }
  return { lane, path: m[2] ?? "/" };
}
