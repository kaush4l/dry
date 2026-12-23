package dry.lane.api;

import dry.lane.api.Bodies.Answer;
import dry.lane.api.Bodies.CameBack;
import dry.lane.api.Bodies.Done;
import dry.lane.api.Bodies.Files;
import dry.lane.api.Bodies.PaceBody;
import dry.lane.api.Bodies.Start;
import dry.lane.api.Bodies.Words;
import dry.lane.domain.Shown;
import dry.lane.domain.Summary;
import dry.lane.host.Instances;
import dry.lane.host.Rejected;
import io.swagger.v3.oas.annotations.Operation;
import io.swagger.v3.oas.annotations.tags.Tag;
import java.util.List;
import org.springframework.http.HttpStatus;
import org.springframework.http.ResponseEntity;
import org.springframework.web.bind.annotation.DeleteMapping;
import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.PathVariable;
import org.springframework.web.bind.annotation.PostMapping;
import org.springframework.web.bind.annotation.RequestBody;
import org.springframework.web.bind.annotation.RestController;

/** The routes that start, change and remove instances. Thin: each one asks Instances or an Instance. */
@RestController
@Tag(name = "instances")
public record InstanceApi(Instances instances) {

    @GetMapping("/v1/instances")
    @Operation(operationId = "listInstances", summary = "List the instances, oldest first")
    public List<Summary> list() { return instances.list(); }

    @PostMapping("/v1/instances")
    @Operation(operationId = "startInstance", summary = "Start an instance of an engine")
    public ResponseEntity<Summary> start(@RequestBody Start body) {
        if (body.engine() == null) throw Rejected.badRequest("Say which engine to start: `engine` is missing.");
        Summary started = instances.start(body.engine(), body.name(), body.words(), body.mode(), body.pace());
        return ResponseEntity.status(HttpStatus.CREATED).body(started);
    }

    @GetMapping("/v1/instances/{id}")
    @Operation(operationId = "openInstance", summary = "One instance with its whole run")
    public Shown open(@PathVariable String id) { return instances.get(id).shown(); }

    @DeleteMapping("/v1/instances/{id}")
    @Operation(operationId = "removeInstance", summary = "Stop an instance and delete its folder")
    public Done remove(@PathVariable String id) {
        instances.remove(id);
        return new Done("Removed " + id + ".");
    }

    @PostMapping("/v1/instances/{id}/say")
    @Operation(operationId = "say", summary = "Say something to the instance")
    public Done say(@PathVariable String id, @RequestBody Words body) { return new Done(instances.get(id).say(body.words())); }

    @PostMapping("/v1/instances/{id}/stop")
    @Operation(operationId = "stop", summary = "Stop the run: cancel the model or kill the command")
    public Done stop(@PathVariable String id) { return new Done(instances.get(id).stop()); }

    @PostMapping("/v1/instances/{id}/allow")
    @Operation(operationId = "allow", summary = "Answer yes or no to the call that asks")
    public Done allow(@PathVariable String id, @RequestBody Answer body) { return new Done(instances.get(id).allow(body.call(), body.yes())); }

    @PostMapping("/v1/instances/{id}/again")
    @Operation(operationId = "again", summary = "Try again what failed")
    public Done again(@PathVariable String id) { return new Done(instances.get(id).again()); }

    @PostMapping("/v1/instances/{id}/shorten")
    @Operation(operationId = "shorten", summary = "Have the model write notes and carry on from them")
    public Done shorten(@PathVariable String id) { return new Done(instances.get(id).shorten()); }

    @PostMapping("/v1/instances/{id}/step")
    @Operation(operationId = "step", summary = "Do exactly one step of a paused instance")
    public Done step(@PathVariable String id) { return new Done(instances.get(id).stepOnce()); }

    @PostMapping("/v1/instances/{id}/pace")
    @Operation(operationId = "setPace", summary = "Set the pace: run on by itself, or wait before each step")
    public Done pace(@PathVariable String id, @RequestBody PaceBody body) {
        if (body.pace() == null) throw Rejected.badRequest("Say the pace: `pace` is run or step.");
        return new Done(instances.get(id).setPace(body.pace()));
    }

    @PostMapping("/v1/instances/{id}/came-back")
    @Operation(operationId = "cameBack", summary = "The page gives back a tool's result (embedded mode)")
    public Done cameBack(@PathVariable String id, @RequestBody CameBack body) {
        return new Done(instances.get(id).cameBack(body.call(), body.words(), body.failed(), body.files()));
    }

    @GetMapping("/v1/instances/{id}/files")
    @Operation(operationId = "listFiles", summary = "The text files of the work folder")
    public Files files(@PathVariable String id) { return new Files(instances.get(id).files()); }
}
