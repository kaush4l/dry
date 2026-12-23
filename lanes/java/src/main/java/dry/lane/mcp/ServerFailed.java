package dry.lane.mcp;

/** An MCP server could not be started, listed or called. The message is the sentence the model (or the person, as `why`) reads (17.6). */
public final class ServerFailed extends Exception {
    public ServerFailed(String sentence) {
        super(sentence);
    }
}
