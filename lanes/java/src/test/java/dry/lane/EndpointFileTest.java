package dry.lane;

import static org.junit.jupiter.api.Assertions.*;

import dry.lane.domain.Api;
import dry.lane.domain.Endpoint;
import dry.lane.engine.EngineFiles;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** The endpoint file (section 16.6): what each API needs and refuses, and the sentence of the first mistake. */
class EndpointFileTest {
    @TempDir Path folder;

    private Path file(String api, String... lines) throws IOException {
        Path file = folder.resolve("model.md");
        Files.writeString(file, "The model.\n\n## endpoint\n- api: " + api + "\n" + String.join("\n", lines) + "\n");
        return file;
    }

    private String mistake(Path file) {
        return assertThrows(IllegalStateException.class, () -> EngineFiles.endpoint(file)).getMessage();
    }

    @Test
    void theLimitLeftOutIs8192UnderTheApisFirstKey() throws IOException {
        Endpoint endpoint = EngineFiles.endpoint(file("responses", "- address: http://127.0.0.1:8090/v1/", "- model: mock"));
        assertEquals(Api.RESPONSES, endpoint.api());
        assertEquals("http://127.0.0.1:8090/v1", endpoint.address());
        assertEquals(8192, endpoint.limit());
        assertEquals("max_output_tokens", endpoint.limitKey());
    }

    @Test
    void aCommandNeedsNoAddressNoModelAndNoRoomAboveItsLimit() throws IOException {
        Endpoint endpoint = EngineFiles.endpoint(file("command", "- command:  claude -p ", "- max_tokens: 300", "- holds: 100"));
        assertEquals("claude -p", endpoint.command());
        assertEquals("", endpoint.address());
    }

    @Test
    void aLineIsRefusedWithItsNumberAndTheFileAsGiven() throws IOException {
        Path file = file("chat", "- address: http://127.0.0.1:8090/v1", "- model: mock", "- key: sk-abc123");
        assertEquals(file + ", line 7: `key` is the name of an environment variable (LIKE_THIS) that holds the key, never the key itself", mistake(file));
    }

    @Test
    void anotherApisLimitKeyIsRefused() throws IOException {
        Path file = file("messages", "- address: http://127.0.0.1:8090/v1", "- model: mock", "- max_completion_tokens: 300");
        assertEquals(file + ": `max_completion_tokens` is the answer limit of another API; `messages` takes `max_tokens`", mistake(file));
    }

    @Test
    void holdsMustBeMoreThanTheLimit() throws IOException {
        Path file = file("responses", "- address: http://127.0.0.1:8090/v1", "- model: mock", "- max_output_tokens: 300", "- holds: 300");
        assertEquals(file + ": `holds` counts the answer too, so it is more than `max_output_tokens` (300)", mistake(file));
    }

    @Test
    void anApiThatIsNoneOfTheFourIsRefused() throws IOException {
        Path file = file("telepathy", "- address: http://127.0.0.1:8090/v1", "- model: mock");
        assertEquals(file + ": `telepathy` is not an API this app speaks (chat, responses, messages, command)", mistake(file));
    }
}
