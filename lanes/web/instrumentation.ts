// Next calls register() once at server start. The tracer only works in the Node
// runtime (the OTLP exporter needs Node), so the edge runtime is skipped.
export async function register(): Promise<void> {
  if (process.env.NEXT_RUNTIME !== "nodejs") return;
  const { initTracing } = await import("./lib/trace");
  initTracing();
}
