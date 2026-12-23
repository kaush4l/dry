package dry.lane.model;

import dry.lane.domain.Growing;
import dry.lane.domain.Heard;
import dry.lane.domain.Prompt;
import io.opentelemetry.api.trace.Span;
import java.util.function.Consumer;

/**
 * One way of speaking to a model (section 16): how the Prompt becomes a request, and how the answer is read.
 * The four are {@link Chat}, {@link Messages}, {@link Responses} and {@link Command}; {@link ModelClient} picks
 * the one the endpoint file names and puts the span, the key and the checks around it.
 */
interface ModelApi {
    /**
     * One question. {@code key} is the endpoint's key, or null when there is none to send. {@code growing} is
     * told what is written so far, at every piece; {@code span} is the ask's own, which the request's
     * traceparent is made from. A reply is returned as it came (the engine trims it when it hears it).
     */
    Heard.Replied ask(Prompt prompt, String key, Span span, Consumer<Growing> growing) throws ModelFailed;

    /** The traceparent header of a request made inside this span. */
    static String traceparent(Span span) {
        return "00-" + span.getSpanContext().getTraceId() + "-" + span.getSpanContext().getSpanId() + "-01";
    }
}
