package dry.lane.tools;

import dry.lane.domain.*;
import dry.lane.engine.Refused;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.util.Map;
import java.util.OptionalLong;

/**
 * The one entry point of the tools (contract section 9): run a call in the work folder and give back the
 * words the model reads. A tool never throws to the caller: a refused path or a missing file is a failed
 * result the model can read and act on.
 */
public final class Tools {
    private static final int MOST_BACK = 48 * 1024;

    private Tools() {}

    /** The agent has already checked that the call's values are an object with what the tool needs. */
    @SuppressWarnings("unchecked")
    public static ToolResult run(Call call, Path work) {
        var with = (Map<String, Object>) call.with();
        ToolResult result;
        try {
            result = switch (call.name()) {
                case "read" -> FileTools.read(work, with);
                case "write" -> FileTools.write(work, with);
                case "edit" -> FileTools.edit(work, with);
                case "list-files" -> FileTools.listFiles(work, with);
                case "run-command" -> RunCommand.run(work, with);
                case "artifact" -> ArtifactTool.run(work, with);
                default -> ToolResult.fail("This host has no tool named " + call.name() + ".");
            };
        } catch (Refused refused) {
            result = ToolResult.fail(refused.getMessage());
        }
        return new ToolResult(cutToMost(result.words()), result.failed());
    }

    /** In embedded mode the open page does these two, in its own small Linux; the lane only waits. */
    public static boolean pageDoesIt(String toolName, Mode mode) {
        return mode == Mode.EMBEDDED && (toolName.equals("run-command") || toolName.equals("list-files"));
    }

    /** A value as text: text as it is, a number or true/false as its text, anything else (or missing) as "". */
    static String text(Map<String, Object> with, String name) {
        return switch (with.get(name)) {
            case String text -> text;
            case Double number when number == Math.rint(number) && !number.isInfinite() -> Long.toString(number.longValue());
            case Number number -> number.toString();
            case Boolean flag -> flag.toString();
            case null, default -> "";
        };
    }

    /** A whole number, not below 0, given as a number or as text (models send both); empty otherwise. */
    static OptionalLong number(Map<String, Object> with, String name) {
        try {
            long number = Long.parseLong(text(with, name).strip());
            return number < 0 ? OptionalLong.empty() : OptionalLong.of(number);
        } catch (NumberFormatException notANumber) {
            return OptionalLong.empty();
        }
    }

    /** At most this many bytes of the text, cut between two characters, never inside one. */
    public static String head(String text, int mostBytes) {
        byte[] bytes = text.getBytes(StandardCharsets.UTF_8);
        int end = Math.min(mostBytes, bytes.length);
        while (end < bytes.length && (bytes[end] & 0xC0) == 0x80) end--; // 10xxxxxx continues a character
        return new String(bytes, 0, end, StandardCharsets.UTF_8);
    }

    /** A result over 48 KiB is cut, so one large file cannot fill the model's window; the cut says so. */
    public static String cutToMost(String words) {
        int total = words.getBytes(StandardCharsets.UTF_8).length;
        if (total <= MOST_BACK) return words;
        String shown = head(words, MOST_BACK);
        return shown + "\n[cut here: " + total + " bytes in all, the first " + shown.getBytes(StandardCharsets.UTF_8).length + " shown]";
    }
}
