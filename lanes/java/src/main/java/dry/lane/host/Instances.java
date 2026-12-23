package dry.lane.host;

import dry.lane.domain.*;
import dry.lane.engine.Agent;
import dry.lane.engine.EngineFiles;
import dry.lane.model.ModelClient;
import dry.lane.telemetry.Telemetry;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.stream.Stream;
import org.springframework.util.FileSystemUtils;

/**
 * All the instances of this lane, kept on disk under LANE_STATE/instances/{id}/ and read back at start.
 * Ids are {engine}-{n}, counting up per engine and never used twice: the counters are kept in ids.json,
 * so an id is not reused after a delete or a restart either.
 */
public final class Instances {
    private record Counters(int serial, Map<String, Integer> engines) {}

    private final Path state;
    private final Map<String, Engine> engines = new LinkedHashMap<>();
    private final EngineFiles files;
    private final Endpoint endpoint;
    private final Parts parts;
    private final ModelClient model;
    private final Telemetry telemetry;
    private final Events events;
    private final Map<String, Instance> all = new LinkedHashMap<>();
    private Counters counters = new Counters(0, new LinkedHashMap<>());

    public Instances(Path state, EngineFiles files, ModelClient model, Telemetry telemetry, Events events) {
        this.state = state;
        this.files = files;
        this.endpoint = model.endpoint();
        this.parts = files.parts();
        this.model = model;
        this.telemetry = telemetry;
        this.events = events;
        files.engines().forEach(engine -> engines.put(engine.name(), engine));
        readBack();
    }

    public List<Engine> engines() { return List.copyOf(engines.values()); }

    public synchronized List<Summary> list() { return all.values().stream().map(Instance::summary).toList(); }

    public synchronized Instance get(String id) {
        Instance found = all.get(id);
        if (found == null) throw Rejected.notFound("No instance has the id " + id + ".");
        return found;
    }

    /** A new instance; the person's first words, when given, start its first turn. */
    public synchronized Summary start(String engineName, String name, String words, Mode mode, Pace pace) {
        Engine engine = engines.get(engineName);
        if (engine == null) {
            throw Rejected.notFound("There is no engine named " + engineName + ". The engines are: "
                    + String.join(", ", engines.keySet()) + ".");
        }
        if (words != null && words.isBlank()) throw Rejected.badRequest("Say something first.");
        int number = counters.engines().merge(engineName, 1, Integer::sum);
        counters = new Counters(counters.serial() + 1, counters.engines());
        Instance.keep(state.resolve("ids.json"), counters);
        String id = engineName + "-" + number;
        Mode useMode = mode == null ? Mode.NATIVE : mode;
        var saved = new Instance.Saved(id, name == null || name.isBlank() ? id : name, counters.serial(), useMode,
                pace == null ? Pace.RUN : pace, Run.start(engineName));
        Instance instance = new Instance(saved, agentFor(engine, useMode), model, telemetry, events,
                state.resolve("instances").resolve(id));
        all.put(id, instance);
        if (words != null) instance.say(words); // announces itself, as every change does
        else instance.announce();
        return instance.summary();
    }

    public synchronized void remove(String id) {
        Instance instance = get(id);
        instance.remove();
        all.remove(id);
        events.publish("gone", Map.of("id", id));
        deleteTree(instance.folder());
    }

    /** The lane stops: every instance's MCP servers are ended with it (17.9). Nothing else is written. */
    public synchronized void close() { all.values().forEach(Instance::endServers); }

    public synchronized Map<String, Object> hello() { return Map.of("instances", list()); }

    private Agent agentFor(Engine engine, Mode mode) { return Agent.of(engine, files.cards(mode), endpoint, parts, mode); }

    // ---- on disk ---------------------------------------------------------------------------------------

    private void readBack() {
        Path counted = state.resolve("ids.json");
        if (Files.exists(counted)) counters = Json.MAPPER.readValue(counted, Counters.class);
        Path folder = state.resolve("instances");
        if (!Files.isDirectory(folder)) return;
        List<Instance> found = new ArrayList<>();
        try (Stream<Path> children = Files.list(folder)) {
            for (Path child : children.toList()) {
                if (!Files.exists(child.resolve("instance.json"))) continue;
                var saved = Json.MAPPER.readValue(child.resolve("instance.json"), Instance.Saved.class);
                Engine engine = engines.get(saved.run().engine());
                if (engine == null) {
                    System.err.println(child + ": there is no engine named " + saved.run().engine() + " any more; the instance is left alone.");
                    continue;
                }
                found.add(new Instance(saved, agentFor(engine, saved.mode()), model, telemetry, events, child));
            }
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
        found.stream().sorted(Comparator.comparingInt(Instance::serial)).forEach(one -> all.put(one.id(), one));
        all.values().forEach(Instance::resume);
    }

    /** instance.json goes first: a folder half deleted must not come back as an instance at the next start. */
    private static void deleteTree(Path folder) {
        try {
            Files.deleteIfExists(folder.resolve("instance.json"));
            FileSystemUtils.deleteRecursively(folder);
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
    }
}
