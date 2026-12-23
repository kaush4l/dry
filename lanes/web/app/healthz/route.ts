// Liveness check for the web lane itself.
export const dynamic = "force-dynamic";

export function GET(): Response {
  return Response.json({ ok: true });
}
