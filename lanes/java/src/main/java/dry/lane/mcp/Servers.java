package dry.lane.mcp;

import dry.lane.domain.Card;
import dry.lane.domain.Server;
import dry.lane.engine.Served;
import dry.lane.tools.ToolResult;
import dry.lane.tools.Tools;
import java.io.IOException;
import java.nio.file.Path;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

/**
 * The MCP servers of one instance, as the host runs them (section 17). The engine only decides and asks (see
 * {@link Served}); starting a server, listing its tools, calling them and ending them is here.
 *
 * What is kept is in memory only: each server's program and client, and the tools it listed (asked for once, kept while
 * the program is ended). A stop forgets all of it and ends every program; a start of the lane finds none.
 *
 * One worker uses the servers at a time (the instance's); only {@link #endAll} comes from another thread, to end what
 * the worker is waiting for.
 */
public final class Servers {
    private final List<Server> declared;
    private final Path work;
    private final Map<String, Kept> kept = new ConcurrentHashMap<>();

    public Servers(List<Server> declared, Path work) {
        this.declared = declared;
        this.work = work;
    }

    /** What is kept of one server. */
    private static final class Kept {
        volatile Program program;        // while it runs
        Client client;                   // its conversation, while it runs
        volatile List<Tool> tools;       // as it listed them the first time; null: not listed yet
        int starts;                      // how many times it was started
        int againIn = -1;                // the turn it was last started again in, after it had ended
    }

    private Kept entry(String name) { return kept.computeIfAbsent(name, key -> new Kept()); }

    // ---- listing: before the model is asked ---------------------------------------------------------------------

    /**
     * Starts the server and lists its tools, when they were never listed (17.4). The list is kept, also while the program
     * is ended: a server that ended is started again by a call that needs it, not by the next request to the model.
     */
    public void listed(Server server) throws ServerFailed, InterruptedException {
        Kept entry = entry(server.name());
        if (entry.tools != null) return;
        try {
            startAndList(entry, server);
        } catch (InterruptedException stopped) {
            ended(entry);
            throw stopped;
        }
    }

    /** The cards of the tools listed so far, each server's in the order it listed them, servers in the file's order. */
    public Map<String, List<Card>> cards() {
        Map<String, List<Card>> cards = new LinkedHashMap<>();
        for (Server server : declared) {
            Kept entry = kept.get(server.name());
            if (entry != null && entry.tools != null) cards.put(server.name(), entry.tools.stream().map(tool -> tool.card(server.name())).toList());
        }
        return cards;
    }

    // ---- a call ----------------------------------------------------------------------------------------------------

    /**
     * Does one call of a server's tool and says what the run should hear. Never fails: a server that could not be
     * started, or ended, is a result the model reads. {@code turn} is how many times the person has spoken: a server that
     * ended is started again once in a turn.
     */
    public ToolResult call(Server server, String tool, Object values, int turn) throws InterruptedException {
        Kept entry = entry(server.name());
        try {
            return callIn(entry, server, tool, values, turn);
        } catch (InterruptedException stopped) {
            ended(entry);
            throw stopped;
        }
    }

    private ToolResult callIn(Kept entry, Server server, String tool, Object values, int turn) throws InterruptedException {
        lookForEnd(entry);
        if (entry.client == null) {
            if (entry.starts > 0) { // it ended before, so this start is one "again": once in a turn
                if (entry.againIn == turn) {
                    return ToolResult.fail("The MCP server " + server.name() + " ended again after it was started again in this turn, so it stays ended "
                            + "until the person next speaks. Do the work another way, or say what you could not do.");
                }
                entry.againIn = turn;
            }
            try {
                startAndList(entry, server);
            } catch (ServerFailed why) {
                return ToolResult.fail(why.getMessage());
            }
        }
        if (entry.tools.stream().noneMatch(listed -> listed.name().equals(tool))) {
            String names = String.join(", ", entry.tools.stream().map(listed -> server.name() + "." + listed.name()).toList());
            return ToolResult.fail("The MCP server " + server.name() + " has no tool named " + tool + ". Its tools are: " + names + ".");
        }
        try {
            ToolResult result = entry.client.call(tool, values);
            return new ToolResult(Tools.cutToMost(result.words()), result.failed());
        } catch (ServerFailed why) {
            if (!entry.client.isOver()) return ToolResult.fail(why.getMessage());
            ended(entry); // it ended in the middle of the call: the model is told how, and what happens next
            String next = entry.againIn == turn
                    ? "It was started again once in this turn already, so it stays ended until the person next speaks."
                    : "It is started again when you next call one of its tools.";
            return ToolResult.fail(why.getMessage() + " " + next);
        }
    }

    // ---- starting, and ending ----------------------------------------------------------------------------------------

    /** Start the program if it does not run (and greet it), then list its tools if they never were. */
    private void startAndList(Kept entry, Server server) throws ServerFailed, InterruptedException {
        lookForEnd(entry);
        if (entry.client == null) {
            Program program;
            try {
                program = Program.start(server.name(), work, server.command(), server.passes());
            } catch (IOException problem) {
                throw new ServerFailed("The MCP server " + server.name() + " did not start: " + problem.getMessage());
            }
            Client client = new Client(server.name(), program);
            try {
                client.greet();
            } catch (ServerFailed | InterruptedException failed) {
                program.end(); // nothing is left running
                throw failed;
            }
            entry.program = program;
            entry.client = client;
            entry.starts++;
        }
        if (entry.tools == null) {
            try {
                entry.tools = entry.client.list();
            } catch (ServerFailed why) {
                if (entry.client.isOver()) ended(entry);
                throw why;
            }
        }
    }

    /** One that ended by itself between two calls is known as ended, so the next call starts it again. */
    private static void lookForEnd(Kept entry) {
        if (entry.client != null && !entry.program.alive()) ended(entry);
    }

    /** The program ended: its client is of no more use. */
    private static void ended(Kept entry) {
        if (entry.program != null) entry.program.end(); // also what it started
        entry.program = null;
        entry.client = null;
    }

    /** Ends every program of the instance and forgets what was kept of them: a stop, a delete, the lane's stop. */
    public void endAll() {
        for (Kept entry : kept.values()) {
            Program program = entry.program;
            if (program != null) program.end();
        }
        kept.clear();
    }
}
