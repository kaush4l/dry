package dry.lane.domain;

/**
 * Where the model is and how it is asked: read once from the file DRY_MODEL_FILE names (section 16.6).
 * {@code address} and {@code model} are "" for a command, {@code command} is "" for the others.
 * {@code limitKey} is the key the file wrote the answer limit under (or the API's first); {@code holds} (tokens
 * the model keeps in view) may be null; {@code key} names an environment variable with the API key.
 */
public record Endpoint(String about, Api api, String address, String model, String command, int limit, String limitKey,
                       Integer holds, String key) {}
