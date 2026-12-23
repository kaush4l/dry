// Who may call the web lane (CONTRACT section 11). Pure functions, no I/O.
// The server runs commands for the person, so a web page on another site
// must never be able to reach it through the browser.

const HOST_PATTERN = /^(localhost|127\.0\.0\.1)(:\d{1,5})?$/i;

/** True when the Host header names this machine: localhost or 127.0.0.1, any port. */
export function hostAllowed(host: string | null | undefined): boolean {
  if (!host) return false;
  return HOST_PATTERN.test(host);
}

/** The port in a Host header, or 80 when it has none. */
export function portOfHost(host: string | null | undefined): number {
  const match = host?.match(/:(\d{1,5})$/);
  return match ? Number(match[1]) : 80;
}

/**
 * True when there is no Origin (not a browser cross-site call), or the Origin is
 * exactly this server's own address or the usual dev port 3000. Exact string
 * comparison on purpose: parsing URLs invites tricks like localhost:3000@evil.com.
 */
export function originAllowed(origin: string | null | undefined, ownPort: number): boolean {
  if (origin === null || origin === undefined) return true;
  const allowed = [
    `http://localhost:${ownPort}`,
    `http://127.0.0.1:${ownPort}`,
    "http://localhost:3000",
    "http://127.0.0.1:3000",
  ];
  return allowed.includes(origin);
}
