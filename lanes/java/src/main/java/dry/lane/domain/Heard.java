package dry.lane.domain;

import com.fasterxml.jackson.annotation.JsonProperty;
import com.fasterxml.jackson.annotation.JsonSubTypes;
import com.fasterxml.jackson.annotation.JsonTypeInfo;
import io.swagger.v3.oas.annotations.media.Schema;
import java.util.List;

/** Everything a run can be told. {@code Agent.hear(run, heard)} gives the next run. */
@JsonTypeInfo(use = JsonTypeInfo.Id.NAME, include = JsonTypeInfo.As.EXISTING_PROPERTY, property = "kind")
@JsonSubTypes({
    @JsonSubTypes.Type(value = Heard.Said.class, name = "said"),
    @JsonSubTypes.Type(value = Heard.Replied.class, name = "replied"),
    @JsonSubTypes.Type(value = Heard.Allowed.class, name = "allowed"),
    @JsonSubTypes.Type(value = Heard.CameBack.class, name = "came_back"),
    @JsonSubTypes.Type(value = Heard.Shorten.class, name = "shorten"),
    @JsonSubTypes.Type(value = Heard.Stopped.class, name = "stopped")})
@Schema(name = "Heard", discriminatorProperty = "kind",
        oneOf = {Heard.Said.class, Heard.Replied.class, Heard.Allowed.class, Heard.CameBack.class, Heard.Shorten.class,
                Heard.Stopped.class})
public sealed interface Heard {

    /** The word used in logs and span attributes: said, replied, allowed, came_back, shorten, stopped. */
    @JsonProperty("kind")
    default String kind() {
        return switch (this) {
            case Said s -> "said";
            case Replied r -> "replied";
            case Allowed a -> "allowed";
            case CameBack c -> "came_back";
            case Shorten s -> "shorten";
            case Stopped s -> "stopped";
        };
    }

    @Schema(name = "Said")
    record Said(String words) implements Heard {}

    @Schema(name = "Replied")
    record Replied(String words, String thought, List<Call> calls, Used used) implements Heard {}

    @Schema(name = "Allowed")
    record Allowed(boolean yes) implements Heard {}

    @Schema(name = "CameBackHeard")
    record CameBack(String words, boolean failed) implements Heard {}

    @Schema(name = "ShortenHeard")
    record Shorten() implements Heard {}

    @Schema(name = "StoppedHeard")
    record Stopped() implements Heard {}
}
