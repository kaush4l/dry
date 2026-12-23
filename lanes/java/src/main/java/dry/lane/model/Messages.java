package dry.lane.model;

import static dry.lane.model.ServerSent.text;

import dry.lane.domain.Api;
import dry.lane.domain.Call;
import dry.lane.domain.Card;
import dry.lane.domain.Endpoint;
import dry.lane.domain.Growing;
import dry.lane.domain.Heard;
import dry.lane.domain.Message;
import dry.lane.domain.Prompt;
import dry.lane.domain.Used;
import io.opentelemetry.api.trace.Span;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.function.Consumer;
import tools.jackson.databind.JsonNode;

/** The Anthropic Messages API (section 16.3): POST {address}/messages, the key as x-api-key. */
final class Messages implements ModelApi {
    private static final String FAILED = "Failed: ";
    private final Endpoint endpoint;

    Messages(Endpoint endpoint) {
        this.endpoint = endpoint;
    }

    @Override
    public Heard.Replied ask(Prompt prompt, String key, Span span, Consumer<Growing> growing) throws ModelFailed {
        var headers = new LinkedHashMap<String, String>();
        headers.put("anthropic-version", "2023-06-01");
        headers.put("traceparent", ModelApi.traceparent(span));
        if (key != null) headers.put("x-api-key", key);
        var growth = new Growth(growing);
        List<JsonNode> events = ServerSent.post(endpoint, "/messages", headers, body(endpoint, prompt), key, event -> watch(event, growth));
        return answer(events);
    }

    // ---- the request ---------------------------------------------------------------------------------------

    /** The request body for a Prompt: the artifacts are one more text block, last. */
    static Map<String, Object> body(Endpoint endpoint, Prompt prompt) {
        var body = new LinkedHashMap<String, Object>();
        body.put("model", endpoint.model());
        body.put("system", prompt.system());
        body.put("messages", messages(Apart.of(prompt)));
        body.put("stream", true);
        body.put(endpoint.limitKey(), endpoint.limit());
        if (!prompt.tools().isEmpty()) {
            body.put("tools", prompt.tools().stream().map(Messages::tool).toList());
            if (prompt.mustCall()) body.put("tool_choice", Map.of("type", "any"));
        }
        return body;
    }

    /** Messages take turns, user then assistant: what the user's side says gathers into one message until the model answers. */
    private static List<Object> messages(Apart apart) {
        var all = new ArrayList<Object>();
        var user = new ArrayList<Object>();
        for (Message message : apart.messages()) {
            switch (message.role()) {
                case "assistant" -> {
                    if (!user.isEmpty()) all.add(Map.of("role", "user", "content", List.copyOf(user)));
                    user.clear();
                    all.add(Map.of("role", "assistant", "content", assistantBlocks(message)));
                }
                case "tool" -> user.add(toolResult(message));
                default -> user.add(textBlock(message.content()));
            }
        }
        if (!apart.artifacts().isEmpty()) user.add(textBlock(apart.artifacts()));
        if (!user.isEmpty()) all.add(Map.of("role", "user", "content", user));
        return all;
    }

    private static Map<String, Object> textBlock(String words) { return Map.of("type", "text", "text", words); }

    /** A tool's result is plain text (no `Failed: `), with is_error saying that it failed. */
    private static Map<String, Object> toolResult(Message message) {
        boolean failed = message.content().startsWith(FAILED);
        String words = failed ? message.content().substring(FAILED.length()) : message.content();
        return Map.of("type", "tool_result", "tool_use_id", message.callId(), "content", words, "is_error", failed);
    }

    /** The words, when there are some, then a tool_use for each call. The thought is not sent back. */
    private static List<Object> assistantBlocks(Message message) {
        var blocks = new ArrayList<Object>();
        if (!message.content().isEmpty()) blocks.add(textBlock(message.content()));
        for (Call call : message.calls()) {
            Object input = call.with() instanceof Map<?, ?> values ? values : Map.of(); // only an object can be an input
            blocks.add(Map.of("type", "tool_use", "id", call.id(), "name", call.name(), "input", input));
        }
        return blocks;
    }

    private static Map<String, Object> tool(Card card) {
        return Map.of("name", card.name(), "description", card.about(), "input_schema", card.takes());
    }

    // ---- the answer ----------------------------------------------------------------------------------------

    /** What the person watches: a text or thinking piece, and the name of a call when its block starts (signature_delta is not used here). */
    private static void watch(JsonNode event, Growth growth) {
        JsonNode delta = event.path("delta");
        switch (text(event.path("type"))) {
            case "content_block_start" -> {
                if (text(event.path("content_block").path("type")).equals("tool_use")) growth.call(text(event.path("content_block").path("name")));
            }
            case "content_block_delta" -> {
                if (text(delta.path("type")).equals("text_delta")) growth.words(text(delta.path("text")));
                if (text(delta.path("type")).equals("thinking_delta")) growth.thought(text(delta.path("thinking")));
            }
        }
    }

    /** The events put together: blocks one after another, each delta adds to the newest. ping, content_block_stop and any other event say nothing. */
    static Heard.Replied answer(List<JsonNode> events) throws ModelFailed {
        boolean started = false;
        boolean stopped = false;
        String stopReason = "";
        var usage = new HashMap<String, JsonNode>(); // message_delta's fields replace message_start's
        var blocks = new ArrayList<Block>();
        for (JsonNode event : events) {
            switch (text(event.path("type"))) {
                case "message_start" -> {
                    started = true;
                    event.path("message").path("usage").properties().forEach(field -> usage.put(field.getKey(), field.getValue()));
                }
                case "content_block_start" -> blocks.add(new Block(event.path("content_block")));
                case "content_block_delta" -> {
                    if (blocks.isEmpty()) throw ModelFailed.unfinished(); // a delta before any block started
                    blocks.getLast().add(event.path("delta"));
                }
                case "message_delta" -> {
                    stopReason = text(event.path("delta").path("stop_reason"));
                    event.path("usage").properties().forEach(field -> usage.put(field.getKey(), field.getValue()));
                }
                case "message_stop" -> stopped = true;
            }
        }
        if (!started || !stopped) throw ModelFailed.unfinished();
        if (stopReason.equals("max_tokens")) throw ModelFailed.cutOff(Api.MESSAGES);
        var words = new StringBuilder();
        var thought = new StringBuilder();
        var calls = new ArrayList<Call>();
        for (Block block : blocks) {
            switch (block.type) {
                case "text" -> words.append(block.text);
                case "thinking" -> thought.append(block.text);
                case "tool_use" -> calls.add(new Call(block.id, block.name, block.values()));
            }
        }
        return new Heard.Replied(words.toString(), thought.toString(), calls, used(usage));
    }

    /** read is the input tokens and what came from or went to the cache; null unless the counts are whole numbers. */
    private static Used used(Map<String, JsonNode> usage) {
        JsonNode input = usage.get("input_tokens");
        JsonNode output = usage.get("output_tokens");
        if (input == null || output == null || !input.isIntegralNumber() || !output.isIntegralNumber()) return null;
        return new Used(input.asLong() + count(usage, "cache_read_input_tokens") + count(usage, "cache_creation_input_tokens"), output.asLong());
    }

    private static long count(Map<String, JsonNode> usage, String name) {
        JsonNode count = usage.get(name);
        return count != null && count.isIntegralNumber() ? count.asLong() : 0;
    }

    /** A content block as far as the events have told it. */
    private static final class Block {
        final String type;
        final String id;
        final String name;
        final JsonNode startedWith;                          // a tool_use starts with `input: {}`
        final StringBuilder text = new StringBuilder();      // the words of a text block, the thought of a thinking one
        final StringBuilder inputPieces = new StringBuilder();
        boolean hasPieces;

        Block(JsonNode started) {
            this.type = text(started.path("type"));
            this.id = text(started.path("id"));
            this.name = text(started.path("name"));
            this.startedWith = started.path("input");
        }

        void add(JsonNode delta) {
            switch (text(delta.path("type"))) {
                case "text_delta" -> text.append(text(delta.path("text")));
                case "thinking_delta" -> text.append(text(delta.path("thinking")));
                case "input_json_delta" -> {
                    inputPieces.append(text(delta.path("partial_json")));
                    hasPieces = true;
                }
            }
        }

        /** No piece at all leaves what the block started with, which is no values. */
        Object values() { return hasPieces ? Arguments.of(inputPieces.toString()) : Arguments.of(startedWith); }
    }
}
