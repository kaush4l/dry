package dry.lane.tools;

import dry.lane.engine.Artifacts;
import dry.lane.engine.Artifacts.Written;
import dry.lane.engine.Refused;
import java.nio.file.Path;
import java.util.List;
import java.util.Map;

/**
 * The artifact tool: makes, replaces or removes `artifacts/<name>.md`. The text is checked before it is
 * written, so a mistake is told to the model now and not found at the next ask. Removing writes the file
 * empty, and an empty file is no artifact.
 */
final class ArtifactTool {
    private ArtifactTool() {}

    static ToolResult run(Path work, Map<String, Object> with) {
        String name = Tools.text(with, "name").strip();
        String text = Tools.text(with, "text");
        if (!Artifacts.validName(name)) {
            return ToolResult.fail("artifact: `" + name + "` cannot be an artifact's name. A name is lower-case letters, digits and dashes: plan, to-do.");
        }
        String file = Artifacts.fileOf(name);
        if (text.isBlank()) return remove(work, name, file);
        return switch (Artifacts.written(text)) {
            case Written.Plain plain -> {
                FileTools.put(work, file, text);
                String shown = text.stripTrailing();
                yield ToolResult.ok("Saved the artifact " + name + " (" + shown.codePointCount(0, shown.length()) + " characters).");
            }
            case Written.Unknown unknown -> ToolResult.fail("artifact: `" + unknown.word()
                    + "` is not a kind of artifact. The kinds are: clock, file. For a plain text, leave the `kind:` line out.");
            case Written.Live live -> {
                String wrong = whatIsWrong(live);
                if (wrong != null) yield ToolResult.fail(wrong);
                FileTools.put(work, file, text);
                yield ToolResult.ok("Saved the artifact " + name + ". It shows " + Artifacts.about(live.kind()) + ".");
            }
        };
    }

    private static ToolResult remove(Path work, String name, String file) {
        boolean thereNow;
        try {
            thereNow = !FileTools.readText(work, file).isBlank();
        } catch (Refused notThere) {
            thereNow = false;
        }
        if (!thereNow) return ToolResult.fail("artifact: there is no artifact named " + name + " to remove. To make one, give its text.");
        FileTools.put(work, file, "");
        return ToolResult.ok("Removed the artifact " + name + ".");
    }

    /** What is wrong with the lines under `kind:`, or null when they are right for the kind. */
    private static String whatIsWrong(Written.Live live) {
        if (live.kind().equals("clock")) {
            return live.under().isBlank() ? null
                    : "artifact: a clock artifact is only the line `kind: clock`; what it shows is made anew each time.";
        }
        List<String> paths;
        try {
            paths = Artifacts.pathsOf(live.under());
        } catch (IllegalArgumentException badLine) {
            return "artifact: `" + badLine.getMessage() + "` is not `path: <file>`. A file artifact is `kind: file`, then a line `path: <file>` for each file.";
        }
        if (paths.isEmpty()) return "artifact: a file artifact names its files: after `kind: file`, a line `path: <file>` for each.";
        for (String path : paths) {
            try {
                if (SafePath.parts(path).isEmpty()) return "artifact: `path:` is empty; give the file, such as src/main.rs.";
            } catch (Refused refused) {
                return refused.getMessage();
            }
        }
        return null;
    }
}
