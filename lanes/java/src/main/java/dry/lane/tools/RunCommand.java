package dry.lane.tools;

import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.util.Arrays;
import java.util.List;
import java.util.Map;

/**
 * The run-command tool, native mode: `sh -c` in the work folder, no input, a small environment. Output and
 * errors come back together, in order, keeping the END of a long output (that is where errors are), then one
 * line saying how it ended.
 *
 * Own process group (see {@link OwnGroup}). The group is killed when the command
 * returns (so `sleep 60 &` does not run on unseen) and when the host interrupts the thread to stop it.
 *
 * A command killed by a signal shows as exit 128+N, as it does in a shell: the shell took perl's place, so
 * nothing here can tell that from a command that called `exit 137`. Hence `[stopped by a signal]` is not shown.
 */
final class RunCommand {
    private static final int MOST_OUTPUT = 48752;

    private RunCommand() {}

    static ToolResult run(Path work, Map<String, Object> with) {
        String command = Tools.text(with, "command");
        if (command.isBlank()) return ToolResult.fail("run-command: give the command to run.");
        Process process;
        try {
            process = start(work, command);
        } catch (IOException problem) {
            return ToolResult.fail("run-command: the command could not start: " + problem.getMessage() + ".");
        }
        Tail output = new Tail();
        Thread reader = Thread.ofVirtual().start(() -> output.fill(process.getInputStream()));
        try {
            int code = process.waitFor();
            OwnGroup.kill(process); // whatever the command left running is ended, which also closes the pipe it held
            reader.join(2000);
            return new ToolResult(endedWith(output.text(), "[exit " + code + "]"), code != 0);
        } catch (InterruptedException stop) {
            OwnGroup.kill(process);
            try {
                reader.join(1000);
            } catch (InterruptedException already) {
                // stopping already; nothing more to wait for
            }
            return ToolResult.fail(endedWith(output.text(), "[stopped by the person]"));
        }
    }

    private static Process start(Path work, String command) throws IOException {
        return OwnGroup.command(work, command, List.of()).redirectErrorStream(true)
                .redirectInput(ProcessBuilder.Redirect.from(new File("/dev/null"))).start();
    }

    /** The output, a line break if it lacks one, then the line saying how the command ended. */
    private static String endedWith(String output, String endLine) {
        return output + (!output.isEmpty() && !output.endsWith("\n") ? "\n" : "") + endLine;
    }

    /** The last bytes of a stream, and how many there were in all. Filled by the reader thread. */
    private static final class Tail {
        private byte[] kept = new byte[0];
        private long total;

        void fill(InputStream stream) {
            byte[] chunk = new byte[8192];
            try {
                for (int count = stream.read(chunk); count >= 0; count = stream.read(chunk)) add(chunk, count);
            } catch (IOException closed) {
                // the command was killed and its pipe closed: what came before is what there is
            }
        }

        private synchronized void add(byte[] chunk, int count) {
            total += count;
            byte[] all = Arrays.copyOf(kept, kept.length + count);
            System.arraycopy(chunk, 0, all, kept.length, count);
            kept = Arrays.copyOfRange(all, Math.max(0, all.length - MOST_OUTPUT), all.length);
        }

        /** The output; when it is long, the last bytes (a character cut in two at the start is left out) with a note. */
        synchronized String text() {
            if (total <= MOST_OUTPUT) return new String(kept, StandardCharsets.UTF_8);
            int start = 0;
            while (start < kept.length && (kept[start] & 0xC0) == 0x80) start++;
            return "[cut here: " + total + " bytes in all, the last " + (kept.length - start) + " shown]\n"
                    + new String(kept, start, kept.length - start, StandardCharsets.UTF_8);
        }
    }
}
