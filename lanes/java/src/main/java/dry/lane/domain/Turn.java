package dry.lane.domain;

import com.fasterxml.jackson.annotation.JsonProperty;
import com.fasterxml.jackson.annotation.JsonProperty;
import com.fasterxml.jackson.annotation.JsonSubTypes;
import com.fasterxml.jackson.annotation.JsonTypeInfo;
import io.swagger.v3.oas.annotations.media.Schema;
import java.util.List;

/**
 * One thing that happened in a run. A run is only a list of these, so any saved run can be
 * replayed. The four kinds are nested here so a reader sees them side by side.
 */
@JsonTypeInfo(use = JsonTypeInfo.Id.NAME, include = JsonTypeInfo.As.EXISTING_PROPERTY, property = "kind")
@JsonSubTypes({
    @JsonSubTypes.Type(value = Turn.Person.class, name = "person"),
    @JsonSubTypes.Type(value = Turn.Model.class, name = "model"),
    @JsonSubTypes.Type(value = Turn.Tool.class, name = "tool"),
    @JsonSubTypes.Type(value = Turn.Notes.class, name = "notes")})
@Schema(name = "Turn", discriminatorProperty = "kind",
        oneOf = {Turn.Person.class, Turn.Model.class, Turn.Tool.class, Turn.Notes.class})
public sealed interface Turn {

    /** The discriminator: written as an ordinary property, so the OpenAPI document lists it in every kind. */
    @JsonProperty("kind")
    default String kind() {
        return switch (this) {
            case Person p -> "person";
            case Model m -> "model";
            case Tool t -> "tool";
            case Notes n -> "notes";
        };
    }

    /** The person said something. */
    @Schema(name = "PersonTurn")
    record Person(String words) implements Turn {}

    /** The model answered: words, a thought, and the calls it asked for. */
    @Schema(name = "ModelTurn")
    record Model(String words, String thought, List<Call> calls, Used used) implements Turn {}

    /** One step: a call, whether the person allowed it, and what came back (null while it waits). */
    @Schema(name = "ToolTurn")
    record Tool(Call call, Boolean allowed, @JsonProperty("came_back") String cameBack, boolean failed) implements Turn {
        public boolean waits() { return cameBack == null; }

        public Tool withAllowed(boolean yes) { return new Tool(call, yes, cameBack, failed); }

        public Tool closed(String words, boolean failedNow) { return new Tool(call, allowed, words, failedNow); }
    }

    /** The model's own notes, written when the run grew too long; the model carries on from them. */
    @Schema(name = "NotesTurn")
    record Notes(String words, String asked, Used used) implements Turn {}
}
