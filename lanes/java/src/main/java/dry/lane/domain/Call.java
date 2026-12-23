package dry.lane.domain;

/**
 * One tool call the model asked for. {@code with} is any JSON: a Map when the model behaved,
 * otherwise whatever it sent (text that was not JSON stays that text).
 */
public record Call(String id, String name, Object with) {}
