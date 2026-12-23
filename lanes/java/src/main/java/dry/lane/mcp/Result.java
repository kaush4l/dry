package dry.lane.mcp;

import dry.lane.tools.ToolResult;
import java.util.ArrayList;
import java.util.List;
import tools.jackson.databind.JsonNode;

/** A `tools/call` result read as words (17.5): the text parts as they are, any other part as one line naming its type. */
final class Result {
    private Result() {}

    static ToolResult of(JsonNode result) {
        List<String> parts = new ArrayList<>();
        for (JsonNode part : result.path("content")) {
            parts.add(part.path("text").isString() ? part.path("text").asString() : "(" + part.path("type").asString("other") + " content)");
        }
        String words = String.join("\n", parts);
        boolean failed = result.path("isError").isBoolean() && result.path("isError").asBoolean();
        return new ToolResult(words.isEmpty() ? "(the tool gave back nothing)" : words, failed);
    }
}
