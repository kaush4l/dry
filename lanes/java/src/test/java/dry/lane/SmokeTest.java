package dry.lane;

import static org.junit.jupiter.api.Assertions.*;

import dry.lane.domain.Json;
import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.nio.file.Path;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;
import org.springframework.boot.test.context.SpringBootTest;
import org.springframework.boot.test.web.server.LocalServerPort;
import org.springframework.test.context.DynamicPropertyRegistry;
import org.springframework.test.context.DynamicPropertySource;
import tools.jackson.databind.JsonNode;

/** The one test with a Spring context: the real application on a random port, with the mock model's file. */
@SpringBootTest(webEnvironment = SpringBootTest.WebEnvironment.RANDOM_PORT, properties = "server.port=0")
class SmokeTest {
    @TempDir
    static Path state;

    @DynamicPropertySource
    static void settings(DynamicPropertyRegistry registry) {
        registry.add("LANE_STATE", state::toString);
        registry.add("DRY_MODEL_FILE", () -> "../shared/models/mock.md");
        registry.add("LANE_SHARED", () -> "../shared");
    }

    @LocalServerPort
    int port;

    private HttpResponse<String> get(String path) throws Exception {
        var request = HttpRequest.newBuilder(URI.create("http://localhost:" + port + path)).GET().build();
        return HttpClient.newHttpClient().send(request, HttpResponse.BodyHandlers.ofString());
    }

    @Test
    void healthzSaysOk() throws Exception {
        HttpResponse<String> answer = get("/healthz");
        assertEquals(200, answer.statusCode());
        assertEquals(true, Json.MAPPER.readTree(answer.body()).get("ok").asBoolean());
    }

    @Test
    void theEnginesAreBuilderAndHelper() throws Exception {
        HttpResponse<String> answer = get("/v1/engines");
        assertEquals(200, answer.statusCode());
        JsonNode engines = Json.MAPPER.readTree(answer.body());
        assertEquals("builder", engines.get(0).get("name").asString());
        assertEquals("helper", engines.get(1).get("name").asString());
        assertEquals(3, engines.get(0).get("phases").size());
    }

    @Test
    void anUnknownRouteIsAProblemWithCodeNotFound() throws Exception {
        HttpResponse<String> answer = get("/v1/nothing-here");
        assertEquals(404, answer.statusCode());
        assertTrue(answer.headers().firstValue("content-type").orElse("").startsWith("application/json"));
        JsonNode problem = Json.MAPPER.readTree(answer.body());
        assertEquals("not_found", problem.get("code").asString());
        assertTrue(problem.get("error").asString().length() > 0);
    }
}
