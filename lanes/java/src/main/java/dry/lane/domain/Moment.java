package dry.lane.domain;

import com.fasterxml.jackson.annotation.JsonProperty;
/** One recorded hear: what was heard, what the run waited for before and after, and how long it took. */
public record Moment(int seq, String at, Heard heard, String before, String after, @JsonProperty("turns_before") int turnsBefore,
                     @JsonProperty("turns_after") int turnsAfter, String phase, long ms, @JsonProperty("trace_id") String traceId, @JsonProperty("span_id") String spanId) {}
