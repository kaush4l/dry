package dry.lane.model;

import dry.lane.domain.Api;
import dry.lane.domain.Endpoint;
import dry.lane.domain.Heard;
import dry.lane.domain.Json;
import java.net.URI;
import java.util.List;

/** The endpoint's key (section 16.1): read when a request is sent, sent only where it is safe, never kept. */
final class Key {
    private Key() {}

    /** The key to send, or null when there is none. A command's key is never used, so it is not even looked at. */
    static String read(Endpoint endpoint) throws ModelFailed {
        if (endpoint.key() == null || endpoint.api() == Api.COMMAND) return null;
        String value = System.getenv(endpoint.key());
        if (value == null) throw ModelFailed.keyNotSet(endpoint.key());
        if (value.isEmpty()) return null; // an empty value is no key: nothing is sent
        if (!safeToSendTo(endpoint.address())) throw ModelFailed.keyNotSent(endpoint.address());
        return value;
    }

    /** https anywhere, or http on this machine. */
    static boolean safeToSendTo(String address) {
        String host = URI.create(address).getHost();
        return address.startsWith("https://") || List.of("localhost", "127.0.0.1", "[::1]").contains(host);
    }

    /** The reply, put together, must not show the key (it stood cut over two pieces, so it was not hidden as it came). */
    static void refuseIfShown(String key, Heard.Replied replied) throws ModelFailed {
        if (key == null) return;
        String everything = replied.words() + "\n" + replied.thought() + "\n" + Json.compact(replied.calls());
        if (everything.contains(key)) throw ModelFailed.keyRepeated();
    }
}
