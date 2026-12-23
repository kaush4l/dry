package dry.lane.engine;

import dry.lane.domain.*;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.stream.Stream;
import tools.jackson.databind.JsonNode;

/**
 * Reads everything under shared/: the engine files, the tools' cards, the two texts used to shorten a
 * run, and the model's endpoint file. All of it is plain markdown or JSON the owner can edit. A broken
 * engine file stops the start with its name and line.
 */
public final class EngineFiles {
    private final Path shared;

    public EngineFiles(Path shared) {
        this.shared = shared;
    }

    // ---- engines -----------------------------------------------------------------------------------------

    /** Every engine, sorted by name. */
    public List<Engine> engines() {
        try (Stream<Path> files = Files.list(shared.resolve("engines"))) {
            return files.filter(file -> file.toString().endsWith(".md")).sorted().map(EngineFiles::engine).toList();
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
    }

    /** The first words are the engine's about; then `## model`, `## tools`, `## mcp`, `## phase: x`, last `## instructions`. */
    private static Engine engine(Path file) {
        String name = file.getFileName().toString().replaceFirst("\\.md$", "");
        List<String> lines = readLines(file);
        List<String> about = new ArrayList<>();
        List<String> tools = new ArrayList<>();
        List<Phase> phases = new ArrayList<>();
        List<Server> mcp = null; // null until `## mcp` is read, so a second one is known
        List<PhaseLine> phaseLines = new ArrayList<>();
        String model = null;
        String instructions = null;
        int at = 0;
        while (at < lines.size() && !lines.get(at).startsWith("## ")) {
            if (!lines.get(at).startsWith("<!--")) about.add(lines.get(at));
            at++;
        }
        while (at < lines.size() && instructions == null) {
            String heading = lines.get(at).substring(3).trim();
            boolean last = heading.equals("instructions"); // everything under it, headings included
            int end = at + 1;
            while (end < lines.size() && (last || !lines.get(end).startsWith("## "))) end++;
            List<String> body = lines.subList(at + 1, end);
            if (heading.equals("model")) model = String.join("\n", body).trim();
            else if (heading.equals("tools")) ownTools(file, at + 2, body, tools);
            else if (heading.equals("mcp")) {
                if (mcp != null) throw broken(file, at + 1, "`## mcp` is here twice");
                mcp = servers(file, at + 2, body);
            }
            else if (heading.startsWith("phase:")) phases.add(phase(file, at + 1, heading.substring(6).trim(), body, phaseLines));
            else if (last) instructions = String.join("\n", body).trim();
            else throw broken(file, at + 1, "`## " + heading + "` is not a section an engine has (model, tools, mcp, phase: <name>, instructions)");
            at = end;
        }
        if (instructions == null) throw broken(file, lines.size(), "there is no `## instructions`");
        List<Server> served = mcp == null ? List.of() : mcp;
        phaseLines.forEach(line -> checkPhaseTools(file, line, tools, served)); // once the whole file is read, so the order of its sections is free
        return new Engine(name, String.join("\n", about).trim(), model == null || model.isEmpty() ? null : model,
                List.copyOf(tools), List.copyOf(served), instructions, List.copyOf(phases));
    }

    /** The names under `## tools`: dry's own. A server's tool is named under its server, or in a phase's line (17.1). */
    private static void ownTools(Path file, int firstLine, List<String> body, List<String> tools) {
        for (int at = 0; at < body.size(); at++) {
            if (!body.get(at).startsWith("- ")) continue;
            String tool = body.get(at).substring(2).trim();
            int dot = tool.indexOf('.');
            if (dot >= 0) {
                throw broken(file, firstLine + at, "`" + tool + "` is a server's tool: name it under its server in `## mcp` (`- tools: "
                        + tool.substring(dot + 1) + "`), or in a phase's `- tools:` line");
            }
            tools.add(tool);
        }
    }

    // ---- `## mcp` (section 17.1) ---------------------------------------------------------------------------

    /**
     * The servers of a `## mcp` section: a line `- name: command`, and under it, two spaces deeper, `- tools:` and
     * `- passes:` lines. {@code firstLine} is the number of the section's first line in the file.
     */
    private static List<Server> servers(Path file, int firstLine, List<String> body) {
        List<Server> servers = new ArrayList<>();
        String name = null;
        String command = null;
        List<String> passes = new ArrayList<>();
        List<String> serverTools = new ArrayList<>();
        List<String> given = new ArrayList<>();
        for (int at = 0; at < body.size(); at++) {
            String line = body.get(at);
            int number = firstLine + at;
            if (line.isBlank() || line.startsWith("<!--")) continue;
            if (line.startsWith("  - ")) { // a setting of the server above it
                if (name == null) throw broken(file, number, "`" + line.trim() + "` is a setting, and there is no server above it");
                String key = line.substring(4, Math.max(line.indexOf(':'), 4)).trim();
                String value = line.indexOf(':') < 0 ? "" : line.substring(line.indexOf(':') + 1).trim();
                if (given.contains(key)) throw broken(file, number, "`" + key + "` is here twice under `" + name + "`");
                given.add(key);
                switch (key) {
                    case "tools" -> serverTools.addAll(names(value));
                    case "passes" -> passes.addAll(variableNames(file, number, value));
                    default -> throw broken(file, number, "`" + key + "` is not something a server has (tools, passes)");
                }
            } else if (line.startsWith("- ")) { // a new server
                if (name != null) servers.add(new Server(name, command, List.copyOf(passes), List.copyOf(serverTools)));
                int colon = line.indexOf(':');
                name = line.substring(2, colon < 0 ? line.length() : colon).trim();
                command = colon < 0 ? "" : line.substring(colon + 1).trim();
                passes.clear();
                serverTools.clear();
                given.clear();
                checkServerName(file, number, name, command, servers);
            } else {
                throw broken(file, number, "`" + line.trim() + "` is not a server: `- name: command`");
            }
        }
        if (name != null) servers.add(new Server(name, command, List.copyOf(passes), List.copyOf(serverTools)));
        return servers;
    }

    /** The mistakes of a server's name and command, in the order of 17.1. */
    private static void checkServerName(Path file, int number, String name, String command, List<Server> before) {
        if (name.contains(".")) throw broken(file, number, "`" + name + "`: a server's name has no dot, since its tools are named `server.tool`");
        if (!name.matches("[a-z][a-z0-9]*(-[a-z0-9]+)*")) throw broken(file, number, "`" + name + "`: a name is lower-case letters, digits and dashes");
        if (name.equals("app")) throw broken(file, number, "`app`: no server can be named app, since `app.<tool>` names one of the app's own tools");
        if (before.stream().anyMatch(server -> server.name().equals(name))) throw broken(file, number, "the server `" + name + "` is here twice");
        if (command.isEmpty()) throw broken(file, number, "`" + name + "` needs the command that starts it: `- " + name + ": python3 server.py`");
    }

    /** The words of a comma-separated line, each once. */
    private static List<String> names(String value) {
        List<String> names = new ArrayList<>();
        for (String one : value.split(",")) {
            if (!one.isBlank() && !names.contains(one.trim())) names.add(one.trim());
        }
        return names;
    }

    /** The names of the environment variables a `- passes:` line lists. A value written there may be a key: it is never said back. */
    private static List<String> variableNames(Path file, int number, String value) {
        List<String> passes = names(value);
        for (String one : passes) {
            if (!one.matches("[A-Za-z_][A-Za-z0-9_]*")) {
                String shown = one.split("[=\\s]", 2)[0];
                throw broken(file, number, "`" + shown + "` is not the name of an environment variable; `passes` lists names only (letters, digits and _), never a value");
            }
        }
        return passes;
    }

    /** A phase's `- tools:` line, kept to be checked when the file is read whole. */
    private record PhaseLine(int number, String phase, List<String> named) {}

    /** Each tool of a phase's line is one of the engine's own, or of a server of `## mcp`: `calc.add`, or `calc.*` for all. */
    private static void checkPhaseTools(Path file, PhaseLine line, List<String> own, List<Server> servers) {
        for (String tool : line.named()) {
            int dot = tool.indexOf('.');
            if (dot < 0) {
                if (!own.contains(tool)) throw broken(file, line.number(), "`" + tool + "` is not in `## tools`; a phase offers only the engine's own tools");
            } else if (servers.stream().noneMatch(server -> server.name().equals(tool.substring(0, dot)))) {
                throw broken(file, line.number(), "`" + tool + "` names no server of `## mcp`; a server's tool is written `server.tool`, or `server.*` for all of them");
            } else if (dot == tool.length() - 1) {
                throw broken(file, line.number(), "`" + tool + "` names no tool; write `" + tool.substring(0, dot) + ".add`, or `" + tool.substring(0, dot) + ".*` for all of them");
            }
        }
    }

    /** One {@code ## phase: name}: leading `- tools:` and `- response:` lines, then the goal. */
    private static Phase phase(Path file, int number, String name, List<String> body, List<PhaseLine> toolLines) {
        if (name.isEmpty()) throw broken(file, number, "a phase needs a name: `## phase: plan`");
        List<String> phaseTools = null;
        Phase.Response response = Phase.Response.REPLY;
        int at = 0;
        while (at < body.size() && body.get(at).matches("- [a-z-]+:.*")) {
            String line = body.get(at);
            String key = line.substring(2, line.indexOf(':'));
            String value = line.substring(line.indexOf(':') + 1).trim();
            int where = number + 1 + at;
            switch (key) {
                case "tools" -> {
                    phaseTools = names(value);
                    toolLines.add(new PhaseLine(where, name, phaseTools));
                }
                case "response" -> response = switch (value) {
                    case "reply" -> Phase.Response.REPLY;
                    case "call" -> Phase.Response.CALL;
                    default -> throw broken(file, where, "`response` is `reply` or `call`, not `" + value + "`");
                };
                default -> throw broken(file, where, "`" + key + "` is not something a phase has (tools, response)");
            }
            at++;
        }
        String goal = String.join("\n", body.subList(at, body.size())).trim();
        if (goal.isEmpty()) throw broken(file, number, "`## phase: " + name + "` has no goal; say under it what the phase is for");
        return new Phase(name, phaseTools, response, goal);
    }

    private static IllegalStateException broken(Path file, int line, String problem) {
        return new IllegalStateException(file.getFileName() + (line > 0 ? ", line " + line : "") + ": " + problem);
    }

    // ---- tools, parts, endpoint ------------------------------------------------------------------------

    /** The cards of tools.json as they are in this mode: its words added, and which ones ask the person. */
    public List<Card> cards(Mode mode) {
        JsonNode all = Json.MAPPER.readTree(read(shared.resolve("tools.json")));
        List<Card> cards = new ArrayList<>();
        for (JsonNode tool : all) {
            String about = tool.get("about").asString();
            String added = tool.get("by_mode").path(mode.word()).asString("");
            List<Card.Takes> takes = new ArrayList<>();
            for (JsonNode one : tool.get("takes")) {
                takes.add(new Card.Takes(one.get("name").asString(), one.get("about").asString(), one.get("required").asBoolean()));
            }
            boolean asks = false;
            for (JsonNode in : tool.get("asks_in")) asks |= in.asString().equals(mode.word());
            cards.add(Card.ofText(tool.get("name").asString(), added.isEmpty() ? about : about + " " + added, asks, takes));
        }
        return cards;
    }

    public Parts parts() {
        return new Parts(read(shared.resolve("parts/ask-for-notes.md")), read(shared.resolve("parts/read-the-notes.md")));
    }

    private static final List<String> LIMIT_KEYS = List.of("max_tokens", "max_completion_tokens", "max_output_tokens");
    private static final List<String> ENDPOINT_KEYS = List.of("api", "address", "model", "command", "key", "holds",
            "max_tokens", "max_completion_tokens", "max_output_tokens");

    /**
     * The endpoint file (section 16.6): its first words, then `## endpoint` with `- key: value` lines. The start
     * stops with the first mistake: a line that cannot be used, from the top, else the file as a whole.
     */
    public static Endpoint endpoint(Path file) {
        Map<String, String> values = new LinkedHashMap<>();
        String about = "";
        boolean inside = false;
        int number = 0;
        int limitLine = 0;
        for (String line : readLines(file)) {
            number++;
            if (line.startsWith("## ")) {
                inside = line.substring(3).trim().equals("endpoint");
                if (!inside) throw mistake(file, number, "`" + line.substring(3).trim() + "` is not a part of an endpoint file; it has `## endpoint`");
            } else if (!inside && about.isEmpty()) {
                about = line.trim();
            } else if (inside && line.startsWith("- ") && line.contains(":")) {
                String key = line.substring(2, line.indexOf(':')).trim();
                String value = line.substring(line.indexOf(':') + 1).trim();
                String problem = problemOfLine(key, value);
                if (problem == null && LIMIT_KEYS.contains(key) && limitLine > 0) {
                    problem = "the answer limit is written once (it is already on line " + limitLine + ")";
                }
                if (problem != null) throw mistake(file, number, problem);
                if (LIMIT_KEYS.contains(key)) limitLine = number;
                values.put(key, value);
            }
        }
        return endpointOf(file, about, values);
    }

    /** What is wrong with one `- key: value` line by itself, or null. */
    private static String problemOfLine(String key, String value) {
        if (!ENDPOINT_KEYS.contains(key)) {
            return "`" + key + "` is not something an endpoint has (api, address, model, command, key, holds, and the answer limit: "
                    + "max_tokens, max_completion_tokens or max_output_tokens)";
        }
        if (key.equals("key") && value.isEmpty()) {
            return "`key` is empty: give the name of the environment variable that holds the key, or leave the line out";
        }
        if (key.equals("key") && !value.matches("[A-Z_][A-Z0-9_]*")) {
            return "`key` is the name of an environment variable (LIKE_THIS) that holds the key, never the key itself";
        }
        if ((LIMIT_KEYS.contains(key) || key.equals("holds")) && tokens(value) == 0) return "`" + key + "` is a number of tokens above 0";
        return null;
    }

    /** The whole file: what the API needs, what it refuses, in the order of section 16.6. */
    private static Endpoint endpointOf(Path file, String about, Map<String, String> values) {
        String word = values.getOrDefault("api", "");
        Api api = Api.named(word);
        if (api == null) throw mistake(file, 0, "`" + word + "` is not an API this app speaks (chat, responses, messages, command)");
        String limitKey = LIMIT_KEYS.stream().filter(values::containsKey).findFirst().orElse(api.limitKeys().getFirst());
        if (!api.limitKeys().contains(limitKey)) {
            throw mistake(file, 0, "`" + limitKey + "` is the answer limit of another API; `" + word + "` takes " + api.limitKeysText());
        }
        String address = values.getOrDefault("address", "").replaceAll("/+$", "");
        if (api == Api.COMMAND) {
            if (values.getOrDefault("command", "").isBlank()) throw mistake(file, 0, "`command` is the program to run, as typed in a terminal: claude -p");
            if (values.containsKey("address")) throw mistake(file, 0, "a command has no `address`; the program is in `command`");
        } else {
            if (values.containsKey("command")) throw mistake(file, 0, "`command` is for the command API; `" + word + "` is reached at its `address`");
            if (!address.startsWith("http://") && !address.startsWith("https://")) throw mistake(file, 0, "`address` starts with http:// or https://");
            if (address.contains("@")) throw mistake(file, 0, "`address` holds no name or password (no `@`); give the key with `key`");
        }
        int limit = values.containsKey(limitKey) ? tokens(values.get(limitKey)) : 8192;
        Integer holds = values.containsKey("holds") ? tokens(values.get("holds")) : null;
        if (api != Api.COMMAND && holds != null && holds <= limit) {
            throw mistake(file, 0, "`holds` counts the answer too, so it is more than `" + limitKey + "` (" + limit + ")");
        }
        if (api != Api.COMMAND && values.getOrDefault("model", "").isEmpty()) {
            throw mistake(file, 0, "`model` is the model's name, as its server knows it");
        }
        return new Endpoint(about, api, address, values.getOrDefault("model", ""), values.getOrDefault("command", ""), limit, limitKey,
                holds, values.get("key"));
    }

    /** A whole number of tokens above 0, else 0. */
    private static int tokens(String text) {
        try {
            return text.matches("\\d+") ? Integer.parseInt(text) : 0;
        } catch (NumberFormatException notANumber) {
            return 0;
        }
    }

    /** An endpoint file's mistake: the path as the lane was given it, the line when there is one, then the problem. */
    private static IllegalStateException mistake(Path file, int line, String problem) {
        return new IllegalStateException(file + (line > 0 ? ", line " + line : "") + ": " + problem);
    }

    private static String read(Path file) {
        try {
            return Files.readString(file);
        } catch (IOException e) {
            throw new UncheckedIOException(file + ": " + e.getMessage(), e);
        }
    }

    private static List<String> readLines(Path file) { return read(file).lines().toList(); }
}
