package dry.lane.model;

import com.openai.client.OpenAIClient;
import com.openai.core.JsonValue;
import com.openai.core.http.StreamResponse;
import com.openai.errors.OpenAIIoException;
import com.openai.errors.OpenAIServiceException;
import com.openai.models.FunctionDefinition;
import com.openai.models.FunctionParameters;
import com.openai.models.chat.completions.ChatCompletionAssistantMessageParam;
import com.openai.models.chat.completions.ChatCompletionChunk;
import com.openai.models.chat.completions.ChatCompletionCreateParams;
import com.openai.models.chat.completions.ChatCompletionFunctionTool;
import com.openai.models.chat.completions.ChatCompletionMessageFunctionToolCall;
import com.openai.models.chat.completions.ChatCompletionMessageParam;
import com.openai.models.chat.completions.ChatCompletionStreamOptions;
import com.openai.models.chat.completions.ChatCompletionTool;
import com.openai.models.chat.completions.ChatCompletionToolChoiceOption;
import com.openai.models.chat.completions.ChatCompletionToolMessageParam;
import com.openai.models.chat.completions.ChatCompletionUserMessageParam;
import dry.lane.domain.*;
import io.opentelemetry.api.trace.Span;
import java.time.Duration;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.function.Consumer;
import org.springframework.ai.openai.setup.OpenAiSetup;

/**
 * The OpenAI chat completions API (section 16.2): POST {address}/chat/completions, streaming, usage asked for,
 * no retries, the key as a Bearer token.
 *
 * Why this is not Spring AI's OpenAiChatModel: its streaming merges tool calls by id, so a call with an
 * empty id and two calls with the same id, which models do send and our engine must see, came out as one
 * call. So the client Spring AI builds ({@link OpenAiSetup}, honouring the endpoint's address, no retries)
 * is used, and its raw chunks are assembled here by tool-call index, as section 10 says.
 */
final class Chat implements ModelApi {
    private final Endpoint endpoint;
    private final OpenAIClient client;

    Chat(Endpoint endpoint) {
        this.endpoint = endpoint;
        // The client needs a key to be built; the real one is read when a request is sent, and replaces this one.
        this.client = OpenAiSetup.setupSyncClient(endpoint.address(), "none", null, null, null, null, false, false,
                endpoint.model(), Duration.ofMinutes(10), 0, null, Map.of(), io.micrometer.observation.ObservationRegistry.NOOP,
                new io.micrometer.core.instrument.simple.SimpleMeterRegistry(),
                List.of(builder -> builder.interceptor(Chat::remembering)));
    }

    /**
     * The SDK throws the body of an error answer away when it is not JSON, but the person should read it
     * ("The model server answered 503: busy"). So this interceptor keeps the start of it, found again by the
     * header x-dry-ask that each ask carries.
     */
    private static final java.util.concurrent.ConcurrentHashMap<String, String> ERROR_BODY = new java.util.concurrent.ConcurrentHashMap<>();
    private static final String ASK_HEADER = "x-dry-ask";

    private static okhttp3.Response remembering(okhttp3.Interceptor.Chain chain) throws java.io.IOException {
        okhttp3.Response response = chain.proceed(chain.request());
        String ask = chain.request().header(ASK_HEADER);
        if (ask != null && !response.isSuccessful()) ERROR_BODY.put(ask, response.peekBody(4096).string());
        return response;
    }

    /** One question: the request, then the chunks put together as they come. Run inside the dry.model.ask span. */
    @Override
    public Heard.Replied ask(Prompt prompt, String key, Span span, Consumer<Growing> growing) throws ModelFailed {
        String askId = java.util.UUID.randomUUID().toString();
        var withHeaders = request(prompt).toBuilder().putAdditionalHeader("traceparent", ModelApi.traceparent(span))
                .putAdditionalHeader(ASK_HEADER, askId);
        if (key != null) withHeaders.putAdditionalHeader("Authorization", "Bearer " + key);
        var params = withHeaders.build();
        var assembling = new Assembling();
        try (StreamResponse<ChatCompletionChunk> chunks = client.chat().completions().createStreaming(params)) {
            var iterator = chunks.stream().iterator();
            while (iterator.hasNext()) {
                boolean first = assembling.add(iterator.next());
                if (first || assembling.changed) growing.accept(assembling.growing());
            }
        } catch (OpenAIServiceException failed) {
            throw ModelFailed.answered(failed.statusCode(), String.valueOf(ERROR_BODY.get(askId)));
        } catch (com.openai.errors.OpenAIInvalidDataException notJson) {
            throw ModelFailed.notJson();
        } catch (OpenAIIoException failed) {
            throw ModelFailed.notReached(failed.getMessage());
        } catch (RuntimeException failed) {
            throw ModelFailed.notReached(failed.toString());
        } finally {
            ERROR_BODY.remove(askId); // else an error body that is never asked for would stay for ever
        }
        if (assembling.finish == null) throw ModelFailed.unfinished();
        if ("length".equals(assembling.finish)) throw ModelFailed.cutOff(Api.CHAT);
        return assembling.replied();
    }

    // ---- the request (section 16.2) --------------------------------------------------------------------------

    private ChatCompletionCreateParams request(Prompt prompt) {
        var builder = ChatCompletionCreateParams.builder().model(endpoint.model()).addSystemMessage(prompt.system())
                .streamOptions(ChatCompletionStreamOptions.builder().includeUsage(true).build());
        for (Message message : prompt.messages()) builder.addMessage(messageParam(message));
        if (endpoint.limitKey().equals("max_completion_tokens")) builder.maxCompletionTokens(endpoint.limit());
        else builder.maxTokens(endpoint.limit());
        if (!prompt.tools().isEmpty()) builder.tools(prompt.tools().stream().map(Chat::tool).toList());
        if (prompt.mustCall()) builder.toolChoice(ChatCompletionToolChoiceOption.Auto.REQUIRED);
        return builder.build();
    }

    private static ChatCompletionMessageParam messageParam(Message message) {
        return switch (message.role()) {
            case "assistant" -> ChatCompletionMessageParam.ofAssistant(assistant(message));
            case "tool" -> ChatCompletionMessageParam.ofTool(ChatCompletionToolMessageParam.builder()
                    .toolCallId(message.callId()).content(message.content()).build());
            default -> ChatCompletionMessageParam.ofUser(ChatCompletionUserMessageParam.builder().content(message.content()).build());
        };
    }

    /** An assistant message; each call's values go as compact JSON text, which is how this API carries them. */
    private static ChatCompletionAssistantMessageParam assistant(Message message) {
        var builder = ChatCompletionAssistantMessageParam.builder().content(message.content());
        for (Call call : message.calls()) {
            builder.addToolCall(ChatCompletionMessageFunctionToolCall.builder().id(call.id())
                    .function(ChatCompletionMessageFunctionToolCall.Function.builder()
                            .name(call.name()).arguments(Json.compact(call.with())).build()).build());
        }
        return builder.build();
    }

    private static ChatCompletionTool tool(Card card) {
        var parameters = FunctionParameters.builder();
        card.takes().forEach((key, value) -> parameters.putAdditionalProperty(key, JsonValue.from(value)));
        return ChatCompletionTool.ofFunction(ChatCompletionFunctionTool.builder().function(FunctionDefinition.builder()
                .name(card.name()).description(card.about()).parameters(parameters.build()).build()).build());
    }

    // ---- the answer, put together from the chunks ----------------------------------------------------------

    /** What the chunks add up to. A call's parts are put together by index; its values may come as growing text. */
    private static final class Assembling {
        final StringBuilder words = new StringBuilder();
        final StringBuilder thought = new StringBuilder();
        final Map<Integer, Partial> calls = new LinkedHashMap<>(); // by the call's index
        String finish;
        Used used;
        boolean changed;
        private boolean started;

        /** Adds one chunk; true for the first piece of anything. */
        boolean add(ChatCompletionChunk chunk) {
            changed = false;
            chunk.usage().ifPresent(usage -> used = new Used(usage.promptTokens(), usage.completionTokens()));
            if (chunk.choices().isEmpty()) return false;
            var choice = chunk.choices().getFirst();
            choice.finishReason().ifPresent(reason -> finish = reason.asString());
            var delta = choice.delta();
            delta.content().ifPresent(text -> grow(words, text));
            // The thought is not part of the typed chunk: it arrives as an extra property.
            JsonValue extra = delta._additionalProperties().get("reasoning_content");
            if (extra != null && extra.convert(Object.class) instanceof String text) grow(thought, text);
            delta.toolCalls().ifPresent(parts -> parts.forEach(this::addCallPart));
            boolean first = changed && !started;
            started |= changed;
            return first;
        }

        private void grow(StringBuilder into, String more) {
            if (more.isEmpty()) return;
            into.append(more);
            changed = true;
        }

        private void addCallPart(ChatCompletionChunk.Choice.Delta.ToolCall part) {
            Partial call = calls.computeIfAbsent((int) part.index(), index -> new Partial());
            part.id().filter(id -> !id.isEmpty()).ifPresent(id -> call.id = id);
            part.function().ifPresent(function -> {
                function.name().ifPresent(name -> call.name += name);
                function.arguments().ifPresent(arguments -> call.arguments += arguments);
            });
            changed = true;
        }

        Growing growing() {
            return new Growing(words.toString(), thought.toString(), calls.values().stream().map(call -> call.name).toList());
        }

        Heard.Replied replied() {
            List<Call> asked = calls.values().stream().map(call -> new Call(call.id, call.name, Arguments.of(call.arguments))).toList();
            return new Heard.Replied(words.toString(), thought.toString(), asked, used); // kept as it came; hear() trims
        }
    }

    /** A call as far as the chunks have told it. */
    private static final class Partial {
        String id = "";
        String name = "";
        String arguments = "";
    }
}
