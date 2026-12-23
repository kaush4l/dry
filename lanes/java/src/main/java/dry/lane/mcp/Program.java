package dry.lane.mcp;

import dry.lane.tools.OwnGroup;
import java.io.BufferedReader;
import java.io.BufferedWriter;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.OutputStreamWriter;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.util.List;
import java.util.concurrent.BlockingQueue;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;

/**
 * A server's program, as a pair of pipes: lines go in, lines come out (17.8). Started with {@code sh -c} in the work
 * folder, in a process group of its own, so that ending it ends what it started too.
 *
 * Two small threads read it, so that waiting for a line can be interrupted (a stop interrupts the worker, and a pipe's
 * own read cannot be interrupted): one puts each line of its output in a queue, the other keeps the end of its errors.
 */
final class Program {
    private static final int MOST_ERRORS = 4096;
    private static final String ENDED = new String("the output ended"); // compared by identity, so no line can be it

    private final String server;
    private final Process process;
    private final BufferedWriter input;
    private final BlockingQueue<String> lines = new LinkedBlockingQueue<>();
    private final StringBuilder errors = new StringBuilder();
    private volatile int exitCode;

    private Program(String server, Process process) {
        this.server = server;
        this.process = process;
        this.input = new BufferedWriter(new OutputStreamWriter(process.getOutputStream(), StandardCharsets.UTF_8));
    }

    /** Starts the program: only the plain variables and the ones its file names are passed on. */
    static Program start(String server, Path work, String command, List<String> passes) throws IOException {
        Process process = OwnGroup.command(work, command, passes).start();
        Program program = new Program(server, process);
        Thread errorsReader = Thread.ofVirtual().start(program::keepErrors);
        Thread.ofVirtual().start(() -> program.passLines(errorsReader));
        return program;
    }

    /** One line to the server. Throws when its program has ended, so nothing reads what it is told. */
    void write(String line) throws IOException {
        try {
            input.write(line);
            input.write('\n');
            input.flush();
        } catch (IOException ended) {
            throw new IOException("mcp-" + server + ": its program has ended, so nothing reads what it is told.", ended);
        }
    }

    /** The next line the server wrote, waiting as long as it takes (a stop interrupts the wait). Null: its output ended, so it has. */
    String read() throws InterruptedException {
        String line = lines.take();
        if (line == ENDED) {
            lines.add(ENDED); // it stays ended for whoever asks again
            return null;
        }
        return line;
    }

    boolean alive() { return process.isAlive(); }

    int exitCode() { return exitCode; }

    /** The last line the program wrote to its errors that is not blank, trimmed; empty when there is none. */
    String lastError() {
        synchronized (errors) {
            return errors.toString().lines().filter(line -> !line.isBlank()).reduce((first, second) -> second).orElse("").trim();
        }
    }

    /** Ends it: its input is closed first (a good server ends), a moment later its whole process group is killed. */
    void end() {
        boolean interrupted = Thread.interrupted(); // the stop that ends us must not cut the ending short
        try {
            input.close();
        } catch (IOException alreadyClosed) {
            // nothing is listening any more
        }
        try {
            process.waitFor(200, TimeUnit.MILLISECONDS);
        } catch (InterruptedException again) {
            interrupted = true;
        }
        OwnGroup.kill(process);
        if (interrupted) Thread.currentThread().interrupt();
    }

    // ---- the two reading threads ----------------------------------------------------------------------------

    private void keepErrors() {
        try (var reader = new InputStreamReader(process.getErrorStream(), StandardCharsets.UTF_8)) {
            char[] chunk = new char[1024];
            for (int count = reader.read(chunk); count >= 0; count = reader.read(chunk)) {
                synchronized (errors) {
                    errors.append(chunk, 0, count);
                    if (errors.length() > MOST_ERRORS) errors.delete(0, errors.length() - MOST_ERRORS);
                }
            }
        } catch (IOException closed) {
            // the program was killed: what came before is what there is
        }
    }

    /** Each line of the output goes to the queue; when the output ends, how the program ended is known, and the queue says so. */
    private void passLines(Thread errorsReader) {
        try (var reader = new BufferedReader(new InputStreamReader(process.getInputStream(), StandardCharsets.UTF_8))) {
            for (String line = reader.readLine(); line != null; line = reader.readLine()) lines.add(line);
        } catch (IOException closed) {
            // the program was killed
        }
        try {
            exitCode = process.waitFor();
            errorsReader.join(1000); // its last words are in the errors before anyone is told it ended
        } catch (InterruptedException notExpected) {
            Thread.currentThread().interrupt();
        }
        lines.add(ENDED);
    }
}
