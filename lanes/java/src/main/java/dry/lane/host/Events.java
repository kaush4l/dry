package dry.lane.host;

import dry.lane.domain.Json;
import java.io.IOException;
import java.util.List;
import java.util.concurrent.BlockingDeque;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.LinkedBlockingDeque;
import java.util.function.Supplier;
import org.springframework.web.servlet.mvc.method.annotation.SseEmitter;

/**
 * The server-sent events of GET /v1/events. Publishing never waits for a slow reader: each reader has a
 * queue and its own virtual thread that writes it out. A comment line every 15 s keeps the connection
 * alive, and shows a reader that has gone. A reader too far behind is dropped.
 */
public final class Events {
    private static final int MOST_BEHIND = 10_000;
    private static final Event HEARTBEAT = new Event("", "");
    private static final Event GONE = new Event("", "");

    private record Event(String name, String json) {}

    private record Reader(SseEmitter emitter, BlockingDeque<Event> queue) {}

    private final List<Reader> readers = new CopyOnWriteArrayList<>();

    public Events() {
        Thread.ofVirtual().name("events-heartbeat").start(this::heartbeats);
    }

    /** A new reader. It is added before {@code hello} is made, so no change falls between; hello goes first. */
    public SseEmitter subscribe(Supplier<Object> hello) {
        var reader = new Reader(new SseEmitter(0L), new LinkedBlockingDeque<>());
        readers.add(reader);
        reader.queue.addFirst(new Event("hello", Json.compact(hello.get())));
        reader.emitter.onCompletion(() -> leave(reader));
        reader.emitter.onTimeout(() -> leave(reader));
        reader.emitter.onError(error -> leave(reader));
        Thread.ofVirtual().name("events-reader").start(() -> write(reader));
        return reader.emitter;
    }

    public void publish(String name, Object data) { send(new Event(name, Json.compact(data))); }

    private void send(Event event) {
        for (Reader reader : readers) {
            reader.queue.add(event);
            if (reader.queue.size() > MOST_BEHIND) {  // it does not read: drop it rather than keep all for ever
                leave(reader);
                reader.emitter.complete();
            }
        }
    }

    /** The reader gets no more, and its writing thread ends. */
    private void leave(Reader reader) {
        readers.remove(reader);
        reader.queue.clear();
        reader.queue.add(GONE);
    }

    private void write(Reader reader) {
        try {
            while (true) {
                Event event = reader.queue.take();
                if (event == GONE) return;
                if (event == HEARTBEAT) reader.emitter.send(SseEmitter.event().comment("still here"));
                else reader.emitter.send(SseEmitter.event().name(event.name).data(event.json));
            }
        } catch (IOException | InterruptedException | IllegalStateException gone) {
            leave(reader);
        }
    }

    private void heartbeats() {
        try {
            while (true) {
                Thread.sleep(15_000);
                send(HEARTBEAT);
            }
        } catch (InterruptedException stopped) {
            Thread.currentThread().interrupt();
        }
    }
}
