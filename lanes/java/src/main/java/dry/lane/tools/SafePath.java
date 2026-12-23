package dry.lane.tools;

import dry.lane.engine.Refused;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.InvalidPathException;
import java.nio.file.LinkOption;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;

/**
 * The one place that decides whether a path the model gave stays inside the work folder: every file tool and
 * the page's files go through {@link #inside}. The text of the path is checked first, then the real place on
 * disk with links followed, because a link inside the folder can still lead out of it. The real place is what
 * comes back, so a link swapped in afterwards is not followed.
 */
public final class SafePath {

    private static final int MOST_LINKS = 40;

    private SafePath() {}

    /** The work folder's real place, links followed: what every path must stay inside. */
    public static Path top(Path work) {
        try {
            return work.toRealPath();
        } catch (IOException problem) {
            throw new Refused(work + ": the folder cannot be opened: " + problem.getMessage() + ".");
        }
    }

    /** The real place on disk that a path names inside the work folder, or a Refused saying why not. */
    public static Path inside(Path work, String path) {
        Path top = top(work);
        Path place;
        try {
            place = top.resolve(String.join("/", parts(path)));
        } catch (InvalidPathException notAName) {
            throw new Refused(path + ": that is not a name a file can have.");
        }
        try {
            Path real = follow(place, 0);
            if (real.startsWith(top)) return real;
        } catch (IOException linksInACircle) {
            // it leads nowhere, so not to a place inside either
        }
        throw new Refused(path + ": a link leads out of the folder.");
    }

    /**
     * The real place of a path that may not be there yet. The part of it that exists is looked up on disk; a
     * link to something not made yet is followed by hand, because {@code toRealPath} only knows what exists.
     */
    private static Path follow(Path place, int links) throws IOException {
        Path existing = place;
        while (!Files.exists(existing, LinkOption.NOFOLLOW_LINKS)) existing = existing.getParent();
        Path rest = existing.relativize(place);
        if (Files.exists(existing)) return existing.toRealPath().resolve(rest).normalize();
        if (links == MOST_LINKS) throw new IOException("too many links");
        Path target = existing.getParent().toRealPath().resolve(Files.readSymbolicLink(existing));
        return follow(target.resolve(rest), links + 1);
    }

    /** The names in a path, or why it is refused: from the top of the disk, or with `..`. Looks at the text only. */
    public static List<String> parts(String path) {
        boolean drive = path.length() >= 2 && path.charAt(1) == ':' && Character.isLetter(path.charAt(0)) && path.charAt(0) < 128
                && (path.length() == 2 || path.charAt(2) == '/' || path.charAt(2) == '\\');
        if (path.startsWith("/") || path.startsWith("\\") || drive) {
            throw new Refused(path + ": give a path inside the folder, such as notes.txt, not one from the top of the disk.");
        }
        List<String> parts = new ArrayList<>();
        for (String part : path.split("[/\\\\]")) {
            if (!part.isEmpty() && !part.equals(".")) parts.add(part);
        }
        if (parts.contains("..")) throw new Refused(path + ": `..` leads out of the folder.");
        return parts;
    }
}
