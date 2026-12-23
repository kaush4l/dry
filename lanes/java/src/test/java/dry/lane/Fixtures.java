package dry.lane;

import dry.lane.domain.*;
import dry.lane.engine.Agent;
import dry.lane.engine.EngineFiles;
import java.nio.file.Path;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Small helpers the tests share: the real shared folder, agents, runs, calls. No mocking, only plain data. */
final class Fixtures {
    static final Path SHARED = Path.of("../shared");
    static final EngineFiles FILES = new EngineFiles(SHARED);

    private Fixtures() {}

    static Engine engine(String name) {
        return FILES.engines().stream().filter(one -> one.name().equals(name)).findFirst().orElseThrow();
    }

    static Endpoint endpoint(Integer holds, int limit) {
        return new Endpoint("test", Api.CHAT, "http://127.0.0.1:1/v1", "mock", "", limit, "max_tokens", holds, null);
    }

    static Parts parts() {
        return FILES.parts();
    }

    /** The real builder or helper engine, the real cards (native mode) and the mock model's endpoint. */
    static Agent agent(String engineName) {
        return agent(engineName, EngineFiles.endpoint(SHARED.resolve("models/mock.md")), parts());
    }

    static Agent agent(String engineName, Endpoint endpoint) {
        return agent(engineName, endpoint, parts());
    }

    static Agent agent(String engineName, Endpoint endpoint, Parts parts) {
        return Agent.of(engine(engineName), FILES.cards(Mode.NATIVE), endpoint, parts, Mode.NATIVE);
    }

    // ---- data -------------------------------------------------------------------------------

    /** Values of a call from pairs: with("path", "a.txt", "text", "hi"). */
    static Map<String, Object> with(Object... pairs) {
        Map<String, Object> values = new HashMap<>();
        for (int at = 0; at < pairs.length; at += 2) values.put((String) pairs[at], pairs[at + 1]);
        return values;
    }

    static Call call(String id, String name, Object with) {
        return new Call(id, name, with);
    }

    static Run run(String engine, Turn... turns) {
        return Run.start(engine).plus(turns);
    }

    static Turn.Person person(String words) {
        return new Turn.Person(words);
    }

    static Turn.Model model(String words, Used used, Call... calls) {
        return new Turn.Model(words, "", List.of(calls), used);
    }

    /** A step that waits to be done. */
    static Turn.Tool waiting(Call call) {
        return new Turn.Tool(call, null, null, false);
    }

    /** A step that is done. */
    static Turn.Tool done(Call call, String cameBack, boolean failed) {
        return new Turn.Tool(call, null, cameBack, failed);
    }

    static Heard.Replied reply(String words, Call... calls) {
        return new Heard.Replied(words, "", List.of(calls), null);
    }

    static List<Turn.Tool> steps(Run run) {
        return run.turns().stream().filter(Turn.Tool.class::isInstance).map(Turn.Tool.class::cast).toList();
    }

    static Turn.Tool lastStep(Run run) {
        return steps(run).getLast();
    }
}
