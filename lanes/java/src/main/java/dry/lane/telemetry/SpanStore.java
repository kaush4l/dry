package dry.lane.telemetry;

import dry.lane.domain.*;
import io.opentelemetry.api.trace.StatusCode;
import io.opentelemetry.sdk.common.CompletableResultCode;
import io.opentelemetry.sdk.trace.data.SpanData;
import io.opentelemetry.sdk.trace.export.SpanExporter;
import java.time.Instant;
import java.util.ArrayDeque;
import java.util.Collection;
import java.util.Comparator;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.stream.Collectors;

/**
 * Keeps the newest 5000 ended spans in memory, for GET /v1/traces. Registered as a span exporter of the
 * tracer provider, so every span that ends anywhere in the lane lands here.
 */
public final class SpanStore implements SpanExporter {
    private static final int MOST_KEPT = 5000;
    private final ArrayDeque<SpanData> ended = new ArrayDeque<>();

    @Override
    public synchronized CompletableResultCode export(Collection<SpanData> spans) {
        for (SpanData span : spans) ended.addLast(span);
        while (ended.size() > MOST_KEPT) ended.removeFirst();
        return CompletableResultCode.ofSuccess();
    }

    @Override
    public CompletableResultCode flush() { return CompletableResultCode.ofSuccess(); }

    @Override
    public CompletableResultCode shutdown() { return CompletableResultCode.ofSuccess(); }

    /** The traces, newest first. */
    public synchronized List<Trace> traces(int limit) {
        Map<String, List<SpanData>> byTrace = ended.stream().collect(Collectors.groupingBy(SpanData::getTraceId, LinkedHashMap::new, Collectors.toList()));
        return byTrace.values().stream().map(SpanStore::trace)
                .sorted(Comparator.comparing(Trace::start).reversed()).limit(limit).toList();
    }

    /** The spans of one trace, by start. */
    public synchronized List<Span> spans(String traceId) {
        return ended.stream().filter(span -> span.getTraceId().equals(traceId))
                .sorted(Comparator.comparingLong(SpanData::getStartEpochNanos)).map(SpanStore::span).toList();
    }

    /** The trace's name is its root span's: the one whose parent is not in the trace (the first, if several). */
    private static Trace trace(List<SpanData> spans) {
        Set<String> ids = spans.stream().map(SpanData::getSpanId).collect(Collectors.toCollection(HashSet::new));
        SpanData root = spans.stream().filter(span -> !ids.contains(span.getParentSpanId()))
                .min(Comparator.comparingLong(SpanData::getStartEpochNanos)).orElse(spans.getFirst());
        long start = spans.stream().mapToLong(SpanData::getStartEpochNanos).min().orElse(0);
        long end = spans.stream().mapToLong(SpanData::getEndEpochNanos).max().orElse(0);
        boolean failed = spans.stream().anyMatch(span -> span.getStatus().getStatusCode() == StatusCode.ERROR);
        return new Trace(root.getTraceId(), root.getName(), iso(start), (end - start) / 1e6, spans.size(), failed);
    }

    private static Span span(SpanData data) {
        String parent = data.getParentSpanContext().isValid() ? data.getParentSpanId() : null;
        Span.Kind kind = switch (data.getKind()) {
            case SERVER -> Span.Kind.SERVER;
            case CLIENT -> Span.Kind.CLIENT;
            default -> Span.Kind.INTERNAL;
        };
        Map<String, Object> attributes = new LinkedHashMap<>();
        data.getAttributes().forEach((key, value) -> attributes.put(key.getKey(), value));
        return new Span(data.getTraceId(), data.getSpanId(), parent, data.getName(), kind, iso(data.getStartEpochNanos()),
                (data.getEndEpochNanos() - data.getStartEpochNanos()) / 1e6,
                data.getStatus().getStatusCode() == StatusCode.ERROR, attributes);
    }

    private static String iso(long epochNanos) { return Instant.ofEpochSecond(0, epochNanos).toString(); }
}
