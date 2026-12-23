package dry.lane.model;

import static org.junit.jupiter.api.Assertions.*;

import dry.lane.domain.*;
import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import org.junit.jupiter.api.Test;
import tools.jackson.databind.JsonNode;

/** The pure parts of the model APIs (section 16): the request each is sent, and an answer's events put together. */
class ModelApisTest {
    private static final Card READ = Card.ofText("read", "Reads a file.", false, List.of(new Card.Takes("path", "Where", true)));
    private static final String ARTIFACTS = "Your artifacts now:\n\nnote";

    /** The person, a model turn with a call, its failed result, and the person again, the artifacts at the end of that. */
    private static Prompt prompt(boolean mustCall) {
        var messages = List.of(
                Message.user("hi"),
                new Message("assistant", "Reading.", List.of(new Call("c1", "read", Map.of("path", "a.txt"))), null),
                new Message("tool", "Failed: no such file", List.of(), "c1"),
                Message.user("again\n\n" + ARTIFACTS));
        return new Prompt("Be brief.", messages, List.of(READ), mustCall);
    }

    private static Endpoint endpoint(Api api, String limitKey) {
        return new Endpoint("test", api, "http://127.0.0.1:1/v1", "mock", "", 4096, limitKey, null, null);
    }

    private static JsonNode json(String text) { return Json.MAPPER.readTree(text); }

    private static JsonNode asJson(Object value) { return Json.MAPPER.valueToTree(value); }

    // ---- the artifacts go apart ---------------------------------------------------------------------------

    @Test
    void artifactsAtTheEndOfTheLastUserMessageComeOutAgain() {
        Apart apart = Apart.of(prompt(false));
        assertEquals("again", apart.messages().getLast().content());
        assertEquals(ARTIFACTS, apart.artifacts());
    }

    @Test
    void artifactsOfTheirOwnAreTheirOwn() {
        var messages = List.of(Message.user("hi"), new Message("assistant", "ok", List.of(), null), Message.user(ARTIFACTS));
        Apart apart = Apart.of(new Prompt("S", messages, List.of(), false));
        assertEquals(2, apart.messages().size());
        assertEquals(ARTIFACTS, apart.artifacts());
    }

    // ---- messages ----------------------------------------------------------------------------------------

    @Test
    void messagesRequestGathersWhatTheUserSaysAndSendsTheArtifactsLast() {
        var body = asJson(Messages.body(endpoint(Api.MESSAGES, "max_tokens"), prompt(true)));
        assertEquals(json("""
                {"model":"mock","system":"Be brief.","stream":true,"max_tokens":4096,
                 "tool_choice":{"type":"any"},
                 "tools":[{"name":"read","description":"Reads a file.","input_schema":%s}],
                 "messages":[
                  {"role":"user","content":[{"type":"text","text":"hi"}]},
                  {"role":"assistant","content":[{"type":"text","text":"Reading."},
                     {"type":"tool_use","id":"c1","name":"read","input":{"path":"a.txt"}}]},
                  {"role":"user","content":[
                     {"type":"tool_result","tool_use_id":"c1","content":"no such file","is_error":true},
                     {"type":"text","text":"again"},
                     {"type":"text","text":"Your artifacts now:\\n\\nnote"}]}]}
                """.formatted(Json.compact(READ.takes()))), body);
    }

    @Test
    void messagesRequestHasNoToolChoiceWithoutAMustCall() {
        assertFalse(asJson(Messages.body(endpoint(Api.MESSAGES, "max_tokens"), prompt(false))).has("tool_choice"));
    }

    @Test
    void messagesAnswerIsPutTogetherFromBlocks() throws Exception {
        List<JsonNode> events = events("""
                data: {"type":"message_start","message":{"usage":{"input_tokens":50,"cache_read_input_tokens":80,"output_tokens":1}}}

                data: {"type":"ping"}

                data: {"type":"content_block_start","content_block":{"type":"thinking"}}

                data: {"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"Hm."}}

                data: {"type":"content_block_start","content_block":{"type":"text","text":""}}

                data: {"type":"content_block_delta","delta":{"type":"text_delta","text":"Look"}}

                data: {"type":"content_block_delta","delta":{"type":"text_delta","text":"ing."}}

                data: {"type":"content_block_start","content_block":{"type":"tool_use","id":"m1","name":"read","input":{}}}

                data: {"type":"content_block_delta","delta":{"type":"input_json_delta","partial_json":"{\\"path\\":"}}

                data: {"type":"content_block_delta","delta":{"type":"input_json_delta","partial_json":"\\"a.txt\\"}"}}

                data: {"type":"content_block_start","content_block":{"type":"tool_use","id":"m2","name":"read","input":{}}}

                data: {"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":7}}

                data: {"type":"message_stop"}

                """);
        Heard.Replied replied = Messages.answer(events);
        assertEquals("Looking.", replied.words());
        assertEquals("Hm.", replied.thought());
        assertEquals(List.of(new Call("m1", "read", Map.of("path", "a.txt")), new Call("m2", "read", Map.of())), replied.calls());
        assertEquals(new Used(130, 7), replied.used());
    }

    @Test
    void messagesAnswerWithoutItsEndIsUnfinished() throws Exception {
        var failed = assertThrows(ModelFailed.class, () -> Messages.answer(events("data: {\"type\":\"message_start\",\"message\":{}}\n\n")));
        assertEquals("The model's answer ended before it was finished.", failed.getMessage());
    }

    @Test
    void messagesAnswerThatHitTheLimitIsCutOff() throws Exception {
        var failed = assertThrows(ModelFailed.class, () -> Messages.answer(events("""
                data: {"type":"message_start","message":{}}

                data: {"type":"message_delta","delta":{"stop_reason":"max_tokens"}}

                data: {"type":"message_stop"}

                """)));
        assertEquals("The model's answer was cut off: it passed the endpoint's answer limit. Raise `max_tokens` in the endpoint's file.", failed.getMessage());
    }

    // ---- responses ---------------------------------------------------------------------------------------

    @Test
    void responsesRequestIsAListOfItems() {
        var body = asJson(Responses.body(endpoint(Api.RESPONSES, "max_output_tokens"), prompt(true)));
        assertEquals(json("""
                {"model":"mock","instructions":"Be brief.","store":false,"stream":true,
                 "include":["reasoning.encrypted_content"],"max_output_tokens":4096,"tool_choice":"required",
                 "tools":[{"type":"function","name":"read","description":"Reads a file.","parameters":%s}],
                 "input":[
                  {"role":"user","content":"hi"},
                  {"role":"assistant","content":"Reading."},
                  {"type":"function_call","call_id":"c1","name":"read","arguments":"{\\"path\\":\\"a.txt\\"}"},
                  {"type":"function_call_output","call_id":"c1","output":"Failed: no such file"},
                  {"role":"user","content":"again"},
                  {"role":"user","content":"Your artifacts now:\\n\\nnote"}]}
                """.formatted(Json.compact(READ.takes()))), body);
    }

    @Test
    void responsesAnswerIsTheLastCompletedEvent() throws Exception {
        Heard.Replied replied = Responses.answer(events("""
                data: {"type":"response.output_text.delta","delta":"not read"}

                data: {"type":"response.completed","response":{"status":"completed","usage":{"input_tokens":130,"output_tokens":7},"output":[
                data: {"type":"reasoning","summary":[{"text":"First"},{"text":" the file."}]},
                data: {"type":"message","content":[{"text":"I will "},{"text":"read."}]},
                data: {"type":"function_call","call_id":"r1","name":"read","arguments":"{\\"path\\":\\"a.txt\\"}"},
                data: {"type":"function_call","call_id":"r2","name":"read","arguments":{"path":"b.txt"}}]}}

                """));
        assertEquals("I will read.", replied.words());
        assertEquals("First the file.", replied.thought());
        assertEquals(List.of(new Call("r1", "read", Map.of("path", "a.txt")), new Call("r2", "read", Map.of("path", "b.txt"))), replied.calls());
        assertEquals(new Used(130, 7), replied.used());
    }

    @Test
    void responsesIncompleteIsCutOffAndNoEndIsUnfinished() throws Exception {
        var cut = assertThrows(ModelFailed.class, () -> Responses.answer(events("data: {\"type\":\"response.incomplete\",\"response\":{\"status\":\"incomplete\"}}\n\n")));
        assertTrue(cut.getMessage().endsWith("Raise `max_output_tokens` in the endpoint's file."));
        var unfinished = assertThrows(ModelFailed.class, () -> Responses.answer(events("data: {\"type\":\"response.output_text.delta\",\"delta\":\"x\"}\n\n")));
        assertEquals("The model's answer ended before it was finished.", unfinished.getMessage());
    }

    // ---- command -----------------------------------------------------------------------------------------

    @Test
    void commandIsGivenTheTalkAsText() {
        assertEquals("Be brief.\n\nPerson: hi\n\nYou: Reading.\n\nTool read: no such file\n\nPerson: again\n\n" + ARTIFACTS,
                Command.text(prompt(true)));
    }

    // ---- the stream --------------------------------------------------------------------------------------

    @Test
    void anEventIsItsDataLinesJoined() throws Exception {
        var seen = new ArrayList<JsonNode>();
        List<JsonNode> events = ServerSent.read(stream(": a comment\r\nevent: ignored\r\ndata: {\"a\":\r\ndata:1}\r\n\r\ndata: [DONE]\n\ndata: {\"b\":2}"),
                "http://x", null, seen::add);
        assertEquals(List.of(json("{\"a\":1}"), json("{\"b\":2}")), events);
        assertEquals(events, seen);
    }

    @Test
    void theKeyIsHiddenWhereTheReplyRepeatsItWhole() throws Exception {
        List<JsonNode> events = ServerSent.read(stream("data: {\"text\":\"my key is sk_secret\"}\n\n"), "http://x", "sk_secret", node -> { });
        assertEquals("my key is [the key]", events.getFirst().path("text").asString());
    }

    @Test
    void whatIsNotJsonFailsBeforeAnErrorEventDoes() {
        var failed = assertThrows(ModelFailed.class, () -> ServerSent.read(
                stream("data: {\"error\":{\"message\":\"busy\"}}\n\ndata: not json\n\n"), "http://x", null, node -> { }));
        assertEquals("The model's server sent something that is not JSON.", failed.getMessage());
    }

    @Test
    void anErrorEventIsSaidInTheServersWordsWhereverItStands() {
        for (String error : List.of("{\"error\":{\"message\":\"busy\"}}", "{\"error\":\"busy\"}",
                "{\"type\":\"response.failed\",\"response\":{\"error\":{\"message\":\"busy\"}}}", "{\"type\":\"error\",\"message\":\"busy\"}")) {
            var failed = assertThrows(ModelFailed.class, () -> ServerSent.read(
                    stream("data: {\"type\":\"message_stop\"}\n\ndata: " + error + "\n\n"), "http://x", null, node -> { }));
            assertEquals("The model server stopped in the middle of its answer: busy", failed.getMessage(), error);
        }
    }

    private static ByteArrayInputStream stream(String text) { return new ByteArrayInputStream(text.getBytes(StandardCharsets.UTF_8)); }

    private static List<JsonNode> events(String text) throws IOException, ModelFailed {
        return ServerSent.read(stream(text), "http://x", null, node -> { });
    }
}
