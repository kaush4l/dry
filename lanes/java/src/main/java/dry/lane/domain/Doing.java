package dry.lane.domain;

import com.fasterxml.jackson.annotation.JsonValue;

/** What an instance is doing now, for a person to read. */
public record Doing(State state, String tool, String why, String next) {

    public enum State {
        WAITING, THINKING, WORKING, ASKING, STOPPED, FAILED, PAUSED;

        @JsonValue
        public String word() { return name().toLowerCase(); }
    }

    public static Doing of(State state) { return new Doing(state, null, null, null); }
}
