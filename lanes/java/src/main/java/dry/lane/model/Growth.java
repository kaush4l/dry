package dry.lane.model;

import dry.lane.domain.Growing;
import java.util.ArrayList;
import java.util.List;
import java.util.function.Consumer;

/**
 * What the person watches while an answer comes (section 11, `growing`): words, thought and the names of calls.
 * A piece that is empty adds nothing and tells nothing. Nothing in here is put in the run.
 */
final class Growth {
    private final StringBuilder words = new StringBuilder();
    private final StringBuilder thought = new StringBuilder();
    private final List<String> calls = new ArrayList<>();
    private final Consumer<Growing> watcher;

    Growth(Consumer<Growing> watcher) {
        this.watcher = watcher;
    }

    void words(String more) { add(words, more); }

    void thought(String more) { add(thought, more); }

    void call(String name) {
        if (name.isEmpty()) return;
        calls.add(name);
        tell();
    }

    private void add(StringBuilder into, String more) {
        if (more.isEmpty()) return;
        into.append(more);
        tell();
    }

    private void tell() { watcher.accept(new Growing(words.toString(), thought.toString(), List.copyOf(calls))); }
}
