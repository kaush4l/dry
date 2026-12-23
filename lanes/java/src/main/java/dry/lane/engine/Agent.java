package dry.lane.engine;

import dry.lane.domain.*;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.function.UnaryOperator;

/**
 * The whole engine, as two pure functions on a run: {@link #want} says what the run waits for,
 * {@link #hear} gives the next run. No network, disk, clock or random: only the host does things.
 * So any bug is in want, in hear, or in the host's one step().
 *
 * @param cards the tools this agent may use: the engine's own that the host has, then goto-phase, then (while a
 *              request is made, see {@link #withServed}) those of the MCP servers that were listed
 * @param lacks the engine's tools this host has not got (a server's, where none runs: {@code calc.*})
 * @param mode where the instance runs; MCP servers run only in native mode (17.2)
 */
public record Agent(Engine engine, List<Card> cards, List<String> lacks, Endpoint endpoint, Parts parts, Mode mode) {

    /** An agent from an engine and the cards the host offers (those of tools.json for the mode). */
    public static Agent of(Engine engine, List<Card> hostCards, Endpoint endpoint, Parts parts, Mode mode) {
        List<Card> cards = new ArrayList<>();
        List<String> lacks = new ArrayList<>();
        for (String name : engine.tools()) {
            hostCards.stream().filter(card -> card.name().equals(name)).findFirst()
                    .ifPresentOrElse(cards::add, () -> lacks.add(name));
        }
        Card moving = Phases.card(engine.phases());
        if (moving != null) cards.add(moving);
        if (Served.refusedIn(mode) != null) engine.mcp().forEach(server -> lacks.add(server.name() + "." + Server.ALL));
        return new Agent(engine, List.copyOf(cards), List.copyOf(lacks), endpoint, parts, mode);
    }

    /**
     * The same agent with the cards of the servers' tools that were listed (name of the server to its cards, in the
     * file's order), for the one request the host is about to make. Only a tool the file names somewhere gets a card;
     * which of them a phase offers is decided as for every card.
     */
    public Agent withServed(Map<String, List<Card>> listed) {
        List<Card> all = new ArrayList<>(cards);
        for (List<Card> one : listed.values()) {
            for (Card card : one) {
                if (Served.named(engine, card.name()) && all.stream().noneMatch(have -> have.name().equals(card.name()))) all.add(card);
            }
        }
        return new Agent(engine, List.copyOf(all), lacks, endpoint, parts, mode);
    }

    /** The servers whose tool lists the next request needs: those the phase offers a tool of, and the person said yes to. */
    public List<Server> serversNeeded(Run run) {
        if (Served.refusedIn(mode) != null) return List.of();
        int at = Phases.now(engine.phases(), run.turns());
        return Served.in(engine, at).stream().filter(server -> Boolean.TRUE.equals(run.servers().get(server.name()))).toList();
    }

    /** What a run waits for, before any prompt is built: {@code kind} is the word of a Want, {@code words} the one in a refusal. */
    public enum Waits {
        MODEL("model", "the model's reply"), NOTES("model", "the model's notes"), PERSON("person", "the person's yes or no"),
        START("person", "the person's yes or no"), // the person is asked whether an MCP server may start (17.3)
        TOOL("tool", "a tool's result"), NOTHING("nothing", "the person to say something");

        public final String kind;
        final String words;

        Waits(String kind, String words) {
            this.kind = kind;
            this.words = words;
        }
    }

    // ---- want: reads the run, changes nothing -------------------------------------------------------

    /** What the run waits for now. Asked twice, it says the same. Rules of section 3, first match wins. */
    public Want want(Run run) {
        Turn.Tool step = run.waiting();
        return switch (waits(run)) {
            case MODEL -> new Want.Model(Prompts.ask(this, run, false), false);
            case NOTES -> new Want.Model(Prompts.ask(this, run, true), true);
            case PERSON -> new Want.Person(step.call());
            case START -> new Want.Person(startQuestion(run));
            case TOOL -> new Want.Tool(step.call());
            case NOTHING -> new Want.Nothing();
        };
    }

    /** Rules of section 3, first match wins. Cheap: no prompt is built. */
    public Waits waits(Run run) {
        if (run.stopped()) return Waits.NOTHING;
        Turn.Tool step = run.waiting();
        if (step != null) {
            if (question(run, step.call().name()) != null) return Waits.START; // a call of a server nobody answered about
            boolean asks = card(step.call().name()) != null && card(step.call().name()).asks();
            return asks && step.allowed() == null ? Waits.PERSON : Waits.TOOL;
        }
        if (run.shorten()) return Waits.NOTES;
        Turn last = run.turns().reversed().stream().filter(turn -> !(turn instanceof Turn.Notes)).findFirst().orElse(null);
        return switch (last) {
            case Turn.Person _, Turn.Tool _ -> Prompts.tooLong(this, run) ? Waits.NOTES
                    : question(run, null) != null ? Waits.START : Waits.MODEL; // the request needs the lists of its servers
            case null, default -> Waits.NOTHING; // the model only talked, or nothing was said yet
        };
    }

    // ---- hear: gives the next run, or refuses ----------------------------------------------------------

    /** The run after it hears something. Throws {@link Refused} (the run is unchanged) when it cannot be heard now. */
    public Run hear(Run run, Heard heard) {
        Waits waits = waits(run);
        return switch (heard) {
            case Heard.Said said -> saying(run, said.words());
            case Heard.Replied replied -> switch (waits) {
                case MODEL -> answered(run, replied.words().trim(), replied.thought().trim(), checked(replied));
                case NOTES -> noted(run, replied);
                default -> throw notWaitedFor(waits, "a model's reply");
            };
            case Heard.Allowed allowed -> switch (waits) {
                case START -> serverAnswered(run, allowed.yes());
                case PERSON -> replaceWaiting(run, step -> allowed.yes() ? step.withAllowed(true)
                        : step.withAllowed(false).closed("The person said no to this call.", true));
                default -> throw notWaitedFor(waits, "a yes or no");
            };
            case Heard.CameBack back -> {
                if (waits != Waits.TOOL) throw notWaitedFor(waits, "a tool's result");
                yield replaceWaiting(run, step -> step.closed(back.words(), back.failed()));
            }
            case Heard.Shorten _ -> shortening(run);
            case Heard.Stopped _ -> stopping(run);
        };
    }

    private Run saying(Run run, String words) {
        if (run.waiting() != null && !run.stopped()) throw new Refused("A tool is in the middle. Say it once that is done, or stop the run.");
        if (words.isBlank()) throw new Refused("Say something first.");
        // A no to a server lasts until the person speaks again.
        Map<String, Boolean> yeses = new LinkedHashMap<>(run.servers());
        yeses.values().removeIf(yes -> !yes);
        return run.with(run.plus(new Turn.Person(words)).turns(), false, run.shorten()).withServers(yeses);
    }

    private Run shortening(Run run) {
        if (run.waiting() != null && !run.stopped()) throw new Refused("A tool is in the middle. Shorten the run once that is done.");
        if (run.stopped()) throw new Refused("The run is stopped. Say something to it first.");
        if (!Prompts.canShorten(run)) throw new Refused("There is nothing to shorten yet.");
        return run.with(run.turns(), false, true);
    }

    /** Every step with no result is closed, so the model is never sent a call without one. */
    private Run stopping(Run run) {
        List<Turn> turns = run.turns().stream().map(turn -> turn instanceof Turn.Tool step && step.waits()
                ? step.closed("The person stopped the run before this answered. It may have run.", true) : turn).toList();
        return run.with(turns, true, false);
    }

    /** The run with its waiting step changed. */
    private static Run replaceWaiting(Run run, UnaryOperator<Turn.Tool> change) {
        Turn.Tool step = run.waiting();
        List<Turn> turns = new ArrayList<>(run.turns());
        turns.set(turns.indexOf(step), change.apply(step));
        return run.withTurns(turns);
    }

    // ---- an answer of the model ------------------------------------------------------------------------

    private static Heard.Replied checked(Heard.Replied replied) {
        if (replied.words().trim().isEmpty() && replied.calls().isEmpty()) {
            throw new Refused("The model answered with nothing: no words and no tool. Ask again.");
        }
        return replied;
    }

    /** The model's turn, then one step for each call it asked for, in order. */
    private Run answered(Run run, String words, String thought, Heard.Replied replied) {
        List<Call> calls = ownIds(run, replied.calls());
        int at = Phases.now(engine.phases(), run.turns());
        List<Turn> steps = new ArrayList<>();
        for (Call call : calls) {
            // A call is judged in the phase the run is in at that call: a goto-phase before it counts.
            Turn.Tool moved = goingTo(call, at);
            if (moved != null && !moved.failed()) at = Phases.place(engine.phases(), Phases.nameGiven(call.with()));
            steps.add(moved != null ? moved : step(run, call, at));
        }
        List<Turn> turns = new ArrayList<>(run.turns());
        turns.add(new Turn.Model(words, thought, calls, replied.used()));
        turns.addAll(steps);
        return run.withTurns(turns);
    }

    /** Notes: only the words count; a call asked for here is not done. */
    private Run noted(Run run, Heard.Replied replied) {
        checked(replied);
        String words = replied.words().trim();
        if (words.isEmpty()) throw new Refused("The model wrote no notes to shorten the run with. Try again.");
        return run.with(run.plus(new Turn.Notes(words, Prompts.notRepliedTo(run), replied.used())).turns(), run.stopped(), false);
    }

    /** Each call gets an id that is in the run once: a model may send none, or the same one twice. */
    static List<Call> ownIds(Run run, List<Call> calls) {
        List<String> taken = new ArrayList<>();
        for (Turn turn : run.turns()) {
            if (turn instanceof Turn.Tool step) taken.add(step.call().id());
        }
        List<Call> owned = new ArrayList<>();
        for (Call call : calls) {
            String id = call.id();
            int number = taken.size() + 1;
            while (id.isEmpty() || taken.contains(id)) id = "call-" + number++;
            taken.add(id);
            owned.add(new Call(id, call.name(), call.with()));
        }
        return owned;
    }

    // ---- a call becomes a step ---------------------------------------------------------------------------

    /** A goto-phase call is answered at once; null when the call is another tool (or there is no other phase). */
    private Turn.Tool goingTo(Call call, int at) {
        List<Phase> phases = engine.phases();
        if (!call.name().equals(Phases.GOTO) || phases.size() < 2) return null;
        String refused = card(Phases.GOTO).refuses(call.with());
        try {
            if (refused != null) throw new Refused(refused);
            String words = Phases.go(phases, at, Phases.nameGiven(call.with()));
            return new Turn.Tool(call, null, words, false);
        } catch (Refused why) {
            return new Turn.Tool(call, null, why.getMessage(), true);
        }
    }

    /** A step that waits to be done, or one that already failed with the reason. */
    private Turn.Tool step(Run run, Call call, int at) {
        String refusal = refusal(run, call, at);
        return new Turn.Tool(call, null, refusal, refusal != null);
    }

    /** Why a call cannot be done in phase {@code at}, or null. First match wins (section 5). */
    private String refusal(Run run, Call call, int at) {
        Served.Part served = Served.apart(engine.mcp(), call.name());
        if (served != null) return servedRefusal(run, served, call, at);
        Card card = card(call.name());
        if (card != null) {
            boolean phaseLacksIt = !engine.phases().isEmpty() && !engine.phases().get(at).has(call.name());
            if (phaseLacksIt) {
                return call.name() + " is not a tool of the " + engine.phases().get(at).name()
                        + " phase. Its tools are: " + names(at) + ".";
            }
            return card.refuses(call.with());
        }
        if (lacks.contains(call.name())) return call.name() + " is not available on this host.";
        return "There is no tool named " + call.name() + ". The tools are: " + names(at) + ".";
    }

    /** The cards offered in phase {@code at}, in the agent's order (all of them without phases). */
    public List<Card> offered(int at) {
        return cards.stream().filter(card -> offeredIn(at, card.name())).toList();
    }

    /** A server's tool is offered as 17.4 says; one of dry's own as the phase's tools line says (all, without phases). */
    private boolean offeredIn(int at, String name) {
        if (Served.apart(engine.mcp(), name) != null) return Served.offers(engine, at, name);
        return engine.phases().isEmpty() || engine.phases().get(at).has(name);
    }

    /** The names of the cards offered in phase {@code at}, then each server tool the file writes for it that is not among them (calc.*). */
    private String names(int at) {
        List<String> names = new ArrayList<>(offered(at).stream().map(Card::name).toList());
        Served.namedIn(engine, at).stream().filter(written -> !names.contains(written)).forEach(names::add);
        return String.join(", ", names);
    }

    public Card card(String name) {
        return cards.stream().filter(card -> card.name().equals(name)).findFirst().orElse(null);
    }

    // ---- MCP servers (section 17) --------------------------------------------------------------------------

    /** Why a call of a server's tool cannot be done in phase {@code at}, or null. Its values are the server's to judge (17.5). */
    private String servedRefusal(Run run, Served.Part part, Call call, int at) {
        String notHere = Served.refusedIn(mode);
        if (notHere != null) return call.name() + ": " + notHere;
        if (!Served.offers(engine, at, call.name())) {
            Phase phase = engine.phases().isEmpty() ? null : engine.phases().get(at);
            return phase != null && phase.tools() != null
                    ? call.name() + " is not a tool of the " + phase.name() + " phase. Its tools are: " + names(at) + "."
                    : call.name() + " is not a tool this engine's file names of the MCP server " + part.server().name()
                            + ". The tools are: " + names(at) + ".";
        }
        return Boolean.FALSE.equals(run.servers().get(part.server().name())) ? Served.saidNo(part.server().name()) : null;
    }

    /**
     * The question to ask the person about starting a server, or null (17.3). {@code forCall}: the name of the call that
     * waits; null when the model is next, and the servers the phase offers a tool of are looked at, in the file's order.
     */
    private Call question(Run run, String forCall) {
        if (Served.refusedIn(mode) != null) return null; // nobody is asked where no server runs
        Server server;
        if (forCall != null) {
            Served.Part part = Served.apart(engine.mcp(), forCall);
            server = part == null ? null : part.server();
        } else {
            int at = Phases.now(engine.phases(), run.turns());
            server = Served.in(engine, at).stream().filter(one -> !run.servers().containsKey(one.name())).findFirst().orElse(null);
        }
        return server == null || run.servers().containsKey(server.name()) ? null : Served.question(server, run);
    }

    /** The question of a run that waits for {@link Waits#START}. */
    private Call startQuestion(Run run) {
        Turn.Tool step = run.waiting();
        return question(run, step == null ? null : step.call().name());
    }

    /** The call the person is asked about now (a step's, or the question about a server), or null. */
    public Call asked(Run run) {
        return switch (waits(run)) {
            case PERSON -> run.waiting().call();
            case START -> startQuestion(run);
            default -> null;
        };
    }

    /** The answer to a question about a server is kept in the run; after a no, the calls of its tools that wait are closed. */
    private Run serverAnswered(Run run, boolean yes) {
        String name = Served.askedAbout(startQuestion(run));
        Map<String, Boolean> answers = new LinkedHashMap<>(run.servers());
        answers.put(name, yes);
        List<Turn> turns = run.turns();
        if (!yes) {
            turns = turns.stream().map(turn -> turn instanceof Turn.Tool step && step.waits()
                    && Served.apart(engine.mcp(), step.call().name()) instanceof Served.Part part && part.server().name().equals(name)
                    ? step.closed(Served.saidNo(name), true) : turn).toList();
        }
        return run.with(turns, run.stopped(), run.shorten()).withServers(answers);
    }

    private static Refused notWaitedFor(Waits waits, String heard) {
        return new Refused("The run did not wait for that: it waits for " + waits.words + ", and heard " + heard + ".");
    }
}
