package dry.lane.mcp;

import dry.lane.domain.Call;
import dry.lane.domain.Card;
import dry.lane.domain.Growing;
import dry.lane.domain.Heard;
import dry.lane.domain.Message;
import dry.lane.domain.Prompt;
import java.util.List;

/**
 * A server's tool is {@code calc.add} everywhere in dry, but the model APIs take no dot in a tool's name (17.7). On the way
 * out the FIRST dot is written {@code __}; on the way back the FIRST {@code __} is read as the dot. dry's own tools and a
 * server's name have neither, so the first one is always the one written here: {@code files.read__all} goes as
 * {@code files__read__all} and comes back as it was.
 */
public final class WireNames {
    private WireNames() {}

    public static String out(String name) {
        int dot = name.indexOf('.');
        return dot < 0 ? name : name.substring(0, dot) + "__" + name.substring(dot + 1);
    }

    public static String back(String name) {
        int underscores = name.indexOf("__");
        return underscores < 0 ? name : name.substring(0, underscores) + "." + name.substring(underscores + 2);
    }

    /** The prompt as the model's API is sent it: the cards, and the calls of earlier turns, by their wire names. */
    public static Prompt out(Prompt prompt) {
        List<Card> cards = prompt.tools().stream().map(card -> new Card(out(card.name()), card.about(), card.takes(), card.asks())).toList();
        List<Message> messages = prompt.messages().stream()
                .map(message -> new Message(message.role(), message.content(), message.calls().stream().map(WireNames::out).toList(), message.callId()))
                .toList();
        return new Prompt(prompt.system(), messages, cards, prompt.mustCall());
    }

    /** The answer as the engine hears it: the calls by dry's names again. */
    public static Heard.Replied back(Heard.Replied replied) {
        return new Heard.Replied(replied.words(), replied.thought(), replied.calls().stream().map(WireNames::back).toList(), replied.used());
    }

    /** What the person watches: the names of the calls so far, by dry's names. */
    public static Growing back(Growing growing) {
        return growing == null ? null : new Growing(growing.words(), growing.thought(), growing.calls().stream().map(WireNames::back).toList());
    }

    private static Call out(Call call) { return new Call(call.id(), out(call.name()), call.with()); }

    private static Call back(Call call) { return new Call(call.id(), back(call.name()), call.with()); }
}
