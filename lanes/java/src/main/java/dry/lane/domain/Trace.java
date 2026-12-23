package dry.lane.domain;

import com.fasterxml.jackson.annotation.JsonProperty;
/** One trace in a list. */
public record Trace(@JsonProperty("trace_id") String traceId, String name, String start, double ms, int spans, boolean failed) {}
