package dry.lane.domain;

import com.fasterxml.jackson.annotation.JsonProperty;
import java.util.List;

/** One message of a prompt. role is user, assistant or tool; callId is for tool messages only. */
public record Message(String role, String content, List<Call> calls, @JsonProperty("call_id") String callId) {
    public static Message user(String content) { return new Message("user", content, List.of(), null); }
}
