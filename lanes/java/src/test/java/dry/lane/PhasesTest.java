package dry.lane;

import static dry.lane.Fixtures.call;
import static dry.lane.Fixtures.done;
import static dry.lane.Fixtures.model;
import static dry.lane.Fixtures.person;
import static dry.lane.Fixtures.with;
import static org.junit.jupiter.api.Assertions.*;

import dry.lane.domain.*;
import dry.lane.engine.Phases;
import dry.lane.engine.Refused;
import java.util.List;
import org.junit.jupiter.api.Test;

/** Where a run is in its phases (worked out from the turns), the section the model reads, and goto-phase. */
class PhasesTest {
    private static final Phase PLAN = new Phase("plan", List.of("read", "artifact"), Phase.Response.REPLY, "Find out.\nSecond line.");
    private static final Phase BUILD = new Phase("build", null, Phase.Response.CALL, "Do it.\nMore.");
    private static final Phase PROVE = new Phase("prove", List.of("read", "run-command"), Phase.Response.REPLY, "Check.");
    private static final List<Phase> THREE = List.of(PLAN, BUILD, PROVE);

    private static final String MOVING = "When it is done (or the work needs another phase), call goto-phase: {\"name\": \"...\"}. "
            + "What was done so far is in the history.";

    // ---- now ------------------------------------------------------------------------------------

    private static Turn gotoPhase(String name, boolean failed) {
        Call call = call("g", "goto-phase", with("name", name));
        return done(call, failed ? "refused" : "Left. You are now in " + name + ".", failed);
    }

    @Test
    void aRunWithNoTurnIsInTheFirstPhase() {
        assertEquals(0, Phases.now(THREE, List.of()));
    }

    @Test
    void aWorkedGotoPhaseMovesTheRun() {
        assertEquals(1, Phases.now(THREE, List.of(person("hi"), gotoPhase("build", false))));
    }

    @Test
    void aFailedGotoPhaseDoesNotCount() {
        assertEquals(0, Phases.now(THREE, List.of(person("hi"), gotoPhase("build", true))));
    }



    @Test
    void aPersonSpeakingAfterAReplyStartsAgainAtTheFirstPhase() {
        List<Turn> turns = List.of(person("hi"), gotoPhase("prove", false), model("done", null), person("and now?"));
        assertEquals(0, Phases.now(THREE, turns));
    }

    @Test
    void aPersonSpeakingAfterACallingAnswerStaysInThePhase() {
        Call read = call("r", "read", with());
        List<Turn> turns = List.of(person("hi"), gotoPhase("prove", false), model("", null, read),
                done(read, "x", false), person("also this"));
        assertEquals(2, Phases.now(THREE, turns));
    }

    @Test
    void notesBetweenTheReplyAndThePersonDoNotMatter() {
        List<Turn> turns = List.of(person("hi"), gotoPhase("prove", false), model("done", null),
                new Turn.Notes("notes", "", null), person("and now?"));
        assertEquals(0, Phases.now(THREE, turns));
    }


    @Test
    void anEngineWithoutPhasesIsAlwaysAtZero() {
        assertEquals(0, Phases.now(List.of(), List.of(person("hi"), gotoPhase("build", false))));
    }

    // ---- place ------------------------------------------------------------------------------------


    // ---- section ----------------------------------------------------------------------------------


    @Test
    void theSectionOfThePlanPhaseListsItsToolsAndAsksToMoveOn() {
        String expected = String.join("\n",
                "## Phases",
                "",
                "The plan:",
                "1. **plan** ← now",
                "2. build — Do it.",
                "3. prove — Check.",
                "",
                "Now, plan:",
                "Find out.",
                "Second line.",
                "",
                "Only these tools are yours in this phase: read, artifact, goto-phase.",
                MOVING + " Reply when the whole work is done.");
        assertEquals(expected, Phases.section(THREE, 0));
    }

    @Test
    void theSectionOfAPhaseThatMustCallHasNoToolsLineAndSaysSo() {
        String expected = String.join("\n",
                "## Phases",
                "",
                "The plan:",
                "1. plan — Find out.",
                "2. **build** ← now",
                "3. prove — Check.",
                "",
                "Now, build:",
                "Do it.",
                "More.",
                "",
                "In this phase every answer must call a tool. " + MOVING);
        assertEquals(expected, Phases.section(THREE, 1));
    }


    // ---- the card and go ----------------------------------------------------------------------------

    @Test
    void gotoPhaseHasACardOnlyWithTwoOrMorePhases() {
        assertNull(Phases.card(List.of(PLAN)));
        var card = Phases.card(THREE);
        assertEquals("goto-phase", card.name());
        assertEquals("Moves the work to another of its phases, forward or back. The phases are: plan, build, prove.", card.about());
        assertEquals(List.of("name"), card.required());
        assertEquals(false, card.asks());
    }




    private static String refusal(int at, String name) {
        Refused refused = assertThrows(Refused.class, () -> Phases.go(THREE, at, name));
        assertTrue(refused.getMessage() != null);
        return refused.getMessage();
    }
}
