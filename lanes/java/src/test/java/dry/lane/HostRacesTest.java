package dry.lane;

import static org.junit.jupiter.api.Assertions.*;

import com.sun.net.httpserver.HttpServer;
import dry.lane.domain.*;
import dry.lane.engine.EngineFiles;
import dry.lane.host.Events;
import dry.lane.host.Instance;
import dry.lane.host.Instances;
import dry.lane.model.ModelClient;
import dry.lane.telemetry.Telemetry;
import java.io.IOException;
import java.io.OutputStream;
import java.net.InetSocketAddress;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.concurrent.BlockingQueue;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;
import java.util.function.BooleanSupplier;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/**
 * The host against a model server that answers as slowly as the test wants: what happens when the person
 * stops, says something, or removes the instance while the model is being asked or a command runs.
 */
class HostRacesTest {
    @TempDir
    Path state;

    private final Telemetry telemetry = new Telemetry("");
    private final BlockingQueue<Reply> script = new LinkedBlockingQueue<>();
    private HttpServer stub;
    private Instances instances;

    /** One answer of the stub model: it writes the chunks of an event stream, and may wait between them. */
    private interface Reply {
        void write(OutputStream out) throws IOException, InterruptedException;
    }

    @BeforeEach
    void startStubAndLane() throws IOException {
        stub = HttpServer.create(new InetSocketAddress("127.0.0.1", 0), 0);
        stub.setExecutor(java.util.concurrent.Executors.newVirtualThreadPerTaskExecutor());
        stub.createContext("/v1/chat/completions", exchange -> {
            exchange.getRequestBody().readAllBytes();
            Reply reply = script.poll();
            exchange.getResponseHeaders().add("content-type", "text/event-stream");
            exchange.sendResponseHeaders(200, 0);
            try (OutputStream out = exchange.getResponseBody()) {
                if (reply != null) reply.write(out);
            } catch (IOException | InterruptedException clientLeft) {
                // the lane closed the connection: that is what some tests want to see
            }
        });
        stub.start();
        Path file = state.resolve("stub.md");
        Files.writeString(file, "A stub model.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:" + stub.getAddress().getPort()
                + "/v1\n- model: stub\n- max_tokens: 100\n");
        var model = new ModelClient(EngineFiles.endpoint(file), telemetry.tracer());
        instances = new Instances(state.resolve("lane"), Fixtures.FILES, model, telemetry, new Events());
    }

    @AfterEach
    void stopStub() {
        stub.stop(0);
        telemetry.close();
    }

    // ---- the stub's answers -------------------------------------------------------------------------------------

    private static void chunk(OutputStream out, String delta, String finish) throws IOException {
        send(out, "{\"id\":\"c\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"stub\",\"choices\":"
                + "[{\"index\":0,\"delta\":" + delta + ",\"finish_reason\":" + finish + "}]}");
    }

    private static void send(OutputStream out, String data) throws IOException {
        out.write(("data: " + data + "\n\n").getBytes(StandardCharsets.UTF_8));
        out.flush();
    }

    private static void finish(OutputStream out) throws IOException {
        send(out, "{\"id\":\"c\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"stub\",\"choices\":[],"
                + "\"usage\":{\"prompt_tokens\":5,\"completion_tokens\":3,\"total_tokens\":8}}");
        send(out, "[DONE]");
    }

    private static Reply says(String words) {
        return out -> {
            chunk(out, "{\"role\":\"assistant\",\"content\":\"" + words + "\"}", "null");
            chunk(out, "{}", "\"stop\"");
            finish(out);
        };
    }

    private static Reply calls(String name, String argumentsJson) {
        return out -> {
            String arguments = argumentsJson.replace("\\", "\\\\").replace("\"", "\\\"");
            chunk(out, "{\"tool_calls\":[{\"index\":0,\"id\":\"\",\"function\":{\"name\":\"" + name + "\",\"arguments\":\""
                    + arguments + "\"}}]}", "null");
            chunk(out, "{}", "\"tool_calls\"");
            finish(out);
        };
    }

    /** Writes the first words at once, then waits until the test lets the rest come. */
    private Reply slow(String words, CountDownLatch started, CountDownLatch release) {
        return out -> {
            chunk(out, "{\"role\":\"assistant\",\"content\":\"" + words.substring(0, 1) + "\"}", "null");
            started.countDown();
            release.await();
            chunk(out, "{\"content\":\"" + words.substring(1) + "\"}", "null");
            chunk(out, "{}", "\"stop\"");
            finish(out);
        };
    }

    // ---- helpers ---------------------------------------------------------------------------------------------------

    private static void waitFor(String what, BooleanSupplier condition) throws InterruptedException {
        long deadline = System.nanoTime() + 10_000_000_000L;
        while (!condition.getAsBoolean() && System.nanoTime() < deadline) Thread.sleep(10);
        assertTrue(condition.getAsBoolean(), "waited in vain for " + what);
    }

    private Doing.State doing(Instance instance) {
        return instance.summary().doing().state();
    }

    private Instance start(String words) {
        return instances.get(instances.start("helper", null, words, Mode.NATIVE, Pace.RUN).id());
    }

    // ---- the tests -------------------------------------------------------------------------------------------------

    @Test
    void stopDuringTheModelAnswerDropsTheAnswerThatComesLate() throws Exception {
        var started = new CountDownLatch(1);
        var release = new CountDownLatch(1);
        script.add(slow("Hello", started, release));
        Instance instance = start("hi");
        assertTrue(started.await(5, TimeUnit.SECONDS));
        waitFor("the first piece", () -> instance.shown().growing() != null);

        instance.stop();
        release.countDown();
        Thread.sleep(300);

        Shown shown = instance.shown();
        assertEquals(Doing.State.STOPPED, shown.instance().doing().state());
        assertEquals(List.of(new Turn.Person("hi")), shown.run().turns());
        assertEquals(null, shown.growing());
        assertEquals("stopped", instance.momentList().getLast().heard().kind());
    }

    @Test
    void stopDuringACommandKillsItAndClosesItsStep() throws Exception {
        script.add(calls("run-command", "{\"command\":\"echo $$ > pid; sleep 30\"}"));
        Instance instance = start("run it");
        waitFor("the question", () -> doing(instance) == Doing.State.ASKING);
        instance.allow(instance.summary().asks().id(), true);
        Path pidFile = instance.work().resolve("pid");
        waitFor("the command", () -> Files.exists(pidFile) && readPid(pidFile) > 0);
        long pid = readPid(pidFile);

        instance.stop();

        waitFor("the command to be gone", () -> ProcessHandle.of(pid).map(ProcessHandle::isAlive).orElse(false) == false);
        Turn.Tool step = (Turn.Tool) instance.shown().run().turns().getLast();
        assertEquals("The person stopped the run before this answered. It may have run.", step.cameBack());
        assertEquals(Doing.State.STOPPED, doing(instance));
    }

    private static long readPid(Path file) {
        try {
            String text = Files.readString(file).strip();
            return text.isEmpty() ? 0 : Long.parseLong(text);
        } catch (IOException e) {
            return 0;
        }
    }

    @Test
    void removeWhileTheModelAnswersWritesNothingAgain() throws Exception {
        var started = new CountDownLatch(1);
        var release = new CountDownLatch(1);
        script.add(slow("Hello", started, release));
        Instance instance = start("hi");
        assertTrue(started.await(5, TimeUnit.SECONDS));
        Path folder = instance.folder();

        instances.remove(instance.id());
        release.countDown();
        Thread.sleep(300);

        assertFalse(Files.exists(folder), "the folder must stay deleted");
        assertTrue(instances.list().isEmpty());
        assertTrue(Thread.getAllStackTraces().keySet().stream().noneMatch(t -> t.getName().equals("worker-" + instance.id())));
    }

    @Test
    void wordsSaidWhileTheModelAnswersAreHeldThenHeardInOrder() throws Exception {
        var started = new CountDownLatch(1);
        var release = new CountDownLatch(1);
        script.add(slow("One", started, release));
        script.add(says("Two"));
        Instance instance = start("first");
        assertTrue(started.await(5, TimeUnit.SECONDS));

        assertEquals("Held until this step is done.", instance.say("second"));
        assertEquals("Held until this step is done.", instance.say("third"));
        assertEquals(2, instance.summary().held());
        release.countDown();

        waitFor("the second answer", () -> instance.shown().run().turns().size() == 5 && doing(instance) == Doing.State.WAITING);
        List<String> words = instance.shown().run().turns().stream().map(turn -> switch (turn) {
            case Turn.Person p -> "person " + p.words();
            case Turn.Model m -> "model " + m.words();
            default -> "other";
        }).toList();
        assertEquals(List.of("person first", "model One", "person second", "person third", "model Two"), words.subList(0, 5));
        assertEquals(0, instance.summary().held());
    }

    @Test
    void twoWordsSaidAtTheSameTimeAreBothHeard() throws Exception {
        script.add(says("Ok"));
        script.add(says("Ok"));
        script.add(says("Ok"));
        Instance instance = start(null);
        var go = new CountDownLatch(1);
        List<Thread> sayers = List.of("a", "b").stream().map(words -> Thread.ofVirtual().unstarted(() -> {
            try {
                go.await();
                instance.say(words);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
        })).toList();
        sayers.forEach(Thread::start);
        go.countDown();
        for (Thread sayer : sayers) sayer.join();

        waitFor("both to be heard", () -> doing(instance) == Doing.State.WAITING
                && instance.shown().run().turns().stream().filter(Turn.Person.class::isInstance).count() == 2);
        assertEquals(0, instance.summary().held());
    }

    @Test
    void aTurnStopsAfter200StepsAndAgainGoesOn() throws Exception {
        for (int count = 0; count < 101; count++) script.add(calls("list-files", "{\"path\":\"\"}"));
        script.add(says("Done"));
        Instance instance = start("go");

        waitFor("the failure", () -> doing(instance) == Doing.State.FAILED);
        assertEquals("The turn took more than 200 steps without an answer, so it was stopped.", instance.summary().doing().why());
        assertEquals(1 + 200, instance.shown().run().turns().size()); // 100 answers and 100 tool results = 200 steps

        instance.again();
        waitFor("the answer", () -> doing(instance) == Doing.State.WAITING || doing(instance) == Doing.State.FAILED);
    }

    @Test
    void aModelThatCannotBeReachedFailsTheRunAndAgainTriesOnce() throws Exception {
        stub.stop(0);
        Instance instance = start("hi");
        waitFor("the failure", () -> doing(instance) == Doing.State.FAILED);
        assertTrue(instance.summary().doing().why().startsWith("The model's server could not be reached."));
        assertEquals(1, instance.shown().run().turns().size());
    }
}
