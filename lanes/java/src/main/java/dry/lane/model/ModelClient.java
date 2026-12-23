package dry.lane.model;

import dry.lane.domain.Endpoint;
import dry.lane.domain.Growing;
import dry.lane.domain.Heard;
import dry.lane.domain.Prompt;
import dry.lane.mcp.WireNames;
import io.opentelemetry.api.trace.Span;
import io.opentelemetry.api.trace.SpanKind;
import io.opentelemetry.api.trace.StatusCode;
import io.opentelemetry.api.trace.Tracer;
import io.opentelemetry.context.Scope;
import java.util.function.Consumer;

/**
 * Asks the model one question: the only way the engine reaches a model. It speaks the API the endpoint file
 * names (section 16): {@link Chat}, {@link Messages}, {@link Responses} or {@link Command}, one small class each
 * behind {@link ModelApi}. What is the same for all of them is here: the span, the key, and the check that the
 * answer does not show the key.
 */
public final class ModelClient {
    private final Endpoint endpoint;
    private final Tracer tracer;
    private final ModelApi api;

    public ModelClient(Endpoint endpoint, Tracer tracer) {
        this.endpoint = endpoint;
        this.tracer = tracer;
        this.api = switch (endpoint.api()) {
            case CHAT -> new Chat(endpoint);
            case MESSAGES -> new Messages(endpoint);
            case RESPONSES -> new Responses(endpoint);
            case COMMAND -> new Command(endpoint);
        };
    }

    public Endpoint endpoint() { return endpoint; }

    /** One question. {@code growing} gets what is written so far, at every piece. Runs inside the dry.model.ask span. */
    public Heard.Replied ask(Prompt prompt, Consumer<Growing> growing) throws ModelFailed {
        Span span = tracer.spanBuilder("dry.model.ask").setSpanKind(SpanKind.CLIENT)
                .setAttribute("gen_ai.request.model", endpoint.model()).startSpan();
        try (Scope scope = span.makeCurrent()) {
            long started = System.nanoTime();
            String key = Key.read(endpoint);
            // A server's tool is calc.add in dry and calc__add on the wire (17.7).
            Heard.Replied replied = api.ask(WireNames.out(prompt), key, span, firstPieceTold(span, started, growing));
            Key.refuseIfShown(key, replied);
            if (replied.words().isBlank() && replied.calls().isEmpty()) {
                span.setStatus(StatusCode.ERROR, "The model answered with nothing."); // the host will refuse it
            }
            if (replied.used() != null) {
                span.setAttribute("gen_ai.usage.input_tokens", replied.used().read());
                span.setAttribute("gen_ai.usage.output_tokens", replied.used().wrote());
            }
            return WireNames.back(replied);
        } catch (ModelFailed failed) {
            span.setStatus(StatusCode.ERROR, failed.getMessage());
            throw failed;
        } finally {
            span.end();
        }
    }

    /** The same consumer, which also notes on the span how long the first piece took. */
    private static Consumer<Growing> firstPieceTold(Span span, long started, Consumer<Growing> growing) {
        boolean[] first = {true};
        return now -> {
            if (first[0]) span.setAttribute("dry.first_piece_ms", (System.nanoTime() - started) / 1_000_000);
            first[0] = false;
            growing.accept(WireNames.back(now));
        };
    }
}
