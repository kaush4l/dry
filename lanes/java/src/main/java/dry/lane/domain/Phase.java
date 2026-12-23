package dry.lane.domain;

import com.fasterxml.jackson.annotation.JsonValue;
import java.util.List;

/** One stage of an engine's work. {@code tools} null means all of the engine's tools. */
public record Phase(String name, List<String> tools, Response response, String goal) {

    /** reply: the model may also just answer. call: every answer must call a tool. */
    public enum Response {
        REPLY, CALL;

        @JsonValue
        public String word() { return name().toLowerCase(); }
    }

    /** Whether the model is offered the tool here. goto-phase always is: it is how a phase is left. */
    public boolean has(String tool) { return tool.equals("goto-phase") || tools == null || tools.contains(tool); }
}
