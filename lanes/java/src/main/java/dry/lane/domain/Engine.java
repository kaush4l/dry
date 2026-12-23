package dry.lane.domain;

import java.util.List;

/** An engine file read: its name, what it is for, the tools it names, its MCP servers, its phases and instructions. */
public record Engine(String name, String about, String model, List<String> tools, List<Server> mcp, String instructions,
                     List<Phase> phases) {}
