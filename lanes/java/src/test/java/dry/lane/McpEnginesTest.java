package dry.lane;

import static org.junit.jupiter.api.Assertions.*;

import dry.lane.domain.*;
import dry.lane.engine.EngineFiles;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** Section 17.1: `## mcp` in an engine file, read and refused. */
class McpEnginesTest {
    @TempDir
    Path folder;

    private static final String FILE = "Names a server.\n\n## tools\n%s\n\n## mcp\n%s\n\n%s## instructions\nYou work.\n";

    private Engine read(String tools, String mcp, String phases) throws IOException {
        Files.createDirectories(folder.resolve("engines"));
        Files.writeString(folder.resolve("engines/adder.md"), FILE.formatted(tools, mcp, phases));
        return new EngineFiles(folder).engines().getFirst();
    }

    /** The sentence of the mistake the file stops the start with. */
    private String refused(String tools, String mcp, String phases) {
        return assertThrows(IllegalStateException.class, () -> read(tools, mcp, phases)).getMessage();
    }

    @Test
    void aServerHasItsCommandItsToolsAndTheNamesOfItsVariables() throws IOException {
        Engine engine = read("- read", "- calc: python3 tools/calc.py --fast\n  - tools: add, echo, add\n- issues: npx -y x\n  - passes: A_TOKEN, B", "");
        assertEquals(List.of(
                new Server("calc", "python3 tools/calc.py --fast", List.of(), List.of("add", "echo")),
                new Server("issues", "npx -y x", List.of("A_TOKEN", "B"), List.of())), engine.mcp());
        assertEquals(List.of("read"), engine.tools());
    }

    @Test
    void anEngineWithoutTheSectionHasNoServers() {
        assertEquals(List.of(), Fixtures.engine("helper").mcp());
    }

    @Test
    void aPhaseNamesTheToolsOfAServer() throws IOException {
        Engine engine = read("- read", "- calc: a", "## phase: one\n- tools: read, calc.add\nAdd.\n\n## phase: all\n- tools: calc.*\nAll.\n\n");
        assertEquals(List.of("read", "calc.add"), engine.phases().get(0).tools());
        assertEquals(List.of("calc.*"), engine.phases().get(1).tools());
    }

    @Test
    void everyMistakeNamesItsFileAndLine() {
        assertEquals("adder.md, line 7: `calc.x`: a server's name has no dot, since its tools are named `server.tool`", refused("- read", "- calc.x: a", ""));
        assertEquals("adder.md, line 7: `Calc`: a name is lower-case letters, digits and dashes", refused("- read", "- Calc: a", ""));
        assertEquals("adder.md, line 7: `app`: no server can be named app, since `app.<tool>` names one of the app's own tools", refused("- read", "- app: a", ""));
        assertEquals("adder.md, line 8: the server `calc` is here twice", refused("- read", "- calc: a\n- calc: b", ""));
        assertEquals("adder.md, line 7: `calc` needs the command that starts it: `- calc: python3 server.py`", refused("- read", "- calc", ""));
        assertEquals("adder.md, line 8: `speed` is not something a server has (tools, passes)", refused("- read", "- calc: a\n  - speed: fast", ""));
        assertEquals("adder.md, line 9: `tools` is here twice under `calc`", refused("- read", "- calc: a\n  - tools: a\n  - tools: b", ""));
    }

    @Test
    void aValueWhereANameBelongsIsRefusedAndNotSaidBack() {
        String said = refused("- read", "- calc: a\n  - passes: KEY=sk-secret", "");
        assertEquals("adder.md, line 8: `KEY` is not the name of an environment variable; `passes` lists names only (letters, digits and _), never a value", said);
        assertFalse(said.contains("sk-secret"));
    }

    @Test
    void aServersToolIsNamedUnderItsServerOrInAPhaseNotUnderTools() {
        assertEquals("adder.md, line 5: `calc.add` is a server's tool: name it under its server in `## mcp` (`- tools: add`), or in a phase's `- tools:` line",
                refused("- read\n- calc.add", "- calc: a", ""));
        assertEquals("adder.md, line 10: `calk.add` names no server of `## mcp`; a server's tool is written `server.tool`, or `server.*` for all of them",
                refused("- read", "- calc: a", "## phase: one\n- tools: read, calk.add\nDo.\n\n"));
        assertEquals("adder.md, line 10: `calc.` names no tool; write `calc.add`, or `calc.*` for all of them",
                refused("- read", "- calc: a", "## phase: one\n- tools: calc.\nDo.\n\n"));
    }

    @Test
    void anotherHeadingAndASecondMcpAreRefused() throws IOException {
        Files.createDirectories(folder.resolve("engines"));
        Files.writeString(folder.resolve("engines/adder.md"), "Adds.\n\n## steps\n- one\n\n## instructions\nYou add.\n");
        assertEquals("adder.md, line 3: `## steps` is not a section an engine has (model, tools, mcp, phase: <name>, instructions)",
                assertThrows(IllegalStateException.class, () -> new EngineFiles(folder).engines()).getMessage());
        Files.writeString(folder.resolve("engines/adder.md"), "Adds.\n\n## mcp\n- a: x\n\n## mcp\n- b: y\n\n## instructions\nYou add.\n");
        assertEquals("adder.md, line 6: `## mcp` is here twice",
                assertThrows(IllegalStateException.class, () -> new EngineFiles(folder).engines()).getMessage());
    }
}
