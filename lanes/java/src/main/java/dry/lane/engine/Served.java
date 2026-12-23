package dry.lane.engine;

import dry.lane.domain.*;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * What an engine's file says about its MCP servers, and what the agent decides from it (section 17). Pure:
 * starting a server and speaking to it is the host's ({@code dry.lane.mcp}).
 *
 * A server's tool is {@code calc.add} everywhere in dry: the first dot splits the server's name from the tool's.
 */
public final class Served {
    /** The name of the question's call: what the person is asked may run. */
    public static final String START = "mcp-server";

    private Served() {}

    /** A tool's name taken apart: the server and the tool's name there. */
    public record Part(Server server, String tool) {}

    /** {@code calc.add} is the tool {@code add} of the server {@code calc}, when the engine names a server calc; else null. */
    public static Part apart(List<Server> servers, String called) {
        int dot = called.indexOf('.');
        if (dot < 0 || dot == called.length() - 1) return null;
        String name = called.substring(0, dot);
        return servers.stream().filter(server -> server.name().equals(name)).findFirst()
                .map(server -> new Part(server, called.substring(dot + 1))).orElse(null);
    }

    /** Why no MCP server runs in this mode, or null when servers run (17.2). */
    public static String refusedIn(Mode mode) {
        return mode == Mode.NATIVE ? null : "MCP servers do not run inside a Linux machine yet.";
    }

    /** What the model reads when the person said no to starting a server (17.4). */
    public static String saidNo(String server) {
        return "The person said no to starting the MCP server " + server + ", so its tools are not available. "
                + "Do the work another way, or say what you could not do.";
    }

    /** Whether the phase's {@code - tools:} line names this tool of a server: {@code calc.add}, or {@code calc.*}. */
    private static boolean phaseNames(Phase phase, Server server, String called) {
        return phase.tools().contains(called) || phase.tools().contains(server.name() + "." + Server.ALL);
    }

    /** Whether the model is offered the server's tool in phase {@code at}: where the phase has a tools line, as it says; else as the server's own line. */
    public static boolean offers(Engine engine, int at, String called) {
        Part part = apart(engine.mcp(), called);
        if (part == null) return false;
        boolean phaseSays = !engine.phases().isEmpty() && engine.phases().get(at).tools() != null;
        return phaseSays ? phaseNames(engine.phases().get(at), part.server(), called) : part.server().offers(part.tool());
    }

    /** Whether the file names the server's tool anywhere: in its server's own line, or in some phase's. */
    public static boolean named(Engine engine, String called) {
        Part part = apart(engine.mcp(), called);
        if (part == null) return false;
        return part.server().offers(part.tool())
                || engine.phases().stream().anyMatch(phase -> phase.tools() != null && phaseNames(phase, part.server(), called));
    }

    /** The server tools offered in phase {@code at} as the file writes them ({@code calc.add}, {@code calc.*}): a refusal lists them. */
    public static List<String> namedIn(Engine engine, int at) {
        List<String> names = new ArrayList<>();
        if (!engine.phases().isEmpty() && engine.phases().get(at).tools() != null) {
            engine.phases().get(at).tools().stream().filter(tool -> apart(engine.mcp(), tool) != null).forEach(names::add);
        } else {
            for (Server server : engine.mcp()) server.tools().forEach(tool -> names.add(server.name() + "." + tool));
        }
        return names;
    }

    /** The servers some tool of which is offered in phase {@code at}, in the file's order. */
    public static List<Server> in(Engine engine, int at) {
        List<String> narrowed = engine.phases().isEmpty() ? null : engine.phases().get(at).tools();
        return engine.mcp().stream().filter(server -> narrowed == null
                ? !server.tools().isEmpty()
                : narrowed.stream().anyMatch(tool -> apart(List.of(server), tool) != null)).toList();
    }

    /** What the model is told, after its phases, about the servers the person said no to that this phase would offer. */
    public static String refusedText(Engine engine, Run run, int at) {
        return String.join("\n", in(engine, at).stream().filter(server -> Boolean.FALSE.equals(run.servers().get(server.name())))
                .map(server -> saidNo(server.name())).toList());
    }

    /** The question shown to the person: the same shape as a tool's call. Its id has the place in the run, so an old yes never reaches a new asking. */
    public static Call question(Server server, Run run) {
        Map<String, Object> with = new LinkedHashMap<>();
        with.put("name", server.name());
        with.put("command", server.command());
        if (!server.passes().isEmpty()) with.put("passes", server.passes());
        return new Call("mcp-" + server.name() + "-" + run.turns().size(), START, with);
    }

    /** The server's name inside a question. */
    public static String askedAbout(Call question) {
        return question.with() instanceof Map<?, ?> with && with.get("name") instanceof String name ? name : "";
    }
}
