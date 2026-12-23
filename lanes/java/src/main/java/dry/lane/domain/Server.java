package dry.lane.domain;

import java.util.List;

/**
 * One MCP server, as an engine's file names it under {@code ## mcp} (section 17.1). {@code command} is the
 * one shell command that starts it; {@code passes} are the names (never values) of environment variables it
 * is given; {@code tools} are the tools of its the model is offered where no phase says otherwise.
 */
public record Server(String name, String command, List<String> passes, List<String> tools) {
    /** In a {@code - tools:} line: every tool the server has. */
    public static final String ALL = "*";

    /** Whether the server's own {@code tools} line offers this tool (as the server names it). */
    public boolean offers(String tool) { return tools.contains(ALL) || tools.contains(tool); }
}
