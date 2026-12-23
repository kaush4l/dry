package dry.lane.domain;

import com.fasterxml.jackson.annotation.JsonValue;

/** run: go on by itself. step: wait before each model ask or tool, for following a run by hand. */
public enum Pace {
    RUN, STEP;

    @JsonValue
    public String word() { return name().toLowerCase(); }
}
