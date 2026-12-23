package dry.lane.telemetry;

import io.opentelemetry.api.OpenTelemetry;
import io.opentelemetry.api.common.AttributeKey;
import io.opentelemetry.api.common.Attributes;
import io.opentelemetry.api.trace.Tracer;
import io.opentelemetry.api.trace.propagation.W3CTraceContextPropagator;
import io.opentelemetry.context.propagation.ContextPropagators;
import io.opentelemetry.exporter.otlp.http.trace.OtlpHttpSpanExporter;
import io.opentelemetry.sdk.OpenTelemetrySdk;
import io.opentelemetry.sdk.resources.Resource;
import io.opentelemetry.sdk.trace.SdkTracerProvider;
import io.opentelemetry.sdk.trace.export.BatchSpanProcessor;
import io.opentelemetry.sdk.trace.export.SimpleSpanProcessor;
import java.time.Duration;

/**
 * OpenTelemetry set up by hand, so the whole tracing story is one short class: service dry-java, spans kept
 * in memory ({@link SpanStore}) and, when OTEL_EXPORTER_OTLP_ENDPOINT is set, sent by OTLP over HTTP.
 * The exporter logs its own failures and never throws into the app.
 */
public final class Telemetry {
    private final OpenTelemetrySdk sdk;
    private final SpanStore store = new SpanStore();

    public Telemetry(String otlpEndpoint) {
        var provider = SdkTracerProvider.builder()
                .setResource(Resource.create(Attributes.of(AttributeKey.stringKey("service.name"), "dry-java")))
                .addSpanProcessor(SimpleSpanProcessor.create(store));
        if (otlpEndpoint != null && !otlpEndpoint.isBlank()) {
            var exporter = OtlpHttpSpanExporter.builder()
                    .setEndpoint(otlpEndpoint.replaceAll("/+$", "") + "/v1/traces").build();
            provider.addSpanProcessor(BatchSpanProcessor.builder(exporter).setScheduleDelay(Duration.ofSeconds(1)).build());
        }
        sdk = OpenTelemetrySdk.builder().setTracerProvider(provider.build())
                .setPropagators(ContextPropagators.create(W3CTraceContextPropagator.getInstance())).build();
    }

    public Tracer tracer() { return sdk.getTracer("dry.lane"); }

    public OpenTelemetry openTelemetry() { return sdk; }

    public SpanStore store() { return store; }

    /** Sends what is still waiting; called when the app stops. */
    public void close() { sdk.close(); }
}
