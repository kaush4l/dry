package dry.lane.domain;

import com.fasterxml.jackson.annotation.JsonProperty;
import java.util.List;

/** Exactly what the model is asked: the system text, the messages and the tools it may call. */
public record Prompt(String system, List<Message> messages, List<Card> tools, @JsonProperty("must_call") boolean mustCall) {}
