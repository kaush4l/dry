package dry.lane.domain;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/** What the model is told about one tool; {@code takes} is a JSON Schema object. */
public record Card(String name, String about, Map<String, Object> takes, boolean asks) {

    /** One value a tool takes, all of them text. */
    public record Takes(String name, String about, boolean required) {}

    /** A card for a tool whose values are all text. */
    public static Card ofText(String name, String about, boolean asks, List<Takes> values) {
        Map<String, Object> properties = new LinkedHashMap<>();
        List<String> required = new ArrayList<>();
        for (Takes one : values) {
            properties.put(one.name(), Map.of("type", "string", "description", one.about()));
            if (one.required()) required.add(one.name());
        }
        var takes = new LinkedHashMap<String, Object>();
        takes.put("type", "object");
        takes.put("properties", properties);
        takes.put("required", required);
        return new Card(name, about, takes, asks);
    }

    /** Names of the values that must be given. */
    public List<String> required() {
        return takes.get("required") instanceof List<?> list ? list.stream().map(String::valueOf).toList() : List.of();
    }

    /** Why a call cannot be given to this tool, or null: not an object, or a needed value is missing. */
    public String refuses(Object with) {
        if (!(with instanceof Map<?, ?> given)) {
            return name + ": its values must be a JSON object, a value for each name.";
        }
        List<String> missing = required().stream().filter(one -> given.get(one) == null).toList();
        return missing.isEmpty() ? null : name + ": it needs " + String.join(", ", missing) + ".";
    }
}
