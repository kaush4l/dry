package dry.lane.domain;

import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * The only state there is: plain data. Never changed, only replaced by a new Run.
 * {@code servers}: what the person answered about starting each MCP server (name to yes or no, section 17.3).
 */
public record Run(String engine, List<Turn> turns, boolean stopped, boolean shorten, Map<String, Boolean> servers) {

    /** An old instance.json has no servers: none was asked about. */
    public Run {
        servers = servers == null ? Map.of() : Collections.unmodifiableMap(new LinkedHashMap<>(servers));
    }

    public Run(String engine, List<Turn> turns, boolean stopped, boolean shorten) { this(engine, turns, stopped, shorten, Map.of()); }

    public static Run start(String engine) { return new Run(engine, List.of(), false, false); }

    public Run withTurns(List<Turn> newTurns) { return new Run(engine, List.copyOf(newTurns), stopped, shorten, servers); }

    /** The same run with other turns and flags (the answers about servers stay). */
    public Run with(List<Turn> newTurns, boolean nowStopped, boolean nowShorten) {
        return new Run(engine, List.copyOf(newTurns), nowStopped, nowShorten, servers);
    }

    public Run withServers(Map<String, Boolean> answers) { return new Run(engine, turns, stopped, shorten, answers); }

    public Run plus(Turn... more) {
        var all = new ArrayList<>(turns);
        all.addAll(List.of(more));
        return withTurns(all);
    }

    /** The turns the model is sent: from the newest notes turn on, or all. */
    public List<Turn> inView() {
        for (int at = turns.size() - 1; at >= 0; at--) {
            if (turns.get(at) instanceof Turn.Notes) return turns.subList(at, turns.size());
        }
        return turns;
    }

    /** The first step that has no result yet. */
    public Turn.Tool waiting() {
        for (Turn turn : turns) {
            if (turn instanceof Turn.Tool tool && tool.waits()) return tool;
        }
        return null;
    }

    /** How many times the person has spoken: a turn, as an MCP server that ended is started again once in one (17.6). */
    public int personTurns() { return (int) turns.stream().filter(turn -> turn instanceof Turn.Person).count(); }

    /** Every answer's and note's tokens added up. */
    public Used used() {
        Used all = Used.NONE;
        for (Turn turn : turns) {
            Used one = switch (turn) {
                case Turn.Model m -> m.used();
                case Turn.Notes n -> n.used();
                default -> null;
            };
            if (one != null) all = all.plus(one);
        }
        return all;
    }
}
