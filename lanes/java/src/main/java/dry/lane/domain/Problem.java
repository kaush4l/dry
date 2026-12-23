package dry.lane.domain;

/** Every error an API answers is this: one sentence and a code. */
public record Problem(String error, String code) {}
