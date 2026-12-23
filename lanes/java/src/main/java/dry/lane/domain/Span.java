package dry.lane.domain;

import com.fasterxml.jackson.annotation.JsonProperty;
import com.fasterxml.jackson.annotation.JsonValue;
import java.util.Map;

/** One finished span of a trace. */
public record Span(@JsonProperty("trace_id") String traceId, @JsonProperty("span_id") String spanId, @JsonProperty("parent_id") String parentId, String name, Kind kind, String start,
                   double ms, boolean failed, Map<String, Object> attributes) {

    public enum Kind {
        SERVER, CLIENT, INTERNAL;

        @JsonValue
        public String word() { return name().toLowerCase(); }
    }
}
