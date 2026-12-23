package dry.lane.api;

import dry.lane.domain.*;
import io.swagger.v3.oas.annotations.media.Schema;
import java.util.Map;

/** The small bodies of requests and answers that are not part of the domain. Names are the schema names of section 11. */
public interface Bodies {
    record Hello(String lane, String language, String framework, int protocol, String model, String address) {}

    record Start(String engine, String name, String words, Mode mode, Pace pace) {}

    record Done(String done) {}

    record Words(String words) {}

    record Answer(String call, boolean yes) {}

    @Schema(name = "Pace")
    record PaceBody(Pace pace) {}

    record CameBack(String call, String words, boolean failed, Map<String, String> files) {}

    record Files(Map<String, String> files) {}
}
