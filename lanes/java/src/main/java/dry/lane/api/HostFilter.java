package dry.lane.api;

import dry.lane.domain.Json;
import dry.lane.domain.Problem;
import jakarta.servlet.FilterChain;
import jakarta.servlet.ReadListener;
import jakarta.servlet.ServletException;
import jakarta.servlet.ServletInputStream;
import jakarta.servlet.http.HttpServletRequest;
import jakarta.servlet.http.HttpServletRequestWrapper;
import jakarta.servlet.http.HttpServletResponse;
import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.util.List;
import org.springframework.core.Ordered;
import org.springframework.core.annotation.Order;
import org.springframework.stereotype.Component;
import org.springframework.web.filter.OncePerRequestFilter;

/**
 * Keeps other web pages out: the server runs commands, so only localhost may call it. Refuses a Host that
 * is not localhost or 127.0.0.1, an Origin that is not our own page or the chat page on port 3000, and a body
 * that is too large. Sends no CORS headers: the web lane goes through its own server.
 */
@Component
@Order(Ordered.HIGHEST_PRECEDENCE)
public class HostFilter extends OncePerRequestFilter {
    private static final long MOST_BODY = 64 * 1024;
    private static final long MOST_CAME_BACK = 8 * 1024 * 1024;

    @Override
    protected void doFilterInternal(HttpServletRequest request, HttpServletResponse response, FilterChain chain)
            throws ServletException, IOException {
        int port = request.getLocalPort();
        List<String> ours = List.of("http://localhost:" + port, "http://127.0.0.1:" + port, "http://localhost:3000", "http://127.0.0.1:3000");
        String origin = request.getHeader("Origin");
        long most = request.getRequestURI().endsWith("/came-back") ? MOST_CAME_BACK : MOST_BODY;
        String tooLarge = "The body is larger than " + most / 1024 + " KiB.";
        if (!List.of("localhost", "127.0.0.1").contains(request.getServerName())) {
            refuse(response, 403, "host_refused", "This server answers only to localhost and 127.0.0.1.");
        } else if (origin != null && !ours.contains(origin)) {
            refuse(response, 403, "origin_refused", "This server does not take requests from other web pages.");
        } else if (request.getContentLengthLong() > most) {
            refuse(response, 413, "too_large", tooLarge);
        } else if (request.getContentLengthLong() < 0 && request.getHeader("Transfer-Encoding") != null) {
            // A body with no Content-Length: read it here, no further than the limit, and hand it on.
            byte[] body = request.getInputStream().readNBytes((int) most + 1);
            if (body.length > most) refuse(response, 413, "too_large", tooLarge);
            else chain.doFilter(new BodyKept(request, body), response);
        } else {
            chain.doFilter(request, response);
        }
    }

    private static void refuse(HttpServletResponse response, int status, String code, String sentence) throws IOException {
        response.setStatus(status);
        response.setContentType("application/json");
        response.getWriter().write(Json.compact(new Problem(sentence, code)));
    }

    /** A request whose body was already read: it is given back from memory. */
    private static final class BodyKept extends HttpServletRequestWrapper {
        private final byte[] body;

        BodyKept(HttpServletRequest request, byte[] body) {
            super(request);
            this.body = body;
        }

        @Override
        public ServletInputStream getInputStream() {
            var bytes = new ByteArrayInputStream(body);
            return new ServletInputStream() {
                @Override public int read() { return bytes.read(); }
                @Override public boolean isFinished() { return bytes.available() == 0; }
                @Override public boolean isReady() { return true; }
                @Override public void setReadListener(ReadListener listener) { }
            };
        }
    }
}
