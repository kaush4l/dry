package dry.lane.tools;

import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.Path;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.stream.Stream;

/**
 * The work folder's text files as a map, and back. Used by GET /files, and in embedded mode, where the page
 * runs the command in its own small Linux and sends back the folder as it left it: {@link #replaceWith}
 * makes the folder match that map. Links are neither followed nor listed.
 */
public final class WorkFiles {
    private static final long MOST_PER_FILE = 1024 * 1024;

    private WorkFiles() {}

    /** Every text file of the folder up to 1 MiB: its path with `/`, and its text. */
    public static Map<String, String> read(Path work) {
        Path top = SafePath.top(work);
        Map<String, String> files = new TreeMap<>();
        try {
            for (Path file : regularFilesUnder(top)) {
                String text = Files.size(file) > MOST_PER_FILE ? null : FileTools.decodeText(Files.readAllBytes(file));
                if (text != null) files.put(top.relativize(file).toString().replace('\\', '/'), text);
            }
        } catch (IOException problem) {
            throw new UncheckedIOException(problem);
        }
        return files;
    }

    /** Writes each file (a path that is refused throws, before any is written), then removes the text files not in the map, except under `.dry/`. */
    public static void replaceWith(Path work, Map<String, String> files) {
        for (String path : files.keySet()) SafePath.inside(work, path); // all are checked before any is written
        for (var file : files.entrySet()) FileTools.put(work, file.getKey(), file.getValue());
        Path top = SafePath.top(work);
        try {
            for (String path : read(work).keySet()) {
                if (!files.containsKey(path) && !path.startsWith(".dry/")) Files.deleteIfExists(top.resolve(path));
            }
        } catch (IOException problem) {
            throw new UncheckedIOException(problem);
        }
    }

    private static List<Path> regularFilesUnder(Path top) throws IOException {
        try (Stream<Path> all = Files.walk(top)) {
            return all.filter(file -> Files.isRegularFile(file, LinkOption.NOFOLLOW_LINKS)).toList();
        }
    }
}
