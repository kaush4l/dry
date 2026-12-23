package dry.lane.mcp;

import dry.lane.domain.Json;
import dry.lane.tools.ToolResult;
import java.io.IOException;
import java.util.ArrayList;
import java.util.List;
import tools.jackson.core.JacksonException;
import tools.jackson.databind.JsonNode;
import tools.jackson.databind.node.ObjectNode;

/**
 * The conversation with one server: JSON-RPC 2.0, one message a line (17.8). One request is out at a time and each is
 * waited for with no time limit: only a stop (an interrupt) or the server's end ends the wait.
 *
 * <pre>
 *   greet()  initialize (id 1), its answer, then the notification initialized
 *   list()   tools/list, then tools/list with a cursor for each page it says follows
 *   call()   tools/call
 * </pre>
 *
 * Ids count from 1 for each start of a server (a new Client is made for each start).
 */
final class Client {
    static final String PROTOCOL = "2025-11-25";
    static final int MOST_NOISE = 200;   // lines that are no MCP message, while one request is out
    static final int MOST_PAGES = 50;

    private final String server;
    private final Program program;
    private long nextId = 1;
    private boolean over;                // the server's output ended

    Client(String server, Program program) {
        this.server = server;
        this.program = program;
    }

    boolean isOver() { return over; }

    void greet() throws ServerFailed, InterruptedException {
        ObjectNode params = Json.MAPPER.createObjectNode();
        params.put("protocolVersion", PROTOCOL);
        params.putObject("capabilities");
        params.putObject("clientInfo").put("name", "dry").put("version", "0.1.0");
        JsonNode answer = request("initialize", params);
        if (!answer.path("error").isMissingNode() && !answer.path("error").isNull()) {
            throw new ServerFailed("The MCP server " + server + " refused the greeting: " + messageOf(answer));
        }
        write(notification("notifications/initialized")); // the version it answers with is accepted, whatever it is
    }

    /** The server's tools, every page of them (at most 50). */
    List<Tool> list() throws ServerFailed, InterruptedException {
        List<Tool> tools = new ArrayList<>();
        String cursor = null;
        for (int page = 0; page < MOST_PAGES; page++) {
            ObjectNode params = null;
            if (cursor != null) {
                params = Json.MAPPER.createObjectNode();
                params.put("cursor", cursor);
            }
            JsonNode answer = request("tools/list", params);
            if (isAnError(answer)) throw new ServerFailed("The MCP server " + server + " did not list its tools: " + messageOf(answer));
            tools.addAll(Tool.listed(answer.path("result")));
            cursor = answer.path("result").path("nextCursor").asString("");
            if (cursor.isEmpty()) break;
        }
        return tools;
    }

    /** One call. What the tool gave back, a failure it reported too; an error answer instead of a result is a failed result that says the error. */
    ToolResult call(String tool, Object arguments) throws ServerFailed, InterruptedException {
        ObjectNode params = Json.MAPPER.createObjectNode();
        params.put("name", tool);
        params.set("arguments", arguments == null ? Json.MAPPER.createObjectNode() : Json.MAPPER.valueToTree(arguments)); // values that are no object go as they are
        JsonNode answer = request("tools/call", params);
        if (isAnError(answer)) return ToolResult.fail(messageOf(answer));
        return Result.of(answer.path("result"));
    }

    // ---- one request and its answer ---------------------------------------------------------------------------

    /** Writes the request and reads until its answer comes; the whole answer message is given back. */
    private JsonNode request(String method, ObjectNode params) throws ServerFailed, InterruptedException {
        long id = nextId++;
        ObjectNode message = Json.MAPPER.createObjectNode();
        message.put("jsonrpc", "2.0");
        message.put("id", id);
        message.put("method", method);
        if (params != null) message.set("params", params);
        write(Json.compact(message));
        int noise = 0;
        while (true) {
            String line = program.read();
            if (line == null) {
                over = true;
                throw new ServerFailed(endedSentence());
            }
            JsonNode heard = parse(line);
            if (heard == null) { // no JSON, or no message: a banner, a log line
                if (++noise > MOST_NOISE) {
                    throw new ServerFailed("The MCP server " + server + " wrote " + MOST_NOISE
                            + " lines that are not MCP messages and no answer, so it was not waited for any longer.");
                }
            } else if (heard.has("method")) { // a request of the server's own, or a notification (passed by)
                if (heard.has("id")) answerTheServer(heard);
            } else if (heard.path("id").isNumber() && heard.path("id").asLong() == id) {
                return heard; // an answer under another id is passed by, and not counted
            }
        }
    }

    /** The line as an MCP message, or null when it is none: not JSON, not one object, or an object with neither a method nor an id. */
    private static JsonNode parse(String line) {
        JsonNode node;
        try {
            node = Json.MAPPER.readTree(line.trim());
        } catch (JacksonException notJson) {
            return null;
        }
        if (!node.isObject()) return null;
        boolean idIsGood = node.path("id").isNumber() || node.path("id").isString(); // null is no id
        boolean hasMethod = node.path("method").isString();
        if (hasMethod) {
            ObjectNode copy = ((ObjectNode) node).deepCopy();
            if (!idIsGood) copy.remove("id");
            return copy;
        }
        boolean isAnAnswer = idIsGood && (node.has("result") || !node.path("error").isMissingNode() && !node.path("error").isNull());
        return isAnAnswer ? node : null;
    }

    /** A request of the server's own: ping is answered {}, any other with the error "method not found". */
    private void answerTheServer(JsonNode request) throws ServerFailed {
        ObjectNode answer = Json.MAPPER.createObjectNode();
        answer.put("jsonrpc", "2.0");
        answer.set("id", request.get("id"));
        String method = request.path("method").asString();
        if (method.equals("ping")) {
            answer.putObject("result");
        } else {
            answer.putObject("error").put("code", -32601).put("message", "Method not found: dry's MCP client does not do " + method + ".");
        }
        write(Json.compact(answer));
    }

    private static String notification(String method) {
        ObjectNode message = Json.MAPPER.createObjectNode();
        message.put("jsonrpc", "2.0");
        message.put("method", method);
        return Json.compact(message);
    }

    private void write(String line) throws ServerFailed {
        try {
            program.write(line);
        } catch (IOException ended) {
            throw new ServerFailed("The MCP server " + server + " could not be asked: " + ended.getMessage());
        }
    }

    private static boolean isAnError(JsonNode answer) { return !answer.path("error").isMissingNode() && !answer.path("error").isNull(); }

    private static String messageOf(JsonNode answer) {
        return answer.path("error").path("message").asString("the other side gave an error with no message");
    }

    /** How it ended, and the last line it wrote to its errors, which often says why. */
    private String endedSentence() {
        String last = program.lastError();
        return "The MCP server " + server + " ended before it answered (with exit code " + program.exitCode() + ")."
                + (last.isEmpty() ? "" : " The last it wrote: " + last);
    }
}
