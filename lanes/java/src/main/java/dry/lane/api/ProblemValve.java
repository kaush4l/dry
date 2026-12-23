package dry.lane.api;

import dry.lane.domain.*;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import org.apache.catalina.connector.Request;
import org.apache.catalina.connector.Response;
import org.apache.catalina.valves.ErrorReportValve;

/**
 * Tomcat answers some requests itself, before Spring sees them (a path with `%zz` in it): with an HTML page.
 * This valve makes that answer a Problem too. Such a request is one whose address cannot be read, so it is a 404.
 */
public class ProblemValve extends ErrorReportValve {

    @Override
    protected void report(Request request, Response response, Throwable throwable) {
        int status = response.getStatus();
        if (status < 400 || response.getContentWritten() > 0) return;
        boolean unreadableAddress = status == 400;
        Problem problem = unreadableAddress
                ? new Problem("There is nothing at this address: it cannot be decoded.", "not_found")
                : new Problem("Something broke inside the lane.", "internal");
        if (unreadableAddress) {
            response.setStatus(404);
            response.setHeader("Connection", "close"); // Tomcat closes it after a request it could not read
        }
        try {
            byte[] body = Json.compact(problem).getBytes(StandardCharsets.UTF_8);
            response.setContentType("application/json");
            response.setCharacterEncoding("UTF-8");
            response.setContentLength(body.length);
            response.getOutputStream().write(body);
        } catch (IOException ignored) {
            // the client has gone
        }
    }
}
