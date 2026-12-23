package dry.lane.engine;

import dry.lane.tools.FileTools;
import dry.lane.tools.SafePath;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.ZonedDateTime;
import java.time.format.DateTimeFormatter;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.Locale;
import java.util.regex.Pattern;
import java.util.stream.Stream;

/**
 * Artifacts (contract section 8): texts the model keeps in front of itself, each a file `artifacts/<name>.md`
 * in the work folder. At every ask they are read fresh and shown to the model, so a live one (`kind: clock`,
 * `kind: file`) shows the state as it is now. This class makes that text; nothing of it is written into the run.
 */
public final class Artifacts {
    public static final String FOLDER = "artifacts";
    private static final int MOST_OF_ONE = 4000;
    private static final int MOST_OF_ALL = 16000;
    private static final Pattern NAME = Pattern.compile("[a-z][a-z0-9]*(-[a-z0-9]+)*");

    private Artifacts() {}

    // ---- what an artifact's text says it is ---------------------------------------------------------------

    /** Its first line is `kind: <word>`: Live when the word names a kind, Unknown when not; else Plain. */
    public sealed interface Written {
        record Plain() implements Written {}

        record Live(String kind, String under) implements Written {}

        record Unknown(String word) implements Written {}
    }

    public static Written written(String text) {
        int lineEnd = text.indexOf('\n');
        String first = (lineEnd < 0 ? text : text.substring(0, lineEnd)).strip();
        if (!first.startsWith("kind:")) return new Written.Plain();
        String word = first.substring("kind:".length()).strip();
        return about(word) == null ? new Written.Unknown(word) : new Written.Live(word, lineEnd < 0 ? "" : text.substring(lineEnd + 1));
    }

    /** What a live kind shows, in the words beside its name; null when it is no kind. */
    public static String about(String kind) {
        return switch (kind) {
            case "clock" -> "the date and time now";
            case "file" -> "these files as they are now";
            default -> null;
        };
    }

    /** The files a file artifact names, from the lines under `kind: file`; a line that is not `path: x` is thrown as the message. */
    public static List<String> pathsOf(String under) {
        List<String> paths = new ArrayList<>();
        for (String line : under.split("\n")) {
            if (line.isBlank()) continue;
            if (!line.strip().startsWith("path:")) throw new IllegalArgumentException(line.strip());
            paths.add(line.strip().substring("path:".length()).strip());
        }
        return paths;
    }

    /** Lower-case letters and digits, words joined by single dashes, starting with a letter. */
    public static boolean validName(String name) { return NAME.matcher(name).matches(); }

    public static String fileOf(String name) { return FOLDER + "/" + name + ".md"; }

    // ---- what the model is shown ----------------------------------------------------------------------------

    /** One artifact at one ask. kind is null for a plain one. */
    private record Item(String name, String kind, String body) {
        int size() { return body.codePointCount(0, body.length()); }

        /** Plain ones first, then file ones, then the clock, which changes every minute. */
        int rank() { return kind == null ? 0 : kind.equals("file") ? 1 : 2; }
    }

    /** What the artifacts text starts with. */
    public static final String LEAD = "Your artifacts now:\n\n";

    /** The text that goes to the model: `Your artifacts now:`, then each artifact; "" when there are none. */
    public static String show(Path work, ZonedDateTime now) {
        List<Item> items = new ArrayList<>();
        for (String name : namesInFolder(work)) {
            String text = textOf(work, fileOf(name));
            if (text.isBlank()) continue; // an empty file is no artifact
            items.add(written(text) instanceof Written.Live live
                    ? new Item(name, live.kind(), live.kind().equals("clock") ? clock(now) : filesNow(work, live.under()))
                    : new Item(name, null, text.stripTrailing()));
        }
        items.sort(Comparator.comparingInt(Item::rank).thenComparing(Item::name));
        return items.isEmpty() ? "" : LEAD + layOut(items);
    }

    /** The names of the files `artifacts/<name>.md` whose name is a name. */
    private static List<String> namesInFolder(Path work) {
        Path folder = SafePath.top(work).resolve(FOLDER);
        if (!Files.isDirectory(folder)) return List.of();
        try (Stream<Path> files = Files.list(folder)) {
            return files.filter(Files::isRegularFile).map(file -> file.getFileName().toString())
                    .filter(file -> file.endsWith(".md") && validName(file.substring(0, file.length() - 3)))
                    .map(file -> file.substring(0, file.length() - 3)).toList();
        } catch (IOException problem) {
            throw new java.io.UncheckedIOException(problem);
        }
    }

    /** The file's text; one that cannot be read is still shown, with why. */
    private static String textOf(Path work, String path) {
        try {
            return FileTools.readText(work, path);
        } catch (Refused why) {
            return why.getMessage();
        }
    }

    /** `2026-12-17 Thursday 14:05 UTC+05:30`, or `UTC` alone at offset 0. */
    private static String clock(ZonedDateTime now) {
        String offset = now.getOffset().getTotalSeconds() == 0 ? "" : now.getOffset().getId();
        return DateTimeFormatter.ofPattern("yyyy-MM-dd EEEE HH:mm", Locale.ENGLISH).format(now) + " UTC" + offset;
    }

    /** Each file a file artifact names, under its path, as it is now; one that cannot be read says why. */
    private static String filesNow(Path work, String under) {
        List<String> paths;
        try {
            paths = pathsOf(under);
        } catch (IllegalArgumentException badLine) {
            return "`" + badLine.getMessage() + "` is not `path: <file>`.";
        }
        if (paths.isEmpty()) return "It names no file: after `kind: file`, a line `path: <file>` for each.";
        return String.join("\n\n", paths.stream().map(path -> "#### " + path + "\n" + textOf(work, path).stripTrailing()).toList());
    }

    // ---- the two caps -----------------------------------------------------------------------------------------

    private static String layOut(List<Item> items) {
        int left = MOST_OF_ALL;
        List<String> parts = new ArrayList<>();
        for (Item item : items) {
            boolean clock = "clock".equals(item.kind()); // one short line, always shown, not counted
            int room = clock ? item.size() : Math.min(left, MOST_OF_ONE);
            if (!clock) left -= Math.min(item.size(), room);
            parts.add(one(item, room));
        }
        return String.join("\n\n", parts);
    }

    /** One artifact: its heading, then its body cut to `room` characters, or only named when no room is left. */
    private static String one(Item item, int room) {
        int size = item.size();
        boolean plain = item.kind() == null;
        String heading = plain ? "### " + item.name() + " (" + size + " characters)" : "### " + item.name() + " — " + about(item.kind());
        String read = "read: {\"path\": \"" + fileOf(item.name()) + "\"}";
        if (room == 0 && size > 0) {
            return heading + "\n\nNot shown (the artifacts are long)" + (plain ? "; " + read + " for it." : ".");
        }
        if (size <= room) return heading + "\n\n" + item.body();
        String shown = item.body().substring(0, item.body().offsetByCodePoints(0, room)).stripTrailing();
        String cut = heading + "\n\n" + shown + "\n… cut: " + room + " of " + size + " characters shown";
        return cut + (plain ? "; " + read + " for all of it." : item.kind().equals("file") ? "; read the file itself for all of it." : ".");
    }
}
