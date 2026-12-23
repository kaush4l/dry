package dry.lane.domain;

/**
 * What a run waits for. Only the host does anything about it. {@code notes} says the model is
 * asked for notes (no artifacts go with that question).
 */
public sealed interface Want {
    record Model(Prompt prompt, boolean notes) implements Want {}

    record Person(Call call) implements Want {}

    record Tool(Call call) implements Want {}

    record Nothing() implements Want {}
}
