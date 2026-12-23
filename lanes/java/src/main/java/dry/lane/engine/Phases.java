package dry.lane.engine;

import dry.lane.domain.*;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/**
 * Where a run is in its engine's phases, and the words the model is told about them. Nothing is
 * stored: the place is worked out from all the turns each time, so a run can never say one phase
 * while its turns say another.
 */
public final class Phases {
    public static final String GOTO = "goto-phase";

    private Phases() {}

    /** The phase now, counted from 0. An engine without phases is always at 0. */
    public static int now(List<Phase> phases, List<Turn> turns) {
        int at = 0;
        boolean replied = false; // the newest turn is a model turn with no calls (notes do not matter)
        for (Turn turn : turns) {
            switch (turn) {
                case Turn.Person p -> {
                    if (replied) at = 0; // new work starts at the start
                    replied = false;
                }
                case Turn.Model m -> replied = m.calls().isEmpty();
                case Turn.Tool t -> {
                    replied = false;
                    boolean worked = t.call().name().equals(GOTO) && !t.failed();
                    if (worked && place(phases, nameGiven(t.call().with())) >= 0) {
                        at = place(phases, nameGiven(t.call().with()));
                    }
                }
                case Turn.Notes n -> { }
            }
        }
        return at;
    }

    /** The place of the phase with this name whatever its capitals, or -1. */
    public static int place(List<Phase> phases, String name) {
        for (int at = 0; at < phases.size(); at++) {
            if (phases.get(at).name().equalsIgnoreCase(name.trim())) return at;
        }
        return -1;
    }

    /** The {@code name} value of a goto-phase call, or "" when it is not given as text. */
    public static String nameGiven(Object with) {
        return with instanceof Map<?, ?> map && map.get("name") instanceof String name ? name : "";
    }

    /** What the model reads about its phases and the one it is in. Empty without phases. */
    public static String section(List<Phase> phases, int at) {
        if (phases.isEmpty()) return "";
        Phase now = phases.get(at);
        List<String> lines = new ArrayList<>(List.of("## Phases", "", "The plan:"));
        for (int index = 0; index < phases.size(); index++) {
            Phase phase = phases.get(index);
            String first = phase.goal().lines().findFirst().orElse("");
            lines.add(index == at
                    ? (index + 1) + ". **" + phase.name() + "** ← now"
                    : (index + 1) + ". " + phase.name() + " — " + first);
        }
        lines.addAll(List.of("", "Now, " + now.name() + ":", now.goal(), ""));
        boolean canMove = phases.size() > 1;
        if (now.tools() != null) {
            List<String> names = new ArrayList<>(now.tools());
            if (canMove) names.add(GOTO);
            lines.add("Only these tools are yours in this phase: " + String.join(", ", names) + ".");
        }
        String moving = "When it is done (or the work needs another phase), call goto-phase: {\"name\": \"...\"}. "
                + "What was done so far is in the history.";
        boolean mustCall = now.response() == Phase.Response.CALL;
        lines.add(!canMove ? "Reply when the work is done."
                : mustCall ? "In this phase every answer must call a tool. " + moving
                : moving + " Reply when the whole work is done.");
        return String.join("\n", lines);
    }

    /** The goto-phase card, while there is another phase to go to. */
    public static Card card(List<Phase> phases) {
        if (phases.size() < 2) return null;
        String about = "Moves the work to another of its phases, forward or back. The phases are: " + names(phases) + ".";
        return Card.ofText(GOTO, about, false, List.of(new Card.Takes("name", "The phase to go to", true)));
    }

    /** The words after a goto-phase from phase {@code at}; throws Refused with the reason when it cannot. */
    public static String go(List<Phase> phases, int at, String name) {
        int to = place(phases, name);
        if (to < 0) {
            throw new Refused("There is no phase named " + name.trim() + ". The phases are: " + names(phases) + ".");
        }
        if (to == at) throw new Refused("You are already in " + phases.get(to).name() + ".");
        return "Left " + phases.get(at).name() + ". You are now in " + phases.get(to).name() + ".";
    }

    /** Every phase's name in the file's order: plan, build, prove. */
    public static String names(List<Phase> phases) { return String.join(", ", phases.stream().map(Phase::name).toList()); }
}
