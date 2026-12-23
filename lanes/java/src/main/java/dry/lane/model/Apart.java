package dry.lane.model;

import dry.lane.domain.Message;
import dry.lane.domain.Prompt;
import dry.lane.engine.Artifacts;
import java.util.ArrayList;
import java.util.List;

/**
 * A Prompt's messages with the artifacts taken out again. Section 8 puts the artifacts at the end of the last
 * user message (or in a user message of their own); messages, responses and command send them apart.
 */
record Apart(List<Message> messages, String artifacts) {

    static Apart of(Prompt prompt) {
        List<Message> messages = new ArrayList<>(prompt.messages());
        Message last = messages.isEmpty() ? null : messages.getLast();
        if (last == null || !last.role().equals("user")) return new Apart(messages, "");
        if (last.content().startsWith(Artifacts.LEAD)) {
            messages.removeLast();
            return new Apart(messages, last.content());
        }
        int at = last.content().lastIndexOf("\n\n" + Artifacts.LEAD);
        if (at < 0) return new Apart(messages, "");
        messages.set(messages.size() - 1, Message.user(last.content().substring(0, at)));
        return new Apart(messages, last.content().substring(at + 2));
    }
}
