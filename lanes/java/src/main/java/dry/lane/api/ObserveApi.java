package dry.lane.api;

import dry.lane.api.Bodies.Hello;
import dry.lane.domain.*;
import dry.lane.engine.EngineFiles;
import dry.lane.host.Events;
import dry.lane.host.Instances;
import dry.lane.host.Rejected;
import dry.lane.model.ModelClient;
import dry.lane.telemetry.Telemetry;
import io.swagger.v3.oas.annotations.Hidden;
import io.swagger.v3.oas.annotations.Operation;
import io.swagger.v3.oas.annotations.tags.Tag;
import java.util.List;
import java.util.Map;
import org.springframework.http.MediaType;
import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.PathVariable;
import org.springframework.web.bind.annotation.RequestParam;
import org.springframework.web.bind.annotation.RestController;
import org.springframework.web.servlet.mvc.method.annotation.SseEmitter;

/** The routes for looking: what the lane is, its engines and tools, moments, events and traces. */
@RestController
public record ObserveApi(Instances instances, EngineFiles files, ModelClient model, Events events, Telemetry telemetry) {

    @GetMapping("/v1/hello")
    @Tag(name = "observe")
    @Operation(operationId = "hello", summary = "Which lane this is, and which model it asks")
    public Hello hello() {
        return new Hello("java", "Java 25", "Spring Boot 4.2.1, Spring AI 2.1.1", 1, model.endpoint().model(), model.endpoint().address());
    }

    @GetMapping("/v1/engines")
    @Tag(name = "engines")
    @Operation(operationId = "listEngines", summary = "The engines, by name")
    public List<Engine> engines() { return instances.engines(); }

    @GetMapping("/v1/tools")
    @Tag(name = "engines")
    @Operation(operationId = "listTools", summary = "The cards of the tools, as they are in a mode")
    public List<Card> tools(@RequestParam(defaultValue = "native") String mode) {
        if (!mode.equals("native") && !mode.equals("embedded")) throw Rejected.badRequest("The mode is native or embedded, not " + mode + ".");
        return files.cards(Mode.valueOf(mode.toUpperCase()));
    }

    @GetMapping("/v1/instances/{id}/moments")
    @Tag(name = "observe")
    @Operation(operationId = "listMoments", summary = "What was heard, step by step, oldest first")
    public List<Moment> moments(@PathVariable String id) { return instances.get(id).momentList(); }

    @GetMapping("/v1/instances/{id}/moments/{seq}")
    @Tag(name = "observe")
    @Operation(operationId = "openMoment", summary = "One moment with the run before and after and the prompt")
    public MomentShown moment(@PathVariable String id, @PathVariable int seq) { return instances.get(id).moment(seq); }

    @GetMapping(value = "/v1/events", produces = MediaType.TEXT_EVENT_STREAM_VALUE)
    @Tag(name = "observe")
    @Operation(operationId = "events", summary = "Server-sent events: hello, instance, growing, moment, gone")
    public SseEmitter stream() { return events.subscribe(instances::hello); }

    @GetMapping("/v1/traces")
    @Tag(name = "observe")
    @Operation(operationId = "listTraces", summary = "The newest traces")
    public List<Trace> traces(@RequestParam(defaultValue = "50") int limit) { return telemetry.store().traces(Math.max(0, limit)); }

    @GetMapping("/v1/traces/{trace_id}")
    @Tag(name = "observe")
    @Operation(operationId = "openTrace", summary = "The spans of one trace, by start")
    public List<Span> trace(@PathVariable("trace_id") String traceId) { return telemetry.store().spans(traceId); }

    @GetMapping("/healthz")
    @Hidden
    public Map<String, Boolean> healthz() { return Map.of("ok", true); }
}
