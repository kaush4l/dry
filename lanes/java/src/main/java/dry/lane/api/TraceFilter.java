package dry.lane.api;

import dry.lane.telemetry.Telemetry;
import io.opentelemetry.api.trace.Span;
import io.opentelemetry.api.trace.SpanKind;
import io.opentelemetry.api.trace.StatusCode;
import io.opentelemetry.context.Context;
import io.opentelemetry.context.Scope;
import io.opentelemetry.context.propagation.TextMapGetter;
import jakarta.servlet.FilterChain;
import jakarta.servlet.ServletException;
import jakarta.servlet.http.HttpServletRequest;
import jakarta.servlet.http.HttpServletResponse;
import java.io.IOException;
import java.util.Collections;
import org.springframework.core.Ordered;
import org.springframework.core.annotation.Order;
import org.springframework.stereotype.Component;
import org.springframework.web.filter.OncePerRequestFilter;
import org.springframework.web.servlet.HandlerMapping;

/**
 * Makes the server span of a request, continuing the caller's traceparent. The turn an instance goes on with
 * after the request is answered stays in this trace: Instance.kick() captures the current context here.
 * Looking routes (traces, events, health, docs) are not traced, so looking does not fill what is looked at.
 */
@Component
@Order(Ordered.HIGHEST_PRECEDENCE + 10)
public class TraceFilter extends OncePerRequestFilter {
    private static final TextMapGetter<HttpServletRequest> HEADERS = new TextMapGetter<>() {
        @Override
        public Iterable<String> keys(HttpServletRequest request) { return Collections.list(request.getHeaderNames()); }

        @Override
        public String get(HttpServletRequest request, String key) { return request == null ? null : request.getHeader(key); }
    };

    private final Telemetry telemetry;

    public TraceFilter(Telemetry telemetry) {
        this.telemetry = telemetry;
    }

    @Override
    protected boolean shouldNotFilter(HttpServletRequest request) {
        String path = request.getRequestURI();
        return path.startsWith("/v1/traces") || path.equals("/v1/events") || path.equals("/healthz")
                || path.equals("/openapi.json") || path.startsWith("/docs") || path.startsWith("/swagger-ui")
                || path.startsWith("/webjars");
    }

    @Override
    protected void doFilterInternal(HttpServletRequest request, HttpServletResponse response, FilterChain chain)
            throws ServletException, IOException {
        Context caller = telemetry.openTelemetry().getPropagators().getTextMapPropagator()
                .extract(Context.root(), request, HEADERS);
        Span span = telemetry.tracer().spanBuilder(request.getMethod() + " " + request.getRequestURI())
                .setParent(caller).setSpanKind(SpanKind.SERVER).startSpan();
        try (Scope scope = span.makeCurrent()) {
            chain.doFilter(request, response);
        } finally {
            Object route = request.getAttribute(HandlerMapping.BEST_MATCHING_PATTERN_ATTRIBUTE);
            if (route != null) span.updateName(request.getMethod() + " " + route);
            span.setAttribute("http.response.status_code", response.getStatus());
            if (response.getStatus() >= 500) span.setStatus(StatusCode.ERROR);
            span.end();
        }
    }
}
