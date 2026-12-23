package dry.lane.model;

import dry.lane.domain.Json;
import java.util.LinkedHashMap;
import tools.jackson.core.JacksonException;
import tools.jackson.databind.DeserializationFeature;
import tools.jackson.databind.JsonNode;

/** A call's values, as section 5 reads them: null or blank is {}, JSON text is that JSON, other text stays text. */
final class Arguments {
    private Arguments() {}

    static Object of(String text) {
        if (text.isBlank()) return new LinkedHashMap<String, Object>();
        try {
            return Json.MAPPER.readerFor(Object.class).with(DeserializationFeature.FAIL_ON_TRAILING_TOKENS).readValue(text);
        } catch (JacksonException notJson) {
            return text;
        }
    }

    /** The same for a value inside an event: text is read as above, an object stays an object. */
    static Object of(JsonNode node) {
        if (node.isMissingNode() || node.isNull()) return new LinkedHashMap<String, Object>();
        return node.isString() ? of(node.asString()) : Json.MAPPER.convertValue(node, Object.class);
    }
}
