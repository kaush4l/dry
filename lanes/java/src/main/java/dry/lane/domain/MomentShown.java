package dry.lane.domain;

import com.fasterxml.jackson.annotation.JsonProperty;

/** A moment with the run on both sides of it and the exact prompt, when the model was asked. */
public record MomentShown(Moment moment, @JsonProperty("run_before") Run runBefore, @JsonProperty("run_after") Run runAfter, Prompt asked) {}
