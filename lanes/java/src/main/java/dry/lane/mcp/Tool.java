package dry.lane.mcp;

import dry.lane.domain.Card;
import dry.lane.domain.Json;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import tools.jackson.databind.JsonNode;

/** One tool a server lists, as `tools/list` describes it: its name there, its description and the schema of what it takes. */
public record Tool(String name, String description, Map<String, Object> inputSchema) {
    static final int MOST_ABOUT = 500;
    static final int MOST_ABOUT_AN_ARGUMENT = 300;

    /** The tools of one `tools/list` result. One without a name (or an empty one) is left out; a schema that is no object means "takes nothing". */
    static List<Tool> listed(JsonNode result) {
        List<Tool> tools = new ArrayList<>();
        for (JsonNode one : result.path("tools")) {
            String name = one.path("name").asString("");
            if (name.isEmpty()) continue;
            Map<String, Object> schema = one.path("inputSchema").isObject() ? asMap(one.path("inputSchema")) : takesNothing();
            tools.add(new Tool(name, one.path("description").asString(""), schema));
        }
        return tools;
    }

    /** What the model is shown: the same card dry's own tools have, named {@code server.tool} (17.4). */
    public Card card(String server) {
        String about = description.isBlank()
                ? "The tool " + name + " of the MCP server " + server + ". Its server says nothing more about it."
                : cut(description.trim(), MOST_ABOUT);
        Map<String, Object> takes = new LinkedHashMap<>(inputSchema);
        if (takes.get("properties") instanceof Map<?, ?> properties) {
            Map<String, Object> shortened = new LinkedHashMap<>();
            properties.forEach((key, value) -> shortened.put(String.valueOf(key), shorterArgument(value)));
            takes.put("properties", shortened);
        }
        return new Card(server + "." + name, about, takes, false);
    }

    /** An argument's schema, its description cut at 300 characters. The rest of it is as it came. */
    private static Object shorterArgument(Object property) {
        if (!(property instanceof Map<?, ?> given) || !(given.get("description") instanceof String said)) return property;
        Map<Object, Object> copy = new LinkedHashMap<>(given);
        copy.put("description", cut(said, MOST_ABOUT_AN_ARGUMENT));
        return copy;
    }

    /** At most {@code most} characters (code points): the text, or its first most-1 and an ellipsis. */
    static String cut(String text, int most) {
        if (text.codePointCount(0, text.length()) <= most) return text;
        return text.substring(0, text.offsetByCodePoints(0, most - 1)) + "…";
    }

    private static Map<String, Object> takesNothing() {
        Map<String, Object> schema = new LinkedHashMap<>();
        schema.put("type", "object");
        schema.put("properties", new LinkedHashMap<String, Object>());
        return schema;
    }

    @SuppressWarnings("unchecked")
    private static Map<String, Object> asMap(JsonNode schema) { return Json.MAPPER.convertValue(schema, LinkedHashMap.class); }
}
