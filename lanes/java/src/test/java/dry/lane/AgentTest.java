package dry.lane;

import static dry.lane.Fixtures.agent;
import static dry.lane.Fixtures.call;
import static dry.lane.Fixtures.done;
import static dry.lane.Fixtures.lastStep;
import static dry.lane.Fixtures.model;
import static dry.lane.Fixtures.person;
import static dry.lane.Fixtures.reply;
import static dry.lane.Fixtures.run;
import static dry.lane.Fixtures.steps;
import static dry.lane.Fixtures.waiting;
import static dry.lane.Fixtures.with;
import static org.junit.jupiter.api.Assertions.*;

import dry.lane.domain.*;
import dry.lane.engine.Agent;
import dry.lane.engine.Refused;
import java.util.List;
import org.junit.jupiter.api.Test;

/** The two pure functions of the engine: want (section 3) and hear (sections 4 and 5). */
class AgentTest {
    private final Agent builder = agent("builder");
    private final Agent helper = agent("helper");

    // ---- want ----------------------------------------------------------------------------------

    @Test
    void aRunWithNoTurnWaitsForNothing() {
        assertInstanceOf(Want.Nothing.class, helper.want(Run.start("helper")));
    }


    @Test
    void whatThePersonSaidWantsTheModel() {
        Want want = helper.want(run("helper", person("hi")));
        Want.Model asked = assertInstanceOf(Want.Model.class, want);
        assertFalse(asked.notes());
    }


    @Test
    void aStepThatIsDoneWantsTheModelAgain() {
        Call read = call("a", "read", with());
        Run run = run("helper", person("hi"), model("", null, read), done(read, "text", false));
        assertInstanceOf(Want.Model.class, helper.want(run));
    }

    @Test
    void aWaitingStepOfAToolThatDoesNotAskWantsTheTool() {
        Call read = call("a", "read", with());
        Want want = helper.want(run("helper", person("hi"), model("", null, read), waiting(read)));
        assertEquals(read, assertInstanceOf(Want.Tool.class, want).call());
    }

    @Test
    void aWaitingStepOfAToolThatAsksWantsThePersonUntilAllowed() {
        Call command = call("a", "run-command", with("command", "ls"));
        Run asked = run("helper", person("hi"), model("", null, command), waiting(command));
        assertEquals(command, assertInstanceOf(Want.Person.class, helper.want(asked)).call());

        Run allowed = asked.withTurns(List.of(person("hi"), model("", null, command),
                new Turn.Tool(command, true, null, false)));
        assertInstanceOf(Want.Tool.class, helper.want(allowed));
    }

    @Test
    void theFirstWaitingStepIsTheOneWantedAndItBeatsShorten() {
        Call first = call("a", "read", with());
        Call second = call("b", "read", with());
        Run run = new Run("helper", List.of(person("hi"), model("", null, first, second), waiting(first), waiting(second)),
                false, true);
        assertEquals(first, assertInstanceOf(Want.Tool.class, helper.want(run)).call());
    }

    @Test
    void shortenWantsTheModelForNotes() {
        Run run = new Run("helper", List.of(person("hi"), model("hello", null)), false, true);
        assertTrue(assertInstanceOf(Want.Model.class, helper.want(run)).notes());
    }

    @Test
    void notesAreNotTheLastTurnThatCounts() {
        // The newest turn that is not notes is the model's answer with no calls: nothing to do.
        Run run = run("helper", person("hi"), model("hello", null), new Turn.Notes("n", "", null));
        assertInstanceOf(Want.Nothing.class, helper.want(run));
    }


    // ---- hear: refusals ---------------------------------------------------------------------------

    @Test
    void saidWhileAStepWaitsIsRefused() {
        Call read = call("a", "read", with());
        Run run = run("helper", person("hi"), model("", null, read), waiting(read));
        assertRefused("A tool is in the middle. Say it once that is done, or stop the run.", helper, run, new Heard.Said("more"));
    }

    @Test
    void blankWordsAreRefused() {
        assertRefused("Say something first.", helper, Run.start("helper"), new Heard.Said("  \n"));
    }

    @Test
    void saidAddsAPersonTurnAndClearsStopped() {
        Run stopped = new Run("helper", List.of(person("hi")), true, false);
        Run next = helper.hear(stopped, new Heard.Said("again"));
        assertFalse(next.stopped());
        assertEquals(person("again"), next.turns().getLast());
        assertEquals(2, next.turns().size());
    }

    @Test
    void aStoppedRunWithAWaitingStepStillHearsWords() {
        Call read = call("a", "read", with());
        Run run = new Run("helper", List.of(person("hi"), model("", null, read), waiting(read)), true, false);
        assertFalse(helper.hear(run, new Heard.Said("go on")).stopped());
    }

    @Test
    void aReplyWhenNothingIsWaitedForIsRefused() {
        assertRefused("The run did not wait for that: it waits for the person to say something, and heard a model's reply.",
                helper, Run.start("helper"), reply("hi"));
    }



    @Test
    void aYesOrNoWhenTheModelIsWaitedForIsRefused() {
        assertRefused("The run did not wait for that: it waits for the model's reply, and heard a yes or no.",
                helper, run("helper", person("hi")), new Heard.Allowed(true));
    }


    @Test
    void aToolResultWhenThePersonIsWaitedForIsRefused() {
        Call command = call("a", "run-command", with("command", "ls"));
        Run run = run("helper", person("hi"), model("", null, command), waiting(command));
        assertRefused("The run did not wait for that: it waits for the person's yes or no, and heard a tool's result.",
                helper, run, new Heard.CameBack("x", false));
    }


    @Test
    void aReplyWithNoWordsAndNoCallIsRefused() {
        String sentence = "The model answered with nothing: no words and no tool. Ask again.";
        Run run = run("helper", person("hi"));
        assertRefused(sentence, helper, run, reply(""));
        assertRefused(sentence, helper, run, reply("   \n"));
    }

    @Test
    void notesWithoutWordsAreRefused() {
        Run run = new Run("helper", List.of(person("hi"), model("hello", null)), false, true);
        Heard callOnly = reply("", call("a", "read", with()));
        assertRefused("The model wrote no notes to shorten the run with. Try again.", helper, run, callOnly);
    }

    @Test
    void shorteningIsRefusedWhileAStepWaits() {
        Call read = call("a", "read", with());
        Run run = run("helper", person("hi"), model("", null, read), waiting(read));
        assertRefused("A tool is in the middle. Shorten the run once that is done.", helper, run, new Heard.Shorten());
    }


    @Test
    void shorteningIsRefusedWithoutAModelTurnInView() {
        assertRefused("There is nothing to shorten yet.", helper, run("helper", person("hi")), new Heard.Shorten());
    }

    @Test
    void shorteningSetsTheFlag() {
        Run run = run("helper", person("hi"), model("hello", null));
        assertTrue(helper.hear(run, new Heard.Shorten()).shorten());
    }

    // ---- hear: answers of the person and the tool --------------------------------------------------

    @Test
    void noFromThePersonClosesTheStepAsFailed() {
        Call command = call("a", "run-command", with("command", "ls"));
        Run asked = run("helper", person("hi"), model("", null, command), waiting(command));
        Turn.Tool step = lastStep(helper.hear(asked, new Heard.Allowed(false)));
        assertEquals(false, step.allowed());
        assertEquals("The person said no to this call.", step.cameBack());
        assertTrue(step.failed());
    }


    @Test
    void aToolResultIsKeptOnTheWaitingStepWithItsFailedFlag() {
        Call read = call("a", "read", with());
        Run waits = run("helper", person("hi"), model("", null, read), waiting(read));
        Turn.Tool step = lastStep(helper.hear(waits, new Heard.CameBack("oops", true)));
        assertEquals("oops", step.cameBack());
        assertTrue(step.failed());
    }

    @Test
    void stoppedClosesEveryWaitingStepAndShortenGoesOff() {
        Call first = call("a", "read", with());
        Call second = call("b", "read", with());
        Run run = new Run("helper", List.of(person("hi"), model("", null, first, second), waiting(first), waiting(second)),
                false, true);
        Run stopped = helper.hear(run, new Heard.Stopped());
        assertTrue(stopped.stopped());
        assertFalse(stopped.shorten());
        for (Turn.Tool step : steps(stopped)) {
            assertEquals("The person stopped the run before this answered. It may have run.", step.cameBack());
            assertTrue(step.failed());
        }
    }



    // ---- hear: a reply of the model ---------------------------------------------------------------

    @Test
    void aReplyAddsTheModelTurnWithTrimmedWordsAndThought() {
        Run run = run("helper", person("hi"));
        Heard.Replied heard = new Heard.Replied("  hello \n", " hmm ", List.of(), new Used(3, 4));
        Turn.Model turn = assertInstanceOf(Turn.Model.class, helper.hear(run, heard).turns().getLast());
        assertEquals("hello", turn.words());
        assertEquals("hmm", turn.thought());
        assertEquals(new Used(3, 4), turn.used());
    }

    @Test
    void oneStepForEachCallInOrderAfterTheModelTurn() {
        Run run = run("helper", person("hi"));
        Run next = helper.hear(run, reply("", call("a", "read", with("path", "x")), call("b", "read", with())));
        assertEquals(4, next.turns().size());
        assertInstanceOf(Turn.Model.class, next.turns().get(1));
        assertEquals(List.of("a", "b"), steps(next).stream().map(step -> step.call().id()).toList());
        assertTrue(steps(next).stream().noneMatch(Turn.Tool::failed));
    }

    // ---- calls become steps: ids ------------------------------------------------------------------

    @Test
    void anEmptyIdBecomesCallOne() {
        Run next = helper.hear(run("helper", person("hi")), reply("", call("", "read", with())));
        assertEquals("call-1", lastStep(next).call().id());
    }


    @Test
    void aNewIdStartsCountingAfterTheIdsAlreadyTaken() {
        Call old = call("a", "read", with());
        Run run = run("helper", person("hi"), model("", null, old), done(old, "x", false), person("more"));
        Run next = helper.hear(run, reply("", call("", "read", with())));
        assertEquals("call-2", lastStep(next).call().id());
    }

    @Test
    void anIdAlreadyInTheRunIsReplaced() {
        Call old = call("a", "read", with());
        Run run = run("helper", person("hi"), model("", null, old), done(old, "x", false), person("more"));
        Run next = helper.hear(run, reply("", call("a", "read", with())));
        assertEquals("call-2", lastStep(next).call().id());
    }

    @Test
    void anIdRepeatedInTheSameAnswerIsReplacedTheSecondTime() {
        Run next = helper.hear(run("helper", person("hi")), reply("", call("x", "read", with()), call("x", "read", with())));
        assertEquals(List.of("x", "call-2"), steps(next).stream().map(step -> step.call().id()).toList());
    }

    @Test
    void aReplacementIdGrowsUntilItIsFree() {
        Call taken = call("call-2", "read", with());
        Run run = run("helper", person("hi"), model("", null, taken), done(taken, "x", false), person("more"));
        // one id is taken, so counting starts at 2, which is taken too: the next free one is call-3
        Run next = helper.hear(run, reply("", call("", "read", with())));
        assertEquals("call-3", lastStep(next).call().id());
    }

    // ---- calls become steps: the six failing rules, in order ------------------------------------------

    @Test
    void aGoodCallWaitsToBeDone() {
        Turn.Tool step = onlyStep(helper, call("a", "read", with("path", "x")));
        assertFalse(step.failed());
        assertNull(step.cameBack());
        assertNull(step.allowed());
    }

    @Test
    void gotoPhaseWithoutANameFailsWithWhatItNeeds() {
        Turn.Tool step = onlyStep(builder, call("a", "goto-phase", with()));
        assertTrue(step.failed());
        assertEquals("goto-phase: it needs name.", step.cameBack());
    }


    @Test
    void gotoPhaseToAnUnknownPhaseListsThePhases() {
        Turn.Tool step = onlyStep(builder, call("a", "goto-phase", with("name", "dream")));
        assertTrue(step.failed());
        assertEquals("There is no phase named dream. The phases are: plan, build, prove.", step.cameBack());
    }


    @Test
    void gotoPhaseWorksAtOnceWhateverTheCapitals() {
        Turn.Tool step = onlyStep(builder, call("a", "goto-phase", with("name", "Build")));
        assertFalse(step.failed());
        assertEquals("Left plan. You are now in build.", step.cameBack());
        assertNull(step.allowed());
    }

    @Test
    void aToolOfAnotherPhaseFailsWithTheToolsOfThisOne() {
        Turn.Tool step = onlyStep(builder, call("a", "write", with("path", "x", "text", "y")));
        assertTrue(step.failed());
        assertEquals("write is not a tool of the plan phase. Its tools are: read, artifact, goto-phase.", step.cameBack());
    }

    @Test
    void thePhaseRuleComesBeforeTheValuesRule() {
        Turn.Tool step = onlyStep(builder, call("a", "write", "not an object"));
        assertEquals("write is not a tool of the plan phase. Its tools are: read, artifact, goto-phase.", step.cameBack());
    }

    @Test
    void aToolCallWithValuesThatAreNotAnObjectFails() {
        Turn.Tool step = onlyStep(helper, call("a", "read", "notes.txt"));
        assertTrue(step.failed());
        assertEquals("read: its values must be a JSON object, a value for each name.", step.cameBack());
    }

    @Test
    void aToolCallMissingRequiredValuesNamesThemAll() {
        assertEquals("write: it needs path, text.", onlyStep(helper, call("a", "write", with())).cameBack());
        assertEquals("write: it needs text.", onlyStep(helper, call("a", "write", with("path", "x"))).cameBack());
    }


    @Test
    void aToolTheEngineNamesButTheHostLacksIsNotAvailable() {
        Turn.Tool step = onlyStep(helper, call("a", "terminal", with("command", "ls")));
        assertTrue(step.failed());
        assertEquals("terminal is not available on this host.", step.cameBack());
    }

    @Test
    void aToolNobodyKnowsFailsWithTheToolsOfThePhase() {
        Turn.Tool step = onlyStep(helper, call("a", "nope", with()));
        assertTrue(step.failed());
        assertEquals("There is no tool named nope. The tools are: read, write, edit, list-files, run-command, artifact.",
                step.cameBack());
    }


    @Test
    void gotoPhaseInAnEngineWithoutPhasesIsAnUnknownTool() {
        Turn.Tool step = onlyStep(helper, call("a", "goto-phase", with("name", "build")));
        assertTrue(step.failed());
        assertTrue(step.cameBack().startsWith("There is no tool named goto-phase."));
    }

    // ---- calls become steps: goto-phase counts at once ---------------------------------------------

    @Test
    void aCallAfterAWorkingGotoPhaseIsJudgedInTheNewPhase() {
        Run next = builder.hear(run("builder", person("hi")), reply("",
                call("a", "goto-phase", with("name", "build")),
                call("b", "write", with("path", "x", "text", "y"))));
        List<Turn.Tool> steps = steps(next);
        assertFalse(steps.get(1).failed());
        assertNull(steps.get(1).cameBack()); // write is a tool of build: it waits to be done
    }


    @Test
    void aFailedGotoPhaseDoesNotMoveTheCallsAfterIt() {
        Run next = builder.hear(run("builder", person("hi")), reply("",
                call("a", "goto-phase", with("name", "dream")),
                call("b", "write", with("path", "x", "text", "y"))));
        assertEquals("write is not a tool of the plan phase. Its tools are: read, artifact, goto-phase.",
                steps(next).get(1).cameBack());
    }

    @Test
    void twoGotoPhasesInOneAnswerGoOneAfterTheOther() {
        Run next = builder.hear(run("builder", person("hi")), reply("",
                call("a", "goto-phase", with("name", "build")),
                call("b", "goto-phase", with("name", "prove"))));
        assertEquals("Left build. You are now in prove.", steps(next).get(1).cameBack());
    }


    // ---- helpers ----------------------------------------------------------------------------------

    /** The run after the model answers with one call, in a run where the person just spoke. */
    private static Turn.Tool onlyStep(Agent agent, Call call) {
        Run next = agent.hear(run(agent.engine().name(), person("hi")), reply("", call));
        return lastStep(next);
    }

    private static void assertRefused(String sentence, Agent agent, Run run, Heard heard) {
        Refused refused = assertThrows(Refused.class, () -> agent.hear(run, heard));
        assertEquals(sentence, refused.getMessage());
    }
}
