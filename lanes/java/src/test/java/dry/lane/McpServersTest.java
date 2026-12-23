package dry.lane;

import static org.junit.jupiter.api.Assertions.*;
import static org.junit.jupiter.api.Assumptions.assumeTrue;

import dry.lane.domain.Card;
import dry.lane.domain.Server;
import dry.lane.mcp.ServerFailed;
import dry.lane.mcp.Servers;
import dry.lane.tools.ToolResult;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.Map;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** The JSON-RPC exchange of section 17.8, against the real program conformance/fake-mcp.ts (needs bun). */
class McpServersTest {
    private static final Path FAKE = Path.of("../conformance/fake-mcp.ts").toAbsolutePath();

    @TempDir
    Path work;

    private Servers servers;
    private final Server fake = new Server("fake", "bun " + FAKE + " --pages", List.of(), List.of("*"));

    @BeforeEach
    void start() {
        assumeTrue(Files.exists(FAKE) && onThePath("bun"), "bun and conformance/fake-mcp.ts are needed");
        servers = new Servers(List.of(fake), work);
    }

    @AfterEach
    void end() {
        if (servers != null) servers.endAll();
    }

    private static boolean onThePath(String program) {
        return List.of(System.getenv("PATH").split(":")).stream().anyMatch(folder -> Files.isExecutable(Path.of(folder, program)));
    }

    /** What the lane said to the server, one message a line, as the server wrote it down. */
    private List<String> told() throws IOException {
        return Files.readAllLines(work.resolve("fake.log")).stream().filter(line -> !line.isBlank()).toList();
    }

    @Test
    void theGreetingAndTheListAreAskedOnceAndPagesAreFollowed() throws Exception {
        servers.listed(fake);
        servers.listed(fake); // already listed: nothing is said again
        List<String> methods = told().stream().map(line -> line.replaceAll(".*\"method\":\"([^\"]+)\".*", "$1")).toList();
        assertEquals(List.of("initialize", "notifications/initialized", "tools/list", "tools/list"), methods);
        assertTrue(told().get(0).contains("\"id\":1") && told().get(0).contains("\"protocolVersion\":\"2025-11-25\""));
        assertTrue(told().get(2).contains("\"id\":2") && !told().get(2).contains("params"));
        assertTrue(told().get(3).contains("\"id\":3") && told().get(3).contains("\"cursor\":\"2\""));
        List<String> names = servers.cards().get("fake").stream().map(Card::name).toList();
        assertEquals(List.of("fake.echo", "fake.fail", "fake.slow"), names.subList(0, 3));
        assertFalse(names.contains("fake."), "the tool with no name is left out");
        assertEquals(14, names.size(), "all the named tools, once each");
    }

    @Test
    void aCallGoesByTheNameTheServerHasAndItsWordsComeBack() throws Exception {
        servers.listed(fake);
        assertEquals(new ToolResult("hello", false), servers.call(fake, "echo", Map.of("text", "hello"), 1));
        assertEquals(new ToolResult("fake: this tool always fails.", true), servers.call(fake, "fail", Map.of(), 1));
        assertEquals(new ToolResult("(the tool gave back nothing)", false), servers.call(fake, "nothing", Map.of(), 1));
        assertEquals(new ToolResult("one\n(image content)\ntwo", false), servers.call(fake, "parts", Map.of(), 1));
        assertEquals(new ToolResult("fake: this tool answers with an error, not a result.", true), servers.call(fake, "reject", Map.of(), 1));
        assertTrue(servers.call(fake, "fly", Map.of(), 1).words().startsWith("The MCP server fake has no tool named fly. Its tools are: fake.echo, fake.fail"));
        assertTrue(told().stream().anyMatch(line -> line.contains("\"params\":{\"name\":\"echo\",\"arguments\":{\"text\":\"hello\"}}")));
    }

    @Test
    void aServerThatEndsInACallIsStartedAgainOnceInATurn() throws Exception {
        String died = "The MCP server fake ended before it answered (with exit code 3). The last it wrote: fake-mcp: told to crash, so it ends.";
        assertEquals(died + " It is started again when you next call one of its tools.", servers.call(fake, "crash", Map.of(), 1).words());
        assertEquals("hello", servers.call(fake, "echo", Map.of("text", "hello"), 1).words()); // started again, not listed again
        assertEquals(died + " It was started again once in this turn already, so it stays ended until the person next speaks.",
                servers.call(fake, "crash", Map.of(), 1).words());
        assertTrue(servers.call(fake, "echo", Map.of("text", "x"), 1).words().startsWith("The MCP server fake ended again after it was started again in this turn"));
        assertEquals("hello", servers.call(fake, "echo", Map.of("text", "hello"), 2).words(), "the next turn starts it again");
    }

    @Test
    void aServerThatEndsBeforeItAnswersIsASentenceOfWhyTheStartFailed() {
        var gone = new Server("gone", "bun " + FAKE + " --name gone --exit 4", List.of(), List.of("*"));
        servers = new Servers(List.of(gone), work);
        ServerFailed failed = assertThrows(ServerFailed.class, () -> servers.listed(gone));
        assertEquals("The MCP server gone ended before it answered (with exit code 4). The last it wrote: fake-mcp: told to exit with 4 before it answered.",
                failed.getMessage());
    }

    @Test
    void endingTheServersEndsTheProgramAndForgetsTheList() throws Exception {
        servers.listed(fake);
        long pid = Long.parseLong(Files.readString(work.resolve("fake.pid")).trim());
        assertTrue(ProcessHandle.of(pid).isPresent());
        servers.endAll();
        for (int waited = 0; ProcessHandle.of(pid).isPresent() && waited < 100; waited++) Thread.sleep(50);
        assertFalse(ProcessHandle.of(pid).isPresent());
        assertTrue(servers.cards().isEmpty());
    }
}
