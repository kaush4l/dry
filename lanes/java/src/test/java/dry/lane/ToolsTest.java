package dry.lane;

import static dry.lane.Fixtures.call;
import static dry.lane.Fixtures.with;
import static org.junit.jupiter.api.Assertions.*;

import dry.lane.tools.ToolResult;
import dry.lane.tools.Tools;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.concurrent.atomic.AtomicReference;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** The six tools of section 9, run in a temporary work folder. */
class ToolsTest {
    @TempDir
    Path work;

    @TempDir
    Path outside;

    private ToolResult run(String tool, Object... pairs) {
        return Tools.run(call("c", tool, with(pairs)), work);
    }

    private void put(String path, String text) throws IOException {
        Path file = work.resolve(path);
        Files.createDirectories(file.getParent());
        Files.writeString(file, text);
    }

    private static void assertOk(String words, ToolResult result) {
        assertEquals(words, result.words());
        assertFalse(result.failed(), "should not have failed: " + result.words());
    }

    private static void assertFailed(String words, ToolResult result) {
        assertEquals(words, result.words());
        assertTrue(result.failed(), "should have failed: " + result.words());
    }

    // ---- read ------------------------------------------------------------------------------------

    @Test
    void readGivesNumberedLines() throws IOException {
        put("a.txt", "one\ntwo\n");
        assertOk("   1  one\n   2  two", run("read", "path", "a.txt"));
    }


    @Test
    void readFromAndLinesComeAsNumbersOrAsText() throws IOException {
        put("a.txt", "1\n2\n3\n4\n");
        assertOk("   2  2\n   3  3", run("read", "path", "a.txt", "from", 2, "lines", 2));
        assertOk("   3  3\n   4  4", run("read", "path", "a.txt", "from", "3", "lines", " 5 "));
        assertOk("   2  2", run("read", "path", "a.txt", "from", 2.0, "lines", 1.0));
    }

    @Test
    void readPastTheEndSaysHowManyLinesThereAre() throws IOException {
        put("a.txt", "one\ntwo\n");
        assertOk("a.txt has 2 lines; none from line 5.", run("read", "path", "a.txt", "from", 5));
    }

    @Test
    void readAFolderListsItsNamesSortedWithASlashOnFolders() throws IOException {
        put("b.txt", "");
        put("a/inner.txt", "");
        put("c.txt", "");
        assertOk("a/\nb.txt\nc.txt", run("read", "path", "."));
        assertOk("a/\nb.txt\nc.txt", run("read"));
    }


    @Test
    void readAMissingFileFails() {
        assertFailed("nope.txt: no such file.", run("read", "path", "nope.txt"));
    }

    @Test
    void readAFileThatIsNotTextFails() throws IOException {
        Files.write(work.resolve("bin"), new byte[] {(byte) 0xff, (byte) 0xfe, 0, 1});
        assertFailed("bin is not a text file.", run("read", "path", "bin"));
    }

    // ---- write -----------------------------------------------------------------------------------

    @Test
    void writeMakesTheFileAndTheFoldersOnTheWay() throws IOException {
        assertOk("Wrote a/b/c.txt: 2 lines.", run("write", "path", "a/b/c.txt", "text", "x\ny\n"));
        assertEquals("x\ny\n", Files.readString(work.resolve("a/b/c.txt")));
    }



    @Test
    void writeWithoutAPathFails() {
        assertFailed("write: give the file's path.", run("write", "path", "", "text", "x"));
    }

    // ---- edit ------------------------------------------------------------------------------------

    @Test
    void editReplacesTheOnePlaceOldIsIn() throws IOException {
        put("a.txt", "hello world\n");
        assertOk("Edited a.txt.", run("edit", "path", "a.txt", "old", "world", "new", "there"));
        assertEquals("hello there\n", Files.readString(work.resolve("a.txt")));
    }


    @Test
    void editWithAnOldThatIsNotThereFails() throws IOException {
        put("a.txt", "x");
        assertFailed("edit: `old` is not in a.txt. Read the file and copy the text exactly, spaces included.",
                run("edit", "path", "a.txt", "old", "zzz", "new", "y"));
    }

    @Test
    void editWithAnOldThatIsThereTwiceFailsAndChangesNothing() throws IOException {
        put("a.txt", "ab ab");
        assertFailed("edit: `old` is in a.txt 2 times. Give more of the text around it, so it is there once.",
                run("edit", "path", "a.txt", "old", "ab", "new", "y"));
        assertEquals("ab ab", Files.readString(work.resolve("a.txt")));
    }

    // ---- list-files ---------------------------------------------------------------------------------

    @Test
    void listFilesGivesNamesOneALine() throws IOException {
        put("b.txt", "");
        put("a/x", "");
        assertOk("a/\nb.txt", run("list-files"));
        assertOk("x", run("list-files", "path", "a"));
    }


    @Test
    void listFilesFailsWithWhy() throws IOException {
        put("f.txt", "");
        assertFailed("list-files: nope: no such folder.", run("list-files", "path", "nope"));
        assertFailed("list-files: f.txt is not a folder.", run("list-files", "path", "f.txt"));
        assertFailed("list-files: /etc: give a path inside the folder, such as notes.txt, not one from the top of the disk.",
                run("list-files", "path", "/etc"));
    }

    // ---- the 48 KiB cut ---------------------------------------------------------------------------

    @Test
    void aResultOver48KiBIsCutAndSaysSo() throws IOException {
        put("big.txt", "a".repeat(60000));
        ToolResult result = run("read", "path", "big.txt");
        // "   1  " is 6 bytes, so the result is 60006 bytes in all
        String expected = "   1  " + "a".repeat(49152 - 6) + "\n[cut here: 60006 bytes in all, the first 49152 shown]";
        assertOk(expected, result);
    }


    @Test
    void theCutFallsBetweenCharacters() throws IOException {
        // 8 bytes of start, then three-byte characters: byte 49152 is inside one, so the cut moves back to 49151
        put("big.txt", "ab" + "€".repeat(20000));
        ToolResult result = run("read", "path", "big.txt");
        assertTrue(result.words().endsWith("\n[cut here: 60008 bytes in all, the first 49151 shown]"), result.words().substring(result.words().length() - 80));
        assertFalse(result.words().contains("\uFFFD"));
        String shown = result.words().substring(0, result.words().indexOf("\n[cut here"));
        assertEquals(49151, shown.getBytes(StandardCharsets.UTF_8).length);
    }

    // ---- path safety ------------------------------------------------------------------------------

    private static final String TOP_OF_DISK = ": give a path inside the folder, such as notes.txt, not one from the top of the disk.";

    @Test
    void anAbsolutePathIsRefusedForEveryFileTool() {
        assertFailed("/etc/passwd" + TOP_OF_DISK, run("read", "path", "/etc/passwd"));
        assertFailed("/tmp/x" + TOP_OF_DISK, run("write", "path", "/tmp/x", "text", "y"));
        assertFailed("/tmp/x" + TOP_OF_DISK, run("edit", "path", "/tmp/x", "old", "a", "new", "b"));
    }



    @Test
    void dotDotLeadsOutOfTheFolder() {
        assertFailed("../x: `..` leads out of the folder.", run("read", "path", "../x"));
        assertFailed("a/../../x: `..` leads out of the folder.", run("write", "path", "a/../../x", "text", "y"));
    }

    @Test
    void aLinkOutOfTheFolderIsRefusedForReadAndForWrite() throws IOException {
        Files.writeString(outside.resolve("secret.txt"), "secret\n");
        Files.createSymbolicLink(work.resolve("link"), outside);
        assertFailed("link/secret.txt: a link leads out of the folder.", run("read", "path", "link/secret.txt"));
        assertFailed("link/new.txt: a link leads out of the folder.", run("write", "path", "link/new.txt", "text", "x"));
        assertFalse(Files.exists(outside.resolve("new.txt")));
        assertFailed("link: a link leads out of the folder.", run("read", "path", "link"));
    }


    @Test
    void aLinkThatStaysInsideTheFolderIsFine() throws IOException {
        put("real/a.txt", "inside\n");
        Files.createSymbolicLink(work.resolve("alias"), work.resolve("real"));
        assertOk("   1  inside", run("read", "path", "alias/a.txt"));
    }

    // ---- run-command ------------------------------------------------------------------------------

    @Test
    void aCommandComesBackWithItsOutputAndExitZero() {
        assertOk("hi\n[exit 0]", run("run-command", "command", "echo hi"));
    }


    @Test
    void anotherExitCodeFails() {
        assertFailed("[exit 3]", run("run-command", "command", "exit 3"));
        assertFailed("oops\n[exit 1]", run("run-command", "command", "echo oops; false"));
    }





    @Test
    void onlySixEnvironmentVariablesArePassedOn() {
        Set<String> sixOrTheShellsOwn = new HashSet<>(List.of("PATH", "HOME", "USER", "LANG", "TERM", "TMPDIR",
                "PWD", "OLDPWD", "SHLVL", "_"));
        String seen = run("run-command", "command", "printenv").words();
        for (String line : seen.split("\n")) {
            if (line.startsWith("[exit")) continue;
            String name = line.substring(0, Math.max(0, line.indexOf('=')));
            assertTrue(sixOrTheShellsOwn.contains(name), "unexpected variable passed on: " + name);
        }
        for (String mine : System.getenv().keySet()) {
            if (!sixOrTheShellsOwn.contains(mine)) {
                assertFalse(seen.contains("\n" + mine + "=") || seen.startsWith(mine + "="), mine + " leaked");
            }
        }
        assertTrue(seen.contains("PATH="));
    }

    @Test
    void aLongOutputKeepsItsLast48752Bytes() {
        ToolResult result = run("run-command", "command", "head -c 100000 /dev/zero | tr '\\000' a; printf Z");
        String words = result.words();
        assertTrue(words.startsWith("[cut here: 100001 bytes in all, the last 48752 shown]\n"), words.substring(0, 80));
        assertTrue(words.endsWith("aZ\n[exit 0]"));
        assertEquals("[cut here: 100001 bytes in all, the last 48752 shown]\n".length() + 48752 + "\n[exit 0]".length(),
                words.length());
    }

    @Test
    void aStoppedCommandReturnsQuicklyAndItsChildIsGone() throws Exception {
        AtomicReference<ToolResult> result = new AtomicReference<>();
        Thread runner = new Thread(() -> result.set(run("run-command", "command", "sleep 30 & echo $! > child.pid; wait")));
        runner.start();
        Path pidFile = work.resolve("child.pid");
        long deadline = System.nanoTime() + 5_000_000_000L;
        while ((!Files.exists(pidFile) || !Files.readString(pidFile).endsWith("\n")) && System.nanoTime() < deadline) {
            Thread.sleep(20);
        }
        long pid = Long.parseLong(Files.readString(pidFile).strip());
        assertTrue(ProcessHandle.of(pid).map(ProcessHandle::isAlive).orElse(false), "the child should be running");

        long stopped = System.nanoTime();
        runner.interrupt();
        runner.join(5000);
        assertFalse(runner.isAlive(), "the tool should return when its thread is interrupted");
        assertTrue((System.nanoTime() - stopped) < 3_000_000_000L, "stopping should be quick");
        assertFailed("[stopped by the person]", result.get());

        long gone = System.nanoTime() + 3_000_000_000L;
        while (ProcessHandle.of(pid).map(ProcessHandle::isAlive).orElse(false) && System.nanoTime() < gone) {
            Thread.sleep(20);
        }
        assertFalse(ProcessHandle.of(pid).map(ProcessHandle::isAlive).orElse(false), "the child must be killed too");
    }

    // ---- other ------------------------------------------------------------------------------------


}
