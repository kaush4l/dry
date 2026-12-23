package dry.lane.domain;

import tools.jackson.databind.PropertyNamingStrategies;
import tools.jackson.databind.json.JsonMapper;

/**
 * The one JSON mapper of the lane: snake_case names, every field written (nulls too). The engine
 * uses it to count a run's size; the API and the files on disk use the very same one.
 */
public final class Json {
    public static final JsonMapper MAPPER = JsonMapper.builder()
            .propertyNamingStrategy(PropertyNamingStrategies.SNAKE_CASE)
            .build();

    private Json() {}

    public static String compact(Object value) { return MAPPER.writeValueAsString(value); }
}
