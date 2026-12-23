package dry.lane.domain;

import com.fasterxml.jackson.annotation.JsonValue;

/** native: commands run on this machine. embedded: the open chat page runs them in a small Linux. */
public enum Mode {
    NATIVE, EMBEDDED;

    @JsonValue
    public String word() { return name().toLowerCase(); }
}
