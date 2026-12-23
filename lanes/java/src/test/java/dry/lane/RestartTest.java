package dry.lane;

import static org.junit.jupiter.api.Assertions.*;

import dry.lane.domain.*;
import dry.lane.engine.EngineFiles;
import dry.lane.host.Events;
import dry.lane.host.Instances;
import dry.lane.model.ModelClient;
import dry.lane.telemetry.Telemetry;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** Ids are never used twice, and what is kept on disk is read back by the next Instances. No model is asked. */
class RestartTest {
    @TempDir
    Path state;

    private final Telemetry telemetry = new Telemetry("");

    @AfterEach
    void closeTelemetry() {
        telemetry.close();
    }

    /** What the Spring configuration builds, by hand: the mock endpoint makes a client but sends no request. */
    private Instances instances() {
        var model = new ModelClient(EngineFiles.endpoint(Fixtures.SHARED.resolve("models/mock.md")), telemetry.tracer());
        return new Instances(state, Fixtures.FILES, model, telemetry, new Events());
    }

    private static Summary startHelper(Instances instances, String words, Pace pace) {
        return instances.start("helper", null, words, Mode.NATIVE, pace);
    }

    /** Pace step: the run waits before asking the model, so the saved file is complete once it says paused. */
    private static void waitUntilPaused(Instances instances, String id) throws InterruptedException {
        long deadline = System.nanoTime() + 5_000_000_000L;
        while (instances.get(id).summary().doing().state() != Doing.State.PAUSED && System.nanoTime() < deadline) {
            Thread.sleep(10);
        }
        assertEquals(Doing.State.PAUSED, instances.get(id).summary().doing().state());
    }

    @Test
    void anIdIsNotUsedAgainAfterTheInstanceIsRemoved() {
        Instances instances = instances();
        assertEquals("helper-1", startHelper(instances, null, Pace.RUN).id());
        instances.remove("helper-1");
        assertTrue(instances.list().isEmpty());
        assertEquals("helper-2", startHelper(instances, null, Pace.RUN).id());
    }

    @Test
    void theCountsAreKeptForEachEngine() {
        Instances instances = instances();
        startHelper(instances, null, Pace.RUN);
        assertEquals("builder-1", instances.start("builder", null, null, null, null).id());
        assertEquals("helper-2", startHelper(instances, null, Pace.RUN).id());
    }

    @Test
    void anIdIsNotUsedAgainAfterARestartEither() {
        Instances first = instances();
        startHelper(first, null, Pace.RUN);
        first.remove("helper-1");
        assertEquals("helper-2", startHelper(instances(), null, Pace.RUN).id());
    }

    @Test
    void anInstanceIsReadBackByTheNextInstancesOverTheSameFolder() throws InterruptedException {
        Instances first = instances();
        startHelper(first, "hello", Pace.STEP);
        waitUntilPaused(first, "helper-1");

        Instances second = instances();
        assertEquals(List.of("helper-1"), second.list().stream().map(Summary::id).toList());
        Run run = second.get("helper-1").shown().run();
        assertEquals(List.of(new Turn.Person("hello")), run.turns());
        waitUntilPaused(second, "helper-1");
        assertEquals("helper-2", startHelper(second, null, Pace.RUN).id());
    }

    @Test
    void anInstanceStartedWithoutWordsIsReadBackToo() {
        startHelper(instances(), null, Pace.RUN);
        assertEquals(List.of("helper-1"), instances().list().stream().map(Summary::id).toList());
    }

    @Test
    void aStepThePersonAllowedThatHasNoResultComesBackFailed() throws IOException, InterruptedException {
        Instances first = instances();
        startHelper(first, "hello", Pace.STEP);
        waitUntilPaused(first, "helper-1");

        Path file = state.resolve("instances/helper-1/instance.json");
        Files.writeString(file, """
                {"id":"helper-1","name":"helper-1","serial":1,"mode":"native","pace":"step",
                 "run":{"engine":"helper","stopped":false,"shorten":false,"turns":[
                   {"kind":"person","words":"list it"},
                   {"kind":"model","words":"","thought":"","used":null,
                    "calls":[{"id":"c1","name":"run-command","with":{"command":"ls"}}]},
                   {"kind":"tool","call":{"id":"c1","name":"run-command","with":{"command":"ls"}},
                    "allowed":true,"came_back":null,"failed":false}]}}
                """);

        Instances second = instances();
        Run run = second.get("helper-1").shown().run();
        Turn.Tool step = assertInstanceOf(Turn.Tool.class, run.turns().get(2));
        assertEquals("Stopped before it answered. It may have run.", step.cameBack());
        assertTrue(step.failed());
        assertEquals(true, step.allowed());
        waitUntilPaused(second, "helper-1");
    }

    @Test
    void aStepThePersonWasStillAskedAboutKeepsWaiting() throws IOException, InterruptedException {
        Instances first = instances();
        startHelper(first, "hello", Pace.STEP);
        waitUntilPaused(first, "helper-1");

        Files.writeString(state.resolve("instances/helper-1/instance.json"), """
                {"id":"helper-1","name":"helper-1","serial":1,"mode":"native","pace":"step",
                 "run":{"engine":"helper","stopped":false,"shorten":false,"turns":[
                   {"kind":"person","words":"list it"},
                   {"kind":"model","words":"","thought":"","used":null,
                    "calls":[{"id":"c1","name":"run-command","with":{"command":"ls"}}]},
                   {"kind":"tool","call":{"id":"c1","name":"run-command","with":{"command":"ls"}},
                    "allowed":null,"came_back":null,"failed":false}]}}
                """);

        Instances second = instances();
        Turn.Tool step = assertInstanceOf(Turn.Tool.class, second.get("helper-1").shown().run().turns().get(2));
        assertFalse(step.failed());
        assertEquals(Doing.State.ASKING, second.get("helper-1").summary().doing().state());
    }
}
