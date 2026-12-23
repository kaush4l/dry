package dry.lane.model;

import dry.lane.domain.Endpoint;
import dry.lane.domain.Json;
import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.nio.charset.StandardCharsets;
import java.time.Duration;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.concurrent.Executors;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.ScheduledFuture;
import java.util.concurrent.TimeUnit;
import java.util.function.Consumer;
import tools.jackson.core.JacksonException;
import tools.jackson.databind.JsonNode;

/**
 * The one place a streamed answer is sent for and read (section 16.1): the POST, the status, the server-sent
 * events, and the failures that hold for every API. What an event means is for {@link Messages} and {@link Responses}.
 * No retries, no redirects.
 */
final class ServerSent {
    private static final HttpClient CLIENT = HttpClient.newBuilder().version(HttpClient.Version.HTTP_1_1)
            .connectTimeout(Duration.ofSeconds(30)).followRedirects(HttpClient.Redirect.NEVER).build();
    private static final long MOST_CHARACTERS = 64L * 1024 * 1024;

    private ServerSent() {}

    /**
     * Sends {@code body} to {address}{path} and reads the reply. {@code each} sees every event as it arrives (for
     * what the person watches); all of them are returned once the reply has ended, unless one of the failures
     * every API shares holds. Where the reply repeats {@code key} whole, it reads `[the key]` before it is read.
     */
    static List<JsonNode> post(Endpoint endpoint, String path, Map<String, String> headers, Object body, String key,
                               Consumer<JsonNode> each) throws ModelFailed {
        var request = HttpRequest.newBuilder(URI.create(endpoint.address() + path)).header("content-type", "application/json")
                .POST(HttpRequest.BodyPublishers.ofString(Json.compact(body)));
        headers.forEach(request::header);
        try {
            HttpResponse<InputStream> answer = CLIENT.send(request.build(), HttpResponse.BodyHandlers.ofInputStream());
            try (InputStream stream = answer.body()) {
                if (answer.statusCode() / 100 != 2) {
                    throw ModelFailed.answered(answer.statusCode(), new String(stream.readNBytes(4096), StandardCharsets.UTF_8));
                }
                return read(stream, endpoint.address(), key, each);
            }
        } catch (IOException | IllegalArgumentException failed) {
            throw ModelFailed.notReached(String.valueOf(failed.getMessage()));
        } catch (InterruptedException stopped) {
            Thread.currentThread().interrupt(); // the host stopped the run; it drops what comes of this
            throw ModelFailed.notReached("The call was interrupted.");
        }
    }

    /**
     * The events of a stream: lines `field: value`, a blank line ends an event, a line starting with `:` is a
     * comment, only `data` counts (several lines are one, joined by a line break), `[DONE]` is skipped.
     * Once it has ended, the first that holds is the failure: data that is not JSON, then an event that is an error.
     */
    static List<JsonNode> read(InputStream stream, String address, String key, Consumer<JsonNode> each) throws IOException, ModelFailed {
        var reading = new Reading(key, each);
        var data = new ArrayList<String>(); // the data lines of the event being read
        long characters = 0;
        var silence = new Silence(stream);
        try (var lines = new BufferedReader(new InputStreamReader(stream, StandardCharsets.UTF_8))) {
            silence.heard();
            for (String line = lines.readLine(); line != null; line = lines.readLine()) {
                silence.heard();
                characters += line.length() + 1;
                if (characters > MOST_CHARACTERS) throw ModelFailed.tooMuch(address);
                if (line.startsWith("data:")) data.add(line.substring(line.startsWith("data: ") ? 6 : 5));
                else if (line.isEmpty()) reading.event(data);
            }
            reading.event(data); // the stream ended in the middle of an event
        } finally {
            silence.cancel();
        }
        return reading.events();
    }

    /** The events so far; each is JSON, and the key is hidden where it stands whole. */
    private static final class Reading {
        private final List<JsonNode> events = new ArrayList<>();
        private final String key;
        private final Consumer<JsonNode> each;
        private boolean notJson;

        Reading(String key, Consumer<JsonNode> each) {
            this.key = key;
            this.each = each;
        }

        /** An event is whole: its data lines are one text. Cleared for the next. */
        void event(List<String> data) {
            String text = String.join("\n", data);
            data.clear();
            if (text.isEmpty() || text.strip().equals("[DONE]")) return;
            JsonNode event;
            try {
                event = Json.MAPPER.readTree(key == null ? text : text.replace(key, "[the key]"));
            } catch (JacksonException broken) {
                notJson = true;
                return;
            }
            events.add(event);
            each.accept(event);
        }

        /** What the reply was, or the first failure that holds. */
        List<JsonNode> events() throws ModelFailed {
            if (notJson) throw ModelFailed.notJson();
            for (JsonNode event : events) {
                String why = errorOf(event);
                if (why != null) throw ModelFailed.stoppedInTheMiddle(why);
            }
            return events;
        }
    }

    /** What an event says when it is an error: `error.message`, `error` as text, `response.error.message`, or a `type: error`'s `message`. */
    static String errorOf(JsonNode event) {
        JsonNode error = event.path("error");
        if (error.path("message").isString()) return error.path("message").asString();
        if (error.isString()) return error.asString();
        if (event.path("response").path("error").path("message").isString()) return event.path("response").path("error").path("message").asString();
        if (text(event.path("type")).equals("error") && event.path("message").isString()) return event.path("message").asString();
        return null;
    }

    /** The text of a node, "" when it is none. */
    static String text(JsonNode node) { return node.isString() ? node.asString() : ""; }

    /** Ten minutes without a piece are the end: the stream is closed then, and reading it fails. Set again at every line. */
    private static final class Silence {
        private static final ScheduledExecutorService CLOCK = Executors.newSingleThreadScheduledExecutor(
                task -> Thread.ofPlatform().daemon().name("model-silence").unstarted(task));
        private final InputStream stream;
        private ScheduledFuture<?> alarm;

        Silence(InputStream stream) {
            this.stream = stream;
        }

        void heard() {
            cancel();
            alarm = CLOCK.schedule(this::end, 10, TimeUnit.MINUTES);
        }

        void cancel() {
            if (alarm != null) alarm.cancel(false);
        }

        private void end() {
            try {
                stream.close();
            } catch (IOException alreadyClosed) {
                // then it has ended by itself
            }
        }
    }
}
