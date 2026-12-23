package dry.lane.domain;

import java.util.List;
import java.util.stream.Collectors;

/** The model APIs a lane speaks (section 16), and the answer-limit keys an endpoint file may use for each. */
public enum Api {
    CHAT("chat", "max_tokens", "max_completion_tokens"),
    MESSAGES("messages", "max_tokens"),
    RESPONSES("responses", "max_output_tokens"),
    COMMAND("command", "max_tokens");

    private final String word;
    private final List<String> limitKeys;

    Api(String word, String... limitKeys) {
        this.word = word;
        this.limitKeys = List.of(limitKeys);
    }

    public String word() { return word; }

    /** The first one is what the request sends when the file says none. */
    public List<String> limitKeys() { return limitKeys; }

    /** As a sentence says them: `max_tokens` or `max_completion_tokens`. */
    public String limitKeysText() {
        return limitKeys.stream().map(key -> "`" + key + "`").collect(Collectors.joining(" or "));
    }

    /** The API a file calls by this word, or null. */
    public static Api named(String word) {
        for (Api api : values()) if (api.word.equals(word)) return api;
        return null;
    }
}
