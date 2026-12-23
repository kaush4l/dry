package dry.lane.engine;

import dry.lane.domain.*;
import dry.lane.tools.Tools;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.stream.Collectors;
import java.util.stream.Stream;

/**
 * Turns a run into what the model is asked (section 7), and decides when a run is too long to be sent
 * whole. Pure: the artifacts, which come from disk, are added by the host through {@link #withArtifacts}.
 */
public final class Prompts {
    private static final int BYTES_IN_A_TOKEN = 3; // low on purpose: a guess should be too big, not too small
    private static final int MOST_OF_A_RESULT = 2000;

    private Prompts() {}

    /** The prompt for the model's next answer, or for notes when {@code forNotes}. */
    public static Prompt ask(Agent agent, Run run, boolean forNotes) {
        int at = Phases.now(agent.engine().phases(), run.turns());
        String section = Phases.section(agent.engine().phases(), at);
        // After the phases: the servers the person said no to, so the model knows why their tools are not among its tools.
        String refused = Served.refusedText(agent.engine(), run, at);
        String system = Stream.of(agent.engine().instructions(), section, refused).filter(part -> !part.isEmpty()).collect(Collectors.joining("\n\n"));
        List<Turn> turns = forNotes ? turnsForNotes(agent, run) : run.inView();
        List<Message> messages = turns.stream().map(turn -> message(agent, turn)).toList();
        List<Card> offered = agent.offered(at);
        boolean phaseWantsCall = !agent.engine().phases().isEmpty()
                && agent.engine().phases().get(at).response() == Phase.Response.CALL;
        return new Prompt(system, messages, offered, !forNotes && phaseWantsCall && !offered.isEmpty());
    }

    /** The artifacts go last: at the end of the last message when it is the user's, else a message of their own. */
    public static Prompt withArtifacts(Prompt prompt, String artifacts) {
        if (artifacts.isEmpty()) return prompt;
        List<Message> messages = new ArrayList<>(prompt.messages());
        Message last = messages.isEmpty() ? null : messages.getLast();
        if (last != null && last.role().equals("user")) {
            messages.set(messages.size() - 1, Message.user(last.content() + "\n\n" + artifacts));
        } else {
            messages.add(Message.user(artifacts));
        }
        return new Prompt(prompt.system(), messages, prompt.tools(), prompt.mustCall());
    }

    private static Message message(Agent agent, Turn turn) {
        return switch (turn) {
            case Turn.Person p -> Message.user(p.words());
            case Turn.Notes n -> Message.user(told(agent, n));
            case Turn.Tool t -> new Message("tool", (t.failed() ? "Failed: " : "") + t.cameBack(), List.of(), t.call().id());
            case Turn.Model m -> new Message("assistant", m.words(), m.calls(), null);
        };
    }

    /** The notes as the model is told them, in the person's place. */
    static String told(Agent agent, Turn.Notes notes) {
        String asked = notes.asked().isEmpty() ? "Nothing waits for an answer." : notes.asked();
        String text = agent.parts().readTheNotes().trim();
        int mark = text.indexOf("{notes}");
        if (mark < 0) return text; // a notes file without the mark: the notes cannot be shown, so say so with the file
        // Filled in from both sides of {notes}, so a {asked} written in the notes themselves stays as it is.
        return text.substring(0, mark) + notes.words() + text.substring(mark + "{notes}".length()).replace("{asked}", asked);
    }

    /** The turns that go with the question for notes: the view, results cut short only when it does not fit. */
    private static List<Turn> turnsForNotes(Agent agent, Run run) {
        List<Turn> turns = new ArrayList<>(run.inView());
        Integer holds = agent.endpoint().holds();
        boolean fits = holds == null || size(agent, run) + agent.endpoint().limit() < holds;
        if (!fits) {
            turns.replaceAll(turn -> turn instanceof Turn.Tool t && t.cameBack() != null
                    ? t.closed(cutTo(t.cameBack(), MOST_OF_A_RESULT), t.failed()) : turn);
        }
        turns.add(new Turn.Person(agent.parts().askForNotes().trim()));
        return turns;
    }

    /** About how many tokens the model would be sent: the server's count for its newest answer, plus a guess. */
    public static long size(Agent agent, Run run) {
        List<Turn> view = run.inView();
        for (int at = view.size() - 1; at >= 0; at--) {
            if (view.get(at) instanceof Turn.Model m && m.used() != null) {
                return m.used().read() + m.used().wrote() + guess(view.subList(at + 1, view.size()));
            }
        }
        var phases = agent.engine().phases();
        int section = bytes(Phases.section(phases, Phases.now(phases, run.turns())));
        long prompt = bytes(agent.engine().instructions()) + section + bytes(Json.compact(agent.cards()));
        return prompt / BYTES_IN_A_TOKEN + guess(view);
    }

    /** How full the model is with this run, in percent of what it holds; null when the file does not say. */
    public static Integer full(Agent agent, Run run) {
        Integer holds = agent.endpoint().holds();
        return holds == null ? null : (int) (size(agent, run) * 100 / holds);
    }

    /** Whether the run is shortened before the model is asked again. */
    public static boolean tooLong(Agent agent, Run run) {
        Integer holds = agent.endpoint().holds();
        if (holds == null || !canShorten(run)) return false;
        long limit = Math.min(holds / 4 * 3, holds - Math.min(agent.endpoint().limit(), holds));
        return size(agent, run) > limit;
    }

    /** Something to shorten: the model has answered since the newest notes. */
    public static boolean canShorten(Run run) { return run.inView().stream().anyMatch(turn -> turn instanceof Turn.Model); }

    /** Everything the person said since the model's last reply, oldest first, joined by a blank line. */
    public static String notRepliedTo(Run run) {
        List<String> said = new ArrayList<>();
        List<Turn> view = run.inView();
        for (int at = view.size() - 1; at >= 0; at--) {
            Turn turn = view.get(at);
            if (turn instanceof Turn.Model m && m.calls().isEmpty()) break;
            if (turn instanceof Turn.Person p) said.add(p.words());
            if (turn instanceof Turn.Notes n && !n.asked().isEmpty()) said.add(n.asked());
        }
        return String.join("\n\n", said.reversed());
    }

    private static long guess(List<Turn> turns) {
        long total = 0;
        for (Turn turn : turns) total += bytes(Json.compact(turn));
        return total / BYTES_IN_A_TOKEN;
    }

    private static int bytes(String text) { return text.getBytes(StandardCharsets.UTF_8).length; }

    private static String cutTo(String words, int most) {
        return bytes(words) <= most ? words : Tools.head(words, most) + "\n[The rest is left out here.]";
    }
}
