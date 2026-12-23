package dry.lane;

import static dry.lane.Fixtures.agent;
import static dry.lane.Fixtures.call;
import static dry.lane.Fixtures.done;
import static dry.lane.Fixtures.endpoint;
import static dry.lane.Fixtures.model;
import static dry.lane.Fixtures.person;
import static dry.lane.Fixtures.reply;
import static dry.lane.Fixtures.run;
import static dry.lane.Fixtures.with;
import static org.junit.jupiter.api.Assertions.*;

import dry.lane.domain.*;
import dry.lane.engine.Agent;
import dry.lane.engine.Prompts;
import java.nio.charset.StandardCharsets;
import java.util.List;
import org.junit.jupiter.api.Test;

/** The prompt (section 7): size, when a run is too long, the notes, the artifacts, the messages. */
class PromptsTest {
    private static final Parts PARTS = new Parts("Write the notes.\n", "  Before {notes} after {asked}.\n");

    /** A helper whose model holds 1000 tokens and answers at most 100 (so too long is above 750). */
    private final Agent small = agent("helper", endpoint(1000, 100), PARTS);

    private static long guess(Turn... turns) {
        long total = 0;
        for (Turn turn : turns) total += Json.compact(turn).getBytes(StandardCharsets.UTF_8).length;
        return total / 3;
    }

    // ---- size -----------------------------------------------------------------------------------

    @Test
    void sizeIsWhatTheServerCountedForTheNewestAnswerPlusAGuessForWhatCameAfter() {
        Turn after = person("x");
        Run run = run("helper", person("hi"), model("a", new Used(1000, 200)), after);
        assertEquals(1200 + guess(after), Prompts.size(small, run));
    }




    @Test
    void withoutAnyUsedTheInstructionsAndTheCardsAreCounted() {
        Turn hi = person("hi");
        long prompt = (small.engine().instructions().getBytes(StandardCharsets.UTF_8).length
                + Json.compact(small.cards()).getBytes(StandardCharsets.UTF_8).length) / 3;
        assertEquals(prompt + guess(hi), Prompts.size(small, run("helper", hi)));
    }

    @Test
    void fullIsTheSizeInPercentOfWhatTheModelHolds() {
        Run run = run("helper", person("hi"), model("a", new Used(400, 100)));
        assertEquals(50, Prompts.full(small, run));
    }


    // ---- too long -------------------------------------------------------------------------------

    @Test
    void tooLongIsAboveThreeQuartersOfWhatItHoldsWhenThatIsTheLowerLimit() {
        // holds 1000, limit 100: min(750, 900) = 750
        assertFalse(Prompts.tooLong(small, run("helper", person("a"), model("a", new Used(750, 0)))));
        assertTrue(Prompts.tooLong(small, run("helper", person("a"), model("a", new Used(751, 0)))));
    }



    @Test
    void withoutAModelTurnInViewNothingCanBeShortened() {
        Run run = run("helper", person("x".repeat(10000)));
        assertFalse(Prompts.canShorten(run));
        assertFalse(Prompts.tooLong(small, run));
    }

    @Test
    void aTooLongRunWantsNotesInsteadOfTheModelsAnswer() {
        Run run = run("helper", person("hi"), model("a", new Used(900, 0)), person("more"));
        assertTrue(assertInstanceOf(Want.Model.class, small.want(run)).notes());
    }


    // ---- the notes turn -------------------------------------------------------------------------

    private static Run shortenFlagged(Turn... turns) {
        return new Run("helper", List.of(turns), false, true);
    }

    @Test
    void theNotesTurnKeepsEverythingSaidSinceTheLastReply() {
        Run run = shortenFlagged(person("old"), model("answer", null), person("one"), person("two"));
        Run next = small.hear(run, new dry.lane.domain.Heard.Replied("my notes", "", List.of(), new Used(7, 8)));
        Turn.Notes notes = assertInstanceOf(Turn.Notes.class, next.turns().getLast());
        assertEquals("my notes", notes.words());
        assertEquals("one\n\ntwo", notes.asked());
        assertEquals(new Used(7, 8), notes.used());
        assertFalse(next.shorten());
    }

    @Test
    void aModelAnswerWithCallsDoesNotEndWhatWasAsked() {
        Call read = call("a", "read", with());
        Run run = shortenFlagged(person("first"), model("", null, read), done(read, "x", false), person("second"));
        assertEquals("first\n\nsecond", Prompts.notRepliedTo(run));
    }


    @Test
    void callsInTheNotesAnswerAreIgnored() {
        Run run = shortenFlagged(person("hi"), model("answer", null));
        Run next = small.hear(run, reply("my notes", call("a", "read", with())));
        assertEquals(3, next.turns().size());
        assertInstanceOf(Turn.Notes.class, next.turns().getLast());
    }

    // ---- the notes message and the question for notes --------------------------------------------

    private static String firstMessage(Agent agent, Run run) {
        return Prompts.ask(agent, run, false).messages().getFirst().content();
    }

    @Test
    void theNotesMessageIsTheReadTheNotesTextWithNotesAndAskedFilledIn() {
        Run run = run("helper", new Turn.Notes("the notes", "what was asked", null));
        assertEquals("Before the notes after what was asked.", firstMessage(small, run));
    }

    @Test
    void whenNothingWaitsForAnAnswerTheNotesMessageSaysSo() {
        Run run = run("helper", new Turn.Notes("the notes", "", null));
        assertEquals("Before the notes after Nothing waits for an answer..", firstMessage(small, run));
    }

    @Test
    void anAskedWrittenInsideTheNotesStaysAsItIs() {
        Run run = run("helper", new Turn.Notes("see {asked} here", "Q", null));
        assertEquals("Before see {asked} here after Q.", firstMessage(small, run));
    }


    // ---- turns for notes: results cut only when it does not fit ------------------------------------

    private static Run withBigResult(String result) {
        Call read = call("c1", "read", with());
        return new Run("helper", List.of(person("go"), model("", new Used(900, 50), read), done(read, result, false)), false, true);
    }

    private static Message toolMessage(Prompt prompt) {
        return prompt.messages().stream().filter(message -> message.role().equals("tool")).findFirst().orElseThrow();
    }

    @Test
    void theQuestionForNotesComesLastAsAUserMessageTrimmed() {
        Prompt prompt = Prompts.ask(small, withBigResult("x"), true);
        Message last = prompt.messages().getLast();
        assertEquals("user", last.role());
        assertEquals("Write the notes.", last.content());
        assertEquals(4, prompt.messages().size());
    }

    @Test
    void aToolResultIsCutToTwoThousandBytesOnlyWhenTheRunDoesNotFit() {
        Prompt prompt = Prompts.ask(small, withBigResult("a".repeat(5000)), true);
        assertEquals("a".repeat(2000) + "\n[The rest is left out here.]", toolMessage(prompt).content());
    }



    @Test
    void theCutFallsBetweenCharactersNeverInsideOne() {
        // 4500 bytes of three-byte characters: byte 2000 is inside a character, so the cut is at 1998
        Prompt prompt = Prompts.ask(small, withBigResult("€".repeat(1500)), true);
        assertEquals("€".repeat(666) + "\n[The rest is left out here.]", toolMessage(prompt).content());
    }

    @Test
    void noArtifactsGoWithTheQuestionForNotes() {
        Prompt prompt = Prompts.ask(small, withBigResult("x"), true);
        assertFalse(prompt.messages().stream().anyMatch(message -> message.content().startsWith("Your artifacts now:")));
    }

    // ---- artifacts go last -----------------------------------------------------------------------

    private static Prompt promptOf(Message... messages) {
        return new Prompt("system", List.of(messages), List.<Card>of(), false);
    }

    @Test
    void artifactsAreAppendedToTheLastUserMessageAfterABlankLine() {
        Prompt with = Prompts.withArtifacts(promptOf(Message.user("hi")), "Your artifacts now:\n\nx");
        assertEquals(1, with.messages().size());
        assertEquals("hi\n\nYour artifacts now:\n\nx", with.messages().getFirst().content());
    }

    @Test
    void artifactsAreAUserMessageOfTheirOwnAfterAnythingButAUserMessage() {
        Message assistant = new Message("assistant", "ok", List.of(), null);
        Prompt with = Prompts.withArtifacts(promptOf(Message.user("hi"), assistant), "ARTIFACTS");
        assertEquals(3, with.messages().size());
        assertEquals(Message.user("ARTIFACTS"), with.messages().getLast());
    }




    // ---- messages -------------------------------------------------------------------------------

    @Test
    void aFailedToolResultStartsWithFailed() {
        Call read = call("c1", "read", with());
        Run run = run("helper", person("hi"), model("", null, read), done(read, "no such file", true));
        Message tool = toolMessage(Prompts.ask(small, run, false));
        assertEquals("Failed: no such file", tool.content());
        assertEquals("c1", tool.callId());
    }



    @Test
    void onlyTheTurnsFromTheNewestNotesAreSent() {
        Run run = run("helper", person("old"), model("old answer", null), new Turn.Notes("n", "", null), person("new"));
        List<Message> messages = Prompts.ask(small, run, false).messages();
        assertEquals(2, messages.size());
        assertEquals("new", messages.getLast().content());
    }

    // ---- system, tools and must_call --------------------------------------------------------------

    private static Run inBuildPhase() {
        Call go = call("g", "goto-phase", with("name", "build"));
        return run("builder", person("hi"), model("", null, go), done(go, "Left plan. You are now in build.", false));
    }


    @Test
    void anEngineWithPhasesAddsTheSectionAfterABlankLine() {
        Agent builder = agent("builder");
        Prompt prompt = Prompts.ask(builder, run("builder", person("hi")), false);
        assertTrue(prompt.system().startsWith(builder.engine().instructions() + "\n\n## Phases\n\nThe plan:\n1. **plan** ← now"));
        assertEquals(List.of("read", "artifact", "goto-phase"), prompt.tools().stream().map(Card::name).toList());
    }

    @Test
    void mustCallOnlyInAPhaseWhoseResponseIsCall() {
        Agent builder = agent("builder");
        assertFalse(Prompts.ask(builder, run("builder", person("hi")), false).mustCall());
        Prompt inBuild = Prompts.ask(builder, inBuildPhase(), false);
        assertTrue(inBuild.mustCall());
        assertEquals(List.of("read", "write", "edit", "run-command", "artifact", "goto-phase"),
                inBuild.tools().stream().map(Card::name).toList());
    }

}
