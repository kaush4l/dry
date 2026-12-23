package dry.lane.host;

import dry.lane.domain.*;
import dry.lane.engine.Agent;
import dry.lane.engine.Agent.Waits;
import dry.lane.engine.Artifacts;
import dry.lane.engine.Phases;
import dry.lane.engine.Prompts;
import dry.lane.engine.Refused;
import dry.lane.engine.Served;
import dry.lane.mcp.ServerFailed;
import dry.lane.mcp.Servers;
import dry.lane.model.ModelClient;
import dry.lane.model.ModelFailed;
import dry.lane.telemetry.Telemetry;
import dry.lane.tools.ToolResult;
import dry.lane.tools.Tools;
import dry.lane.tools.WorkFiles;
import io.opentelemetry.api.trace.Span;
import io.opentelemetry.context.Context;
import io.opentelemetry.context.Scope;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.time.Instant;
import java.time.ZonedDateTime;
import java.time.temporal.ChronoUnit;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Deque;
import java.util.List;
import java.util.Map;

/**
 * One running conversation: its run (the only state) and the host that does what the run waits for.
 *
 * One lock: every method that reads or changes the state is synchronized on this instance and short.
 * One worker: a virtual thread that goes round {@link #step()} while the host has something to do, and
 * ends when it has not; whatever changes that (a word, a press of step, a restart) starts it again.
 * Only the model ask and the tool run happen outside the lock, as a job (the Want being done) that Stop can cancel.
 * What the instance is doing is never stored: {@link #doing()} reads it from the run and the few flags.
 */
public final class Instance {
    static final int MOST_STEPS = 200;
    static final int MOST_MOMENTS = 200;
    private static final long GROWING_GAP_NANOS = 50_000_000L; // at most 20 growing events a second

    /** What is kept in instance.json. */
    public record Saved(String id, String name, int serial, Mode mode, Pace pace, Run run) {}

    private final Saved saved;
    private final Agent engineAgent;     // without the cards of the servers' tools: see agent()
    private final Servers servers;        // the MCP servers of this instance, in memory only
    private final ModelClient model;
    private final Telemetry telemetry;
    private final Events events;
    private final Path folder;

    // Everything below is guarded by the lock (this).
    private Run run;
    private Pace pace;
    private String failure;           // why the host failed, until `again`, a word or a stop
    private boolean stepPressed;      // pace step: the person pressed step, one step may be done
    private Growing growing;
    private Growing unsent;           // newer growing words held back by the 20 a second limit
    private long lastGrowingSent;
    private int version;
    private int lastSeq;
    private final Deque<String> held = new ArrayDeque<>();
    private final List<MomentShown> moments = new ArrayList<>();
    private Thread worker;            // goes round step(); null when the host has nothing to do
    private Want job;                 // what the worker is out doing, outside the lock (asking the model, running a tool); null otherwise. Stop cancels it by interrupting the worker.
    private boolean removed;          // nothing is written to the folder any more

    public Instance(Saved saved, Agent agent, ModelClient model, Telemetry telemetry, Events events, Path folder) {
        this.saved = saved;
        this.engineAgent = agent;
        this.model = model;
        this.telemetry = telemetry;
        this.events = events;
        this.folder = folder;
        this.pace = saved.pace();
        this.run = closeUnanswered(saved.run());
        try {
            Files.createDirectories(work());
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
        this.servers = new Servers(engineAgent.engine().mcp(), work());
    }

    /** The agent for now: the engine's own cards, and those of the servers' tools that were listed (they are kept in memory, 17.4). */
    private Agent agent() {
        Map<String, List<Card>> listed = servers.cards();
        return listed.isEmpty() ? engineAgent : engineAgent.withServed(listed);
    }

    /** After a restart a step the person allowed that has no result may have run: it is closed as failed. */
    private static Run closeUnanswered(Run run) {
        return run.withTurns(run.turns().stream().map(turn -> turn instanceof Turn.Tool step
                && Boolean.TRUE.equals(step.allowed()) && step.waits()
                ? step.closed("Stopped before it answered. It may have run.", true) : turn).toList());
    }

    // ---- the host: the worker and its one step ------------------------------------------------------------

    /** Start the worker when there is work and none runs. The turn stays in the trace of the request that called. */
    private void nudge() {
        if (worker != null || hostWork() == null) return;
        Context caller = Context.current();
        worker = Thread.ofVirtual().name("worker-" + saved.id()).unstarted(() -> turn(caller));
        worker.start();
    }

    /** One turn: steps until the host has nothing to do, at most 200. */
    private void turn(Context caller) {
        Span span = telemetry.tracer().spanBuilder("dry.turn").setParent(caller)
                .setAttribute("dry.instance", saved.id()).setAttribute("dry.engine", engineAgent.engine().name()).startSpan();
        try (Scope scope = span.makeCurrent()) {
            for (int done = 0; step(done); done++) { }
        } catch (RuntimeException broke) {
            broke.printStackTrace();
            synchronized (this) {
                worker = null;
                job = null;
                fail("The run broke: " + broke);
            }
        } finally {
            span.end();
        }
    }

    /** The whole host, the place for the first breakpoint: want, then act, then hear. False: stop going round. */
    private boolean step(int done) {
        Want job = takeJob(done);
        if (job == null) return false;
        Span span = telemetry.tracer().spanBuilder("dry.step").startSpan();
        try (Scope scope = span.makeCurrent()) {
            long started = System.nanoTime();
            Prompt asked = null;
            Heard heard;
            switch (job) {
                case Want.Model m -> {
                    Want.Model listed = listServers(m); // the servers the request needs are started and listed first, then the prompt has their cards
                    if (listed == null) return true;    // one could not be started, or the person stopped: takeJob decides what follows
                    job = listed;
                    asked = listed.notes() ? listed.prompt() : Prompts.withArtifacts(listed.prompt(), Artifacts.show(work(), ZonedDateTime.now()));
                    heard = askModel(job, asked);
                }
                case Want.Tool t -> heard = runTool(t);
                default -> throw new IllegalStateException("not a step: " + job);
            }
            if (heard == null) return true; // the ask failed or was cancelled: takeJob decides what follows
            Moment moment = hearFromHost(job, heard, asked, (System.nanoTime() - started) / 1_000_000);
            if (moment != null) {
                span.setAttribute("dry.want", moment.before());
                span.setAttribute("dry.heard", heard.kind());
                span.setAttribute("dry.moment", moment.seq());
                span.setAttribute("dry.turns", moment.turnsAfter());
                if (moment.phase() != null) span.setAttribute("dry.phase", moment.phase());
            }
            return true;
        } finally {
            span.end();
        }
    }

    /** Under the lock: what the run wants now, as a job; null (and the worker ends) when the host has nothing to do. */
    private synchronized Want takeJob(int done) {
        Waits waits = hostWork();
        if (waits == null) {
            worker = null;
            return null;
        }
        if (done == MOST_STEPS) {
            worker = null;
            fail("The turn took more than " + MOST_STEPS + " steps without an answer, so it was stopped.");
            return null;
        }
        stepPressed = false;
        job = agent().want(run);
        return job;
    }

    /** What the host does now (the model, notes or a tool of this host), or null: it waits for words, the person,
     *  the page, a press of step, or for a failure to be cleared. */
    private Waits hostWork() { return failure == null && !removed && (pace == Pace.RUN || stepPressed) ? hostDoes() : null; }

    /** What the run waits for, when it is the host that does it: the model, notes or a tool run here. */
    private Waits hostDoes() {
        Waits waits = agent().waits(run);
        return switch (waits) {
            case MODEL, NOTES -> waits;
            case TOOL -> Tools.pageDoesIt(run.waiting().call().name(), saved.mode()) ? null : waits;
            default -> null;
        };
    }

    /**
     * Before the model is asked: each MCP server the request needs (the phase offers a tool of it, the person said yes) is
     * started when it does not run and listed when it never was (17.4). While that is done the instance is `thinking`, and
     * with no time limit. Gives the same want again, now with the servers' cards in its prompt; null when a server could not
     * be started or listed (the instance fails, with why) or the person stopped.
     */
    private Want.Model listServers(Want.Model job) {
        try {
            for (Server server : agent().serversNeeded(runNow())) servers.listed(server);
        } catch (ServerFailed failed) {
            synchronized (this) {
                if (finish(job)) fail(failed.getMessage());
            }
            return null;
        } catch (InterruptedException stopped) {
            return null; // Stop cancelled the job and ended the servers
        }
        synchronized (this) {
            if (this.job != job) { // cancelled meanwhile
                Thread.interrupted();
                return null;
            }
            Want.Model fresh = (Want.Model) agent().want(run);
            this.job = fresh;
            return fresh;
        }
    }

    private synchronized Run runNow() { return run; }

    private Heard askModel(Want job, Prompt asked) {
        try {
            return model.ask(asked, now -> growing(job, now));
        } catch (ModelFailed failed) {
            synchronized (this) {
                if (finish(job)) fail(failed.getMessage());
            }
            return null;
        } finally {
            growing(job, null);
        }
    }

    private Heard runTool(Want.Tool want) {
        Span span = telemetry.tracer().spanBuilder("dry.tool.run").setAttribute("dry.tool", want.call().name()).startSpan();
        try (Scope scope = span.makeCurrent()) {
            ToolResult result = Served.apart(engineAgent.engine().mcp(), want.call().name()) instanceof Served.Part part
                    ? runServed(want.call(), part) : Tools.run(want.call(), work());
            span.setAttribute("dry.failed", result.failed());
            return new Heard.CameBack(result.words(), result.failed());
        } catch (InterruptedException stopped) {
            return new Heard.CameBack("The person stopped the run before this answered. It may have run.", true); // dropped: the job was cancelled
        } finally {
            span.end();
        }
    }

    /** A call of a MCP server's tool (17.5). On this machine the person's yes is looked up in the run again before anything starts. */
    private ToolResult runServed(Call call, Served.Part part) throws InterruptedException {
        Run now = runNow();
        if (!Boolean.TRUE.equals(now.servers().get(part.server().name()))) {
            return ToolResult.fail(call.name() + ": not run. On this machine the person is asked before an MCP server starts, and nobody said yes to "
                    + part.server().name() + ".");
        }
        return servers.call(part.server(), part.tool(), call.with(), now.personTurns());
    }

    /** Under the lock: true when the job was not cancelled meanwhile, and it is over now. A cancelled one is dropped. */
    private boolean finish(Want job) {
        if (this.job != job) {
            Thread.interrupted(); // a stop that came as the job ended must not stop the next one
            return false;
        }
        this.job = null;
        return true;
    }

    /** What the host heard from its job, unless Stop or Remove came first. Null when dropped or refused. */
    private synchronized Moment hearFromHost(Want job, Heard heard, Prompt asked, long ms) {
        if (!finish(job)) return null;
        try {
            Moment moment = hear(heard, asked, ms);
            drainHeld();
            return moment;
        } catch (Refused refused) {
            fail(refused.getMessage());
            return null;
        }
    }

    // ---- hearing: the one place the run changes -------------------------------------------------------------

    /** Tell the run, record the moment, log it, announce it. Throws Refused (run unchanged) when it cannot be heard. */
    private Moment hear(Heard heard, Prompt asked, long ms) {
        Run old = run;
        String before = agent().waits(old).kind;
        run = agent().hear(old, heard);
        Span at = Span.current();
        var moment = new Moment(++lastSeq, Instant.now().truncatedTo(ChronoUnit.MILLIS).toString(), heard, before,
                agent().waits(run).kind, old.turns().size(), run.turns().size(), phaseName(), ms,
                at.getSpanContext().getTraceId(), at.getSpanContext().getSpanId());
        moments.add(new MomentShown(moment, old, run, asked));
        if (moments.size() > MOST_MOMENTS) moments.removeFirst();
        changed();
        events.publish("moment", Map.of("id", saved.id(), "moment", moment));
        System.out.println(logLine(moment, heard));
        return moment;
    }

    /** What the person said meanwhile is heard, oldest first, as soon as the engine can hear it. */
    private void drainHeld() {
        while (!held.isEmpty()) {
            try {
                hear(new Heard.Said(held.peekFirst()), null, 0);
                held.removeFirst();
            } catch (Refused cannotYet) {
                return;
            }
        }
    }

    /** The API's hearing: what the engine refuses is a 409 with its sentence. */
    private Moment hearOrReject(Heard heard) {
        try {
            return hear(heard, null, 0);
        } catch (Refused refused) {
            throw Rejected.notNow(refused.getMessage());
        }
    }

    // ---- what the API does -------------------------------------------------------------------------------------

    /** The person says something. Held while the host is out on a job, or a tool is the one waiting. */
    public synchronized String say(String words) {
        if (words == null || words.isBlank()) throw Rejected.badRequest("Say something first.");
        failure = null;
        if (job != null || agent().waits(run) == Waits.TOOL) {
            held.addLast(words);
            changed();
            return "Held until this step is done.";
        }
        hearOrReject(new Heard.Said(words));
        nudge();
        return "Said.";
    }

    public synchronized String allow(String call, boolean yes) {
        Call asked = agent().asked(run); // a step's call, or the question about starting a server
        if (asked == null || !asked.id().equals(call)) {
            throw new Rejected(409, "stale", "That question is no longer the one waiting.");
        }
        hearOrReject(new Heard.Allowed(yes));
        nudge();
        return yes ? "Allowed." : "Refused.";
    }

    /** The page did a tool (embedded mode) and gives its words and the folder's text files back. */
    public synchronized String cameBack(String call, String words, boolean failedTool, Map<String, String> files) {
        if (saved.mode() != Mode.EMBEDDED || agent().waits(run) != Waits.TOOL
                || !Tools.pageDoesIt(run.waiting().call().name(), saved.mode())) {
            throw Rejected.notNow("No tool waits for the page.");
        }
        if (!run.waiting().call().id().equals(call)) throw new Rejected(409, "stale", "That call is no longer the one waiting.");
        if (files != null) {
            try {
                WorkFiles.replaceWith(work(), files);
            } catch (Refused refused) {
                throw Rejected.badRequest(refused.getMessage());
            }
        }
        hearOrReject(new Heard.CameBack(words, failedTool));
        drainHeld(); // what was said meanwhile is heard before the model is asked again
        nudge();
        return "Heard.";
    }

    public synchronized String shorten() {
        if (doing().state() == Doing.State.THINKING) {
            throw Rejected.notNow("The model is answering. Shorten the run once that is done.");
        }
        hearOrReject(new Heard.Shorten());
        nudge();
        return "Shortening.";
    }

    /** Stop: cancel the job, drop the held words, hear stopped. An answer that comes late is dropped. */
    public synchronized String stop() {
        cancel();
        servers.endAll(); // the wait for a server is given up, every server is ended and forgotten (17.9)
        held.clear();
        failure = null;
        stepPressed = false;
        hearOrReject(new Heard.Stopped());
        return "Stopped.";
    }

    /** Remove: cancel the job and wait a moment for the worker, so it writes nothing once the folder is deleted. */
    void remove() {
        Thread ending;
        synchronized (this) {
            removed = true;
            cancel();
            servers.endAll();
            held.clear();
            ending = worker;
        }
        try {
            if (ending != null) ending.join(2000);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
    }

    /** The lane stops: the servers go with it (17.9). */
    void endServers() { servers.endAll(); }

    private void cancel() {
        if (job != null) worker.interrupt();
        job = null;
        if (growing != null) {
            growing = null;
            publishGrowing(null);
        }
        unsent = null;
    }

    public synchronized String again() {
        if (failure == null) throw Rejected.notNow("Nothing failed, so there is nothing to try again.");
        failure = null;
        changed();
        nudge();
        return "Trying again.";
    }

    public synchronized String stepOnce() {
        if (doing().state() != Doing.State.PAUSED) {
            throw Rejected.notNow("The instance is not paused: it does not wait for a step.");
        }
        stepPressed = true;
        changed();
        nudge();
        return "One step.";
    }

    public synchronized String setPace(Pace newPace) {
        pace = newPace;
        if (newPace == Pace.RUN) stepPressed = false;
        changed();
        nudge();
        return "Pace is " + newPace.word() + ".";
    }

    // ---- reading ------------------------------------------------------------------------------------------------

    public synchronized Summary summary() {
        Doing doing = doing();
        Call asks = doing.state() == Doing.State.ASKING ? agent().asked(run) : null;
        return new Summary(saved.id(), saved.name(), engineAgent.engine().name(), saved.mode(), pace, doing, last(), asks,
                run.turns().size(), engineAgent.lacks(), run.used(), Prompts.full(agent(), run), phaseLabel(), held.size(), version);
    }

    /** What the instance is doing: read from the run and the flags, so it cannot disagree with them. */
    private Doing doing() {
        if (failure != null) return new Doing(Doing.State.FAILED, null, failure, null);
        if (run.stopped()) return Doing.of(Doing.State.STOPPED);
        Waits waits = agent().waits(run);
        if (pace == Pace.STEP && !stepPressed && hostDoes() != null) {
            return new Doing(Doing.State.PAUSED, null, null, waits.kind);
        }
        return switch (waits) {
            case MODEL, NOTES -> Doing.of(Doing.State.THINKING);
            case TOOL -> new Doing(Doing.State.WORKING, run.waiting().call().name(), null, null);
            case PERSON, START -> Doing.of(Doing.State.ASKING);
            case NOTHING -> Doing.of(Doing.State.WAITING);
        };
    }

    public synchronized Shown shown() { return new Shown(summary(), run, growing); }

    public synchronized List<Moment> momentList() { return moments.stream().map(MomentShown::moment).toList(); }

    public synchronized MomentShown moment(int seq) {
        return moments.stream().filter(one -> one.moment().seq() == seq).findFirst()
                .orElseThrow(() -> Rejected.notFound("No moment " + seq + "."));
    }

    public Map<String, String> files() { return WorkFiles.read(work()); }

    public String id() { return saved.id(); }

    public int serial() { return saved.serial(); }

    public Path folder() { return folder; }

    public Path work() { return folder.resolve("work"); }

    /** A new instance has had no change yet: keep it on disk and tell the watchers. */
    synchronized void announce() { changed(); }

    /** After a restart a run that waits for the model or a tool goes on where it was. */
    synchronized void resume() { nudge(); }

    // ---- state helpers --------------------------------------------------------------------------------------------

    private void fail(String why) {
        failure = why;
        drainHeld(); // the run is unchanged, so what was held can be heard now
        changed();
    }

    /** The newest growing words (null when done) from the model's stream of this job; at most 20 a second, the last one sent. */
    private synchronized void growing(Want job, Growing now) {
        if (this.job != job) return;
        if (now == null && unsent != null) publishGrowing(unsent);
        growing = now;
        unsent = now;
        long clock = System.nanoTime();
        if (now != null && clock - lastGrowingSent < GROWING_GAP_NANOS) return;
        lastGrowingSent = clock;
        unsent = null;
        publishGrowing(now);
    }

    private void publishGrowing(Growing now) {
        events.publish("growing", Map.of("id", saved.id(), "growing", now == null ? Json.MAPPER.nullNode() : now));
    }

    /** The newest person words or non-blank model words, trimmed, at most 200 characters, the last one … when cut. */
    private String last() {
        for (Turn turn : run.turns().reversed()) {
            String words = switch (turn) {
                case Turn.Person p -> p.words().trim();
                case Turn.Model m -> m.words().trim();
                default -> "";
            };
            if (words.isEmpty()) continue;
            return words.codePointCount(0, words.length()) <= 200 ? words : words.substring(0, words.offsetByCodePoints(0, 199)) + "…";
        }
        return "";
    }

    /** The plain name of the phase the run is in, or null without phases (a moment's phase). */
    private String phaseName() {
        List<Phase> phases = engineAgent.engine().phases();
        return phases.isEmpty() ? null : phases.get(Phases.now(phases, run.turns())).name();
    }

    /** `plan (1 of 3)`, or null for an engine without phases. */
    private String phaseLabel() {
        List<Phase> phases = engineAgent.engine().phases();
        return phases.isEmpty() ? null : phaseName() + " (" + (Phases.now(phases, run.turns()) + 1) + " of " + phases.size() + ")";
    }

    private String logLine(Moment moment, Heard heard) {
        String calls = heard instanceof Heard.Replied replied && !replied.calls().isEmpty()
                ? " (calls " + String.join(", ", replied.calls().stream().map(Call::name).toList()) + ")" : "";
        String phase = moment.phase() == null ? "" : "  phase " + moment.phase();
        return "%s #%d  %s → %s%s  → %s%s  turns %d→%d  %d ms  trace %s…".formatted(saved.id(), moment.seq(),
                moment.before(), heard.kind(), calls, moment.after(), phase, moment.turnsBefore(), moment.turnsAfter(),
                moment.ms(), moment.traceId().substring(0, 4));
    }

    /** Writes a temporary file, then renames it, so a kill never leaves half a file. Also how Instances keeps its counters. */
    static void keep(Path file, Object value) {
        try {
            Files.createDirectories(file.getParent());
            Path temporary = file.resolveSibling(file.getFileName() + ".tmp");
            Files.writeString(temporary, Json.compact(value));
            Files.move(temporary, file, StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE);
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
    }

    /** Every change: the version grows, the run is kept on disk, and the summary goes out. */
    private void changed() {
        if (removed) return;
        version++;
        keep(folder.resolve("instance.json"), new Saved(saved.id(), saved.name(), saved.serial(), saved.mode(), pace, run));
        events.publish("instance", summary());
    }
}
