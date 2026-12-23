package dry.lane.tools;

import dry.lane.engine.Refused;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.charset.CharacterCodingException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.regex.Pattern;
import java.util.stream.Stream;

/**
 * The file tools: read, write, edit, list-files. Each decides what to read or write; SafePath decides where.
 * {@link #readText} and {@link #put} throw Refused with the words the model is told, so the artifact tool
 * and the artifact view reuse them.
 */
public final class FileTools {
    private static final long MOST_READ = 16L * 1024 * 1024;

    private FileTools() {}

    /** A folder's names, or a file's lines with their numbers (`%4d  text`). */
    static ToolResult read(Path work, Map<String, Object> with) {
        String path = Tools.text(with, "path");
        Path place = SafePath.inside(work, path);
        if (Files.isDirectory(place)) return ToolResult.ok(namesIn(place, "The folder is empty."));
        List<String> lines = lines(textAt(place, path));
        long from = Math.max(1, Tools.number(with, "from").orElse(1L));
        long most = Math.max(1, Tools.number(with, "lines").orElse(Long.MAX_VALUE));
        if (from > lines.size()) return ToolResult.ok(path + " has " + lines.size() + " lines; none from line " + from + ".");
        int end = (int) Math.min(lines.size(), from - 1 + Math.min(most, lines.size()));
        List<String> shown = new ArrayList<>();
        for (int index = (int) from - 1; index < end; index++) shown.add(String.format("%4d  %s", index + 1, lines.get(index)));
        return ToolResult.ok(String.join("\n", shown));
    }

    static ToolResult write(Path work, Map<String, Object> with) {
        String path = Tools.text(with, "path");
        String text = Tools.text(with, "text");
        put(work, path, text);
        return ToolResult.ok("Wrote " + path + ": " + lines(text).size() + " lines.");
    }

    /** Changes the one place `old` is in; it must be there exactly once. */
    static ToolResult edit(Path work, Map<String, Object> with) {
        String path = Tools.text(with, "path");
        String old = Tools.text(with, "old");
        if (old.isEmpty()) return ToolResult.fail("edit: `old` is empty. Give the text to replace.");
        String file = readText(work, path);
        int times = file.split(Pattern.quote(old), -1).length - 1;
        if (times == 0) return ToolResult.fail("edit: `old` is not in " + path + ". Read the file and copy the text exactly, spaces included.");
        if (times > 1) {
            return ToolResult.fail("edit: `old` is in " + path + " " + times + " times. Give more of the text around it, so it is there once.");
        }
        put(work, path, file.replace(old, Tools.text(with, "new")));
        return ToolResult.ok("Edited " + path + ".");
    }

    static ToolResult listFiles(Path work, Map<String, Object> with) {
        String path = Tools.text(with, "path");
        try {
            Path place = SafePath.inside(work, path);
            if (Files.isDirectory(place)) return ToolResult.ok(namesIn(place, "(empty)"));
            return ToolResult.fail("list-files: " + (Files.exists(place) ? path + " is not a folder." : path + ": no such folder."));
        } catch (Refused refused) {
            return ToolResult.fail("list-files: " + refused.getMessage());
        }
    }

    // ---- what the tools stand on --------------------------------------------------------------------------

    /** A file's text, or a Refused saying why it cannot be given. */
    public static String readText(Path work, String path) { return textAt(SafePath.inside(work, path), path); }

    private static String textAt(Path place, String path) {
        if (Files.isDirectory(place)) throw new Refused(path + " is a folder.");
        if (!Files.exists(place)) throw new Refused(path + ": no such file.");
        // A pipe, socket or device is never opened: opening a pipe would wait for ever.
        if (!Files.isRegularFile(place)) throw new Refused(path + " is not a text file.");
        try {
            if (Files.size(place) > MOST_READ) {
                throw new Refused(path + " is larger than " + MOST_READ + " bytes, so it is not read. Use run-command (head, sed -n) to see a part.");
            }
            String text = decodeText(Files.readAllBytes(place));
            if (text == null) throw new Refused(path + " is not a text file.");
            return text;
        } catch (IOException problem) {
            throw new Refused(path + ": cannot be read: " + problem.getMessage() + ".");
        }
    }

    /** Makes or replaces a file, and the folders on the way to it. */
    public static void put(Path work, String path, String text) {
        Path place = SafePath.inside(work, path);
        if (place.equals(SafePath.top(work))) throw new Refused("write: give the file's path.");
        if (Files.isDirectory(place)) throw new Refused(path + " is a folder.");
        if (Files.exists(place) && !Files.isRegularFile(place)) throw new Refused(path + " is not a text file.");
        try {
            Files.createDirectories(place.getParent());
            Files.writeString(place, text);
        } catch (IOException problem) {
            throw new Refused(path + ": cannot be written: " + problem.getMessage() + ".");
        }
    }

    /** The bytes as text, or null when they are not valid UTF-8 (then it is not a text file). */
    static String decodeText(byte[] bytes) {
        try {
            return StandardCharsets.UTF_8.newDecoder().decode(ByteBuffer.wrap(bytes)).toString(); // reports bad bytes by default
        } catch (CharacterCodingException notText) {
            return null;
        }
    }

    /** Lines as Rust's lines() counts them: the last line break starts no line; \r\n is one break. */
    static List<String> lines(String text) {
        List<String> lines = new ArrayList<>(List.of(text.split("\n", -1)));
        if (lines.getLast().isEmpty()) lines.removeLast();
        return lines.stream().map(line -> line.endsWith("\r") ? line.substring(0, line.length() - 1) : line).toList();
    }

    /** The names in a folder, sorted, one a line, a folder's ending in `/`; {@code none} when there are no names. */
    private static String namesIn(Path folder, String none) {
        try (Stream<Path> entries = Files.list(folder)) {
            List<String> names = entries.map(entry -> entry.getFileName() + (Files.isDirectory(entry) ? "/" : "")).sorted().toList();
            return names.isEmpty() ? none : String.join("\n", names);
        } catch (IOException problem) {
            throw new Refused(folder.getFileName() + ": cannot be listed: " + problem.getMessage() + ".");
        }
    }
}
