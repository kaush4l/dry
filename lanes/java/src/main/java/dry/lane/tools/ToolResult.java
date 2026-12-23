package dry.lane.tools;

/** What one tool call gave back: the words the model reads, and whether the call failed. */
public record ToolResult(String words, boolean failed) {

    public static ToolResult ok(String words) { return new ToolResult(words, false); }

    public static ToolResult fail(String words) { return new ToolResult(words, true); }
}
