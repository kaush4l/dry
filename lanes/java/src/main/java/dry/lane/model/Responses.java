package dry.lane.model;

import static dry.lane.model.ServerSent.text;

import dry.lane.domain.Api;
import dry.lane.domain.Call;
import dry.lane.domain.Card;
import dry.lane.domain.Endpoint;
import dry.lane.domain.Growing;
import dry.lane.domain.Heard;
import dry.lane.domain.Json;
import dry.lane.domain.Message;
import dry.lane.domain.Prompt;
import dry.lane.domain.Used;
import io.opentelemetry.api.trace.Span;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.function.Consumer;
import tools.jackson.databind.JsonNode;

/** The OpenAI Responses API (section 16.4): POST {address}/responses, the key as a Bearer token. */
final class Responses implements ModelApi {
    private final Endpoint endpoint;

    Responses(Endpoint endpoint) {
        this.endpoint = endpoint;
    }

    @Override
    public Heard.Replied ask(Prompt prompt, String key, Span span, Consumer<Growing> growing) throws ModelFailed {
        var headers = new LinkedHashMap<String, String>();
        headers.put("traceparent", ModelApi.traceparent(span));
        if (key != null) headers.put("authorization", "Bearer " + key);
        var growth = new Growth(growing);
        List<JsonNode> events = ServerSent.post(endpoint, "/responses", headers, body(endpoint, prompt), key, event -> watch(event, growth));
        return answer(events);
    }

    // ---- the request ---------------------------------------------------------------------------------------

    /** The request body for a Prompt: the artifacts are one more user item, last. */
    static Map<String, Object> body(Endpoint endpoint, Prompt prompt) {
        var body = new LinkedHashMap<String, Object>();
        body.put("model", endpoint.model());
        body.put("instructions", prompt.system());
        body.put("input", input(Apart.of(prompt)));
        body.put("store", false);
        body.put("stream", true);
        body.put("include", List.of("reasoning.encrypted_content"));
        body.put(endpoint.limitKey(), endpoint.limit());
        if (!prompt.tools().isEmpty()) {
            body.put("tools", prompt.tools().stream().map(Responses::tool).toList());
            if (prompt.mustCall()) body.put("tool_choice", "required");
        }
        return body;
    }

    /** Items in the order of the run. The thought is not sent back; a call's values go as compact JSON text. */
    private static List<Object> input(Apart apart) {
        var items = new ArrayList<Object>();
        for (Message message : apart.messages()) {
            switch (message.role()) {
                case "assistant" -> {
                    if (!message.content().isEmpty()) items.add(Map.of("role", "assistant", "content", message.content()));
                    for (Call call : message.calls()) {
                        items.add(Map.of("type", "function_call", "call_id", call.id(), "name", call.name(), "arguments", Json.compact(call.with())));
                    }
                }
                case "tool" -> items.add(Map.of("type", "function_call_output", "call_id", message.callId(), "output", message.content()));
                default -> items.add(Map.of("role", "user", "content", message.content()));
            }
        }
        if (!apart.artifacts().isEmpty()) items.add(Map.of("role", "user", "content", apart.artifacts()));
        return items;
    }

    private static Map<String, Object> tool(Card card) {
        return Map.of("type", "function", "name", card.name(), "description", card.about(), "parameters", card.takes());
    }

    // ---- the answer ----------------------------------------------------------------------------------------

    /** What the person watches: output text, reasoning summary text, and the name of a call when its item is added. */
    private static void watch(JsonNode event, Growth growth) {
        switch (text(event.path("type"))) {
            case "response.output_text.delta" -> growth.words(text(event.path("delta")));
            case "response.reasoning_summary_text.delta" -> growth.thought(text(event.path("delta")));
            case "response.output_item.added" -> growth.call(text(event.path("item").path("name")));
        }
    }

    /** Only the last `response.completed` or `response.incomplete` is read: its response is the whole answer. Items of other kinds say nothing. */
    static Heard.Replied answer(List<JsonNode> events) throws ModelFailed {
        JsonNode response = null;
        for (JsonNode event : events) {
            String type = text(event.path("type"));
            if (type.equals("response.completed") || type.equals("response.incomplete")) response = event.path("response");
        }
        if (response == null) throw ModelFailed.unfinished();
        if (text(response.path("status")).equals("incomplete")) throw ModelFailed.cutOff(Api.RESPONSES);
        var words = new StringBuilder();
        var thought = new StringBuilder();
        var calls = new ArrayList<Call>();
        for (JsonNode item : response.path("output")) {
            switch (text(item.path("type"))) {
                case "message" -> item.path("content").forEach(part -> words.append(text(part.path("text"))));
                case "reasoning" -> item.path("summary").forEach(part -> thought.append(text(part.path("text"))));
                case "function_call" -> calls.add(new Call(text(item.path("call_id")), text(item.path("name")), Arguments.of(item.path("arguments"))));
            }
        }
        JsonNode usage = response.path("usage");
        boolean counted = usage.path("input_tokens").isIntegralNumber() && usage.path("output_tokens").isIntegralNumber();
        Used used = counted ? new Used(usage.path("input_tokens").asLong(), usage.path("output_tokens").asLong()) : null;
        return new Heard.Replied(words.toString(), thought.toString(), calls, used);
    }
}
