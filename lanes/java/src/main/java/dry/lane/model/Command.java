package dry.lane.model;

import dry.lane.domain.Call;
import dry.lane.domain.Endpoint;
import dry.lane.domain.Growing;
import dry.lane.domain.Heard;
import dry.lane.domain.Message;
import dry.lane.domain.Prompt;
import io.opentelemetry.api.trace.Span;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.CompletableFuture;
import java.util.function.Consumer;

/**
 * A program on this machine is the model (section 16.5), such as `claude -p`. It has tools of its own and takes no
 * orders about ours: no tool is offered, every answer is words, and the turn ends with it. It is given the
 * prompt as text on its input; what it writes is the answer. There is no key, no stream and no count of tokens.
 */
final class Command implements ModelApi {
    private static final String FAILED = "Failed: ";
    private final Endpoint endpoint;

    Command(Endpoint endpoint) {
        this.endpoint = endpoint;
    }

    @Override
    public Heard.Replied ask(Prompt prompt, String key, Span span, Consumer<Growing> growing) throws ModelFailed {
        String command = endpoint.command().trim();
        Process program = start(command);
        // The input is written while the output and the errors are read: a program that writes much before it has read all must not wait for ever.
        String given = text(prompt);
        Thread.startVirtualThread(() -> feed(program, given));
        CompletableFuture<byte[]> output = CompletableFuture.supplyAsync(() -> readAll(program.getInputStream()), Thread::startVirtualThread);
        CompletableFuture<byte[]> errors = CompletableFuture.supplyAsync(() -> readAll(program.getErrorStream()), Thread::startVirtualThread);
        int code;
        try {
            code = program.waitFor();
        } catch (InterruptedException stop) {
            program.destroyForcibly(); // the shell that was started; what it started in turn is not hunted down
            Thread.currentThread().interrupt();
            throw ModelFailed.stopped(command);
        }
        if (code != 0) throw ModelFailed.ended(command, "exit " + code, string(errors.join()));
        return new Heard.Replied(string(output.join()).strip(), "", List.of(), null); // the words, trimmed (CONTRACT 16.5)
    }

    private static Process start(String command) throws ModelFailed {
        try {
            // The lane's whole environment, and the folder the lane was started in: it is the person's own program.
            return new ProcessBuilder("sh", "-c", command).start();
        } catch (IOException failed) {
            throw ModelFailed.couldNotStart(command, String.valueOf(failed.getMessage()));
        }
    }

    /** The text the program is given: the instructions, then a block for each turn in view, then the artifacts. */
    static String text(Prompt prompt) {
        Apart apart = Apart.of(prompt);
        Map<String, String> toolNames = new HashMap<>();
        for (Message message : apart.messages()) for (Call call : message.calls()) toolNames.put(call.id(), call.name());
        var text = new StringBuilder(prompt.system().trim());
        for (Message message : apart.messages()) {
            switch (message.role()) {
                case "assistant" -> {
                    if (!message.content().isEmpty()) text.append("\n\nYou: ").append(message.content());
                }
                case "tool" -> {
                    String words = message.content().startsWith(FAILED) ? message.content().substring(FAILED.length()) : message.content();
                    text.append("\n\nTool ").append(toolNames.getOrDefault(message.callId(), "")).append(": ").append(words);
                }
                default -> text.append("\n\nPerson: ").append(message.content());
            }
        }
        if (!apart.artifacts().isEmpty()) text.append("\n\n").append(apart.artifacts());
        return text.toString();
    }

    private static void feed(Process program, String text) {
        try (OutputStream input = program.getOutputStream()) {
            input.write(text.getBytes(StandardCharsets.UTF_8));
        } catch (IOException programDidNotWait) {
            // it ended or closed its input before it read all: its exit code says what it made of that
        }
    }

    private static byte[] readAll(InputStream stream) {
        try (stream) {
            return stream.readAllBytes();
        } catch (IOException closed) {
            return new byte[0];
        }
    }

    /** A byte that is no text becomes the replacement character. */
    private static String string(byte[] bytes) { return new String(bytes, StandardCharsets.UTF_8); }
}
