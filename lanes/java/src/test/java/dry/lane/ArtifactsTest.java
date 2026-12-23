package dry.lane;

import static dry.lane.Fixtures.call;
import static dry.lane.Fixtures.with;
import static org.junit.jupiter.api.Assertions.*;

import dry.lane.engine.Artifacts;
import dry.lane.tools.ToolResult;
import dry.lane.tools.Tools;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.ZoneOffset;
import java.time.ZonedDateTime;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** What the model is shown of its artifacts (section 8) and the artifact tool that makes them (section 9). */
class ArtifactsTest {
    private static final ZonedDateTime NOON = ZonedDateTime.of(2026, 12, 17, 14, 5, 30, 0, ZoneOffset.UTC);

    @TempDir
    Path work;

    private void artifact(String name, String text) throws IOException {
        Path file = work.resolve("artifacts").resolve(name + ".md");
        Files.createDirectories(file.getParent());
        Files.writeString(file, text);
    }

    private String shown() {
        return Artifacts.show(work, NOON);
    }

    // ---- what is shown ---------------------------------------------------------------------------


    @Test
    void aPlainArtifactShowsItsNameAndSizeAndTextWithoutTheTrailingWhiteSpace() throws IOException {
        artifact("plan", "1. read\n\n");
        assertEquals("Your artifacts now:\n\n### plan (7 characters)\n\n1. read", shown());
    }

    @Test
    void emptyFilesAndFilesWithOtherNamesDoNotCount() throws IOException {
        artifact("empty", "");
        artifact("blank", " \n\n");
        artifact("Bad", "x");
        artifact("a_b", "x");
        artifact("1st", "x");
        Files.writeString(work.resolve("artifacts/notes.txt"), "x");
        assertEquals("", shown());
    }

    @Test
    void theClockShowsTheTimeAtOffsetZeroAsUtcAlone() throws IOException {
        artifact("now", "kind: clock");
        assertEquals("Your artifacts now:\n\n### now — the date and time now\n\n2026-12-17 Thursday 14:05 UTC", shown());
    }


    @Test
    void thePlainOnesComeFirstByNameThenTheFileOnesThenTheClock() throws IOException {
        artifact("a-clock", "kind: clock");
        artifact("b-files", "kind: file\npath: x.txt");
        artifact("z-last", "z");
        artifact("m-mid", "m");
        Files.writeString(work.resolve("x.txt"), "x\n");
        String expected = String.join("\n\n",
                "Your artifacts now:",
                "### m-mid (1 characters)", "m",
                "### z-last (1 characters)", "z",
                "### b-files — these files as they are now", "#### x.txt\nx",
                "### a-clock — the date and time now", "2026-12-17 Thursday 14:05 UTC");
        assertEquals(expected, shown());
    }

    @Test
    void aFileArtifactShowsEachFileAndWhyOneCannotBeRead() throws IOException {
        artifact("src", "kind: file\npath: notes.txt\npath: missing.txt\n");
        Files.writeString(work.resolve("notes.txt"), "hello\n\n");
        String expected = "Your artifacts now:\n\n### src — these files as they are now\n\n"
                + "#### notes.txt\nhello\n\n#### missing.txt\nmissing.txt: no such file.";
        assertEquals(expected, shown());
    }

    @Test
    void aFileArtifactCannotReachOutOfTheFolder() throws IOException {
        artifact("src", "kind: file\npath: ../x\n");
        assertTrue(shown().contains("#### ../x\n../x: `..` leads out of the folder."));
    }


    // ---- the caps -----------------------------------------------------------------------------------

    @Test
    void aPlainArtifactOver4000CharactersIsCutAndSaysHowToReadAll() throws IOException {
        artifact("big", "a".repeat(5000));
        String expected = "Your artifacts now:\n\n### big (5000 characters)\n\n" + "a".repeat(4000)
                + "\n… cut: 4000 of 5000 characters shown; read: {\"path\": \"artifacts/big.md\"} for all of it.";
        assertEquals(expected, shown());
    }


    @Test
    void aFileArtifactOver4000CharactersEndsWithReadTheFileItself() throws IOException {
        artifact("big", "kind: file\npath: big.txt");
        Files.writeString(work.resolve("big.txt"), "b".repeat(5000));
        String body = "#### big.txt\n" + "b".repeat(5000);
        String expected = "Your artifacts now:\n\n### big — these files as they are now\n\n" + body.substring(0, 4000)
                + "\n… cut: 4000 of " + body.length() + " characters shown; read the file itself for all of it.";
        assertEquals(expected, shown());
    }

    @Test
    void whenTheArtifactsTogetherPass16000CharactersTheRestAreOnlyNamedButTheClockIsAlwaysShown() throws IOException {
        for (String name : new String[] {"a", "b", "c", "d", "e"}) artifact(name, name.repeat(4000));
        artifact("f", "kind: file\npath: x.txt");
        artifact("g", "kind: clock");
        Files.writeString(work.resolve("x.txt"), "x");
        String shown = shown();
        assertTrue(shown.contains("### d (4000 characters)\n\n" + "d".repeat(4000)));
        assertTrue(shown.contains("### e (4000 characters)\n\nNot shown (the artifacts are long); read: {\"path\": \"artifacts/e.md\"} for it."));
        assertTrue(shown.contains("### f — these files as they are now\n\nNot shown (the artifacts are long)."));
        assertTrue(shown.endsWith("### g — the date and time now\n\n2026-12-17 Thursday 14:05 UTC"));
        assertFalse(shown.contains("e".repeat(10)));
    }

    // ---- the artifact tool ------------------------------------------------------------------------------

    private ToolResult tool(String name, String text) {
        return Tools.run(call("c", "artifact", with("name", name, "text", text)), work);
    }

    @Test
    void savingAPlainArtifactSaysHowManyCharacters() throws IOException {
        ToolResult result = tool("plan", "1. read\n");
        assertEquals("Saved the artifact plan (7 characters).", result.words());
        assertFalse(result.failed());
        assertEquals("1. read\n", Files.readString(work.resolve("artifacts/plan.md")));
    }


    @Test
    void emptyTextRemovesAnArtifactByWritingTheFileEmpty() throws IOException {
        tool("plan", "x");
        assertEquals("Removed the artifact plan.", tool("plan", "").words());
        assertEquals("", Files.readString(work.resolve("artifacts/plan.md")));
        assertEquals("", shown());
    }

    @Test
    void removingAnArtifactThatIsNotThereFails() {
        ToolResult result = tool("plan", "");
        assertTrue(result.failed());
        assertEquals("artifact: there is no artifact named plan to remove. To make one, give its text.", result.words());
    }


    @Test
    void anUnknownKindFails() {
        ToolResult result = tool("x", "kind: terminal\n");
        assertTrue(result.failed());
        assertEquals("artifact: `terminal` is not a kind of artifact. The kinds are: clock, file. For a plain text, leave the `kind:` line out.",
                result.words());
    }
}
