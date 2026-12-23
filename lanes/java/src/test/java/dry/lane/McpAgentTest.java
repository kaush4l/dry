package dry.lane;

import static dry.lane.Fixtures.call;
import static dry.lane.Fixtures.person;
import static dry.lane.Fixtures.run;
import static dry.lane.Fixtures.with;
import static org.junit.jupiter.api.Assertions.*;

import dry.lane.domain.*;
import dry.lane.engine.Agent;
import dry.lane.engine.EngineFiles;
import dry.lane.mcp.WireNames;
import java.nio.file.Path;
import java.util.List;
import java.util.Map;
import org.junit.jupiter.api.Test;

/** Sections 17.3 to 17.5 and 17.7: the question about a server, what is offered, a call judged, the names on the wire. All pure. */
class McpAgentTest {
    private static final EngineFiles FILES = new EngineFiles(Path.of("../shared/mcp"));

    private static Agent agent(String engine, Mode mode) {
        Engine file = FILES.engines().stream().filter(one -> one.name().equals(engine)).findFirst().orElseThrow();
        return Agent.of(file, FILES.cards(mode), Fixtures.endpoint(null, 4096), Fixtures.parts(), mode);
    }

    /** The cards the fake server lists, as the host makes them. */
    private static Map<String, List<Card>> listed() {
        Card echo = new Card("fake.echo", "Gives back the text.", Map.of("type", "object", "properties", Map.of()), false);
        Card fail = new Card("fake.fail", "Fails.", Map.of("type", "object", "properties", Map.of()), false);
        return Map.of("fake", List.of(echo, fail));
    }

    @Test
    void theModelIsNotAskedUntilThePersonAnsweredAboutTheServer() {
        Agent adder = agent("adder", Mode.NATIVE);
        Run spoken = run("adder", person("hi"));
        Call question = assertInstanceOf(Want.Person.class, adder.want(spoken)).call();
        assertEquals("mcp-fake-1", question.id());
        assertEquals("mcp-server", question.name());
        assertEquals(Map.of("name", "fake", "command", "bun \"$FAKE_MCP\" --pages", "passes", List.of("FAKE_MCP", "FAKE_SECRET")), question.with());
        assertInstanceOf(Want.Model.class, adder.want(adder.hear(spoken, new Heard.Allowed(true))));
        assertEquals(Map.of("fake", true), adder.hear(spoken, new Heard.Allowed(true)).servers());
    }

    @Test
    void aNoLastsUntilThePersonSpeaksAndTheModelIsToldWhy() {
        Agent adder = agent("adder", Mode.NATIVE);
        Run no = adder.hear(run("adder", person("hi")), new Heard.Allowed(false));
        assertEquals(Map.of("fake", false), no.servers());
        Want.Model asked = assertInstanceOf(Want.Model.class, adder.want(no));
        assertTrue(asked.prompt().system().endsWith("\n\nThe person said no to starting the MCP server fake, so its tools are not available. "
                + "Do the work another way, or say what you could not do."));
        Run again = adder.hear(no, new Heard.Said("please"));
        assertEquals(Map.of(), again.servers());
        assertEquals("mcp-fake-2", assertInstanceOf(Want.Person.class, adder.want(again)).call().id());
    }

    @Test
    void aServersToolsAreOfferedAfterDrysOwnAndGotoPhase() {
        Agent phased = agent("phased", Mode.NATIVE).withServed(listed());
        Run yes = Run.start("phased").plus(person("hi")).withServers(Map.of("fake", true));
        List<String> names = assertInstanceOf(Want.Model.class, phased.want(yes)).prompt().tools().stream().map(Card::name).toList();
        assertEquals(List.of("read", "goto-phase", "fake.echo"), names); // the plan phase names read and fake.echo
    }

    @Test
    void aCallOfAServersToolIsJudgedByThePhaseAndTheAnswerButNotByItsValues() {
        Agent phased = agent("phased", Mode.NATIVE).withServed(listed());
        Run yes = Run.start("phased").plus(person("hi")).withServers(Map.of("fake", true));
        Run heard = phased.hear(yes, new Heard.Replied("", "", List.of(call("a", "fake.echo", "not an object"), call("b", "fake.fail", Map.of())), null));
        List<Turn.Tool> steps = Fixtures.steps(heard);
        assertNull(steps.get(0).cameBack(), "its values are the server's to judge: the step waits");
        assertEquals("fake.fail is not a tool of the plan phase. Its tools are: read, goto-phase, fake.echo.", steps.get(1).cameBack());
    }

    @Test
    void embeddedNoServerRunsNobodyIsAskedAndItsToolsAreLacking() {
        Agent embedded = agent("adder", Mode.EMBEDDED);
        assertEquals(List.of("fake.*"), embedded.lacks());
        Run spoken = run("adder", person("hi"));
        assertInstanceOf(Want.Model.class, embedded.want(spoken));
        Run heard = embedded.hear(spoken, new Heard.Replied("", "", List.of(call("a", "fake.echo", Map.of())), null));
        assertEquals("fake.echo: MCP servers do not run inside a Linux machine yet.", Fixtures.lastStep(heard).cameBack());
    }

    @Test
    void aCallWaitingForAServerNobodyAnsweredAboutAsksFirstAndANoClosesIt() {
        Agent phased = agent("phased", Mode.NATIVE);
        Call echo = call("a", "fake.echo", with());
        Run waiting = run("phased", person("hi"), Fixtures.model("", null, echo), Fixtures.waiting(echo)).withServers(Map.of());
        assertEquals("mcp-fake-3", assertInstanceOf(Want.Person.class, phased.want(waiting)).call().id());
        Run no = phased.hear(waiting, new Heard.Allowed(false));
        assertTrue(Fixtures.lastStep(no).failed());
        assertNull(Fixtures.lastStep(no).allowed());
        assertTrue(Fixtures.lastStep(no).cameBack().startsWith("The person said no to starting the MCP server fake"));
    }

    @Test
    void theFirstDotIsWrittenAsTwoUnderscoresAndTheFirstTwoUnderscoresAreReadAsTheDot() {
        for (String name : List.of("calc.add", "git.log.short", "files.read__all", "read", "goto-phase")) {
            assertEquals(name, WireNames.back(WireNames.out(name)), name);
        }
        assertEquals("calc__add", WireNames.out("calc.add"));
        assertEquals("git__log.short", WireNames.out("git.log.short"));
        assertEquals("files__read__all", WireNames.out("files.read__all"));
        assertEquals("git.log.short", WireNames.back("git__log.short"));
    }
}
