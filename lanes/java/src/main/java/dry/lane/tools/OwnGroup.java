package dry.lane.tools;

import java.io.IOException;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;

/**
 * How a program is started for the model: {@code sh -c} in the work folder, in a process group of its own, with a
 * small environment. Shared by the run-command tool and the MCP servers, so the two start programs the same way.
 *
 * Plain Java cannot make a process group (and macOS has no setsid), so the shell is started through
 * {@code perl -e 'setpgrp; exec sh -c ...'}. exec makes the shell take perl's place, so nothing is put in front of
 * the command and the shell's own messages are unchanged.
 */
public final class OwnGroup {
    private static final String OWN_GROUP = "setpgrp(0,0); exec 'sh','-c',$ARGV[0]";
    private static final List<String> PLAIN_ENVIRONMENT = List.of("PATH", "HOME", "USER", "LANG", "TERM", "TMPDIR");

    private OwnGroup() {}

    /** A builder for the command, with only the plain variables and {@code more} of the lane's environment; the caller sets the pipes and starts it. */
    public static ProcessBuilder command(Path work, String command, List<String> more) {
        var builder = new ProcessBuilder("perl", "-e", OWN_GROUP, command).directory(work.toFile());
        List<String> kept = new ArrayList<>(PLAIN_ENVIRONMENT);
        kept.addAll(more); // a name the lane has no value for is simply not there
        builder.environment().keySet().retainAll(kept);
        return builder;
    }

    /** Kills the shell's whole process group (`kill` is the shell's own; -PID is the group it leads). */
    public static void kill(Process process) {
        try {
            new ProcessBuilder("sh", "-c", "kill -KILL -- -" + process.pid()).redirectErrorStream(true)
                    .redirectOutput(ProcessBuilder.Redirect.DISCARD).start().waitFor();
        } catch (IOException | InterruptedException couldNot) {
            process.destroyForcibly(); // the group could not be killed: at least the shell goes
        }
    }
}
