package dry.lane;

import dry.lane.api.ProblemValve;
import dry.lane.domain.Json;
import dry.lane.domain.Problem;
import dry.lane.engine.EngineFiles;
import dry.lane.host.Events;
import dry.lane.host.Instances;
import dry.lane.model.ModelClient;
import dry.lane.telemetry.Telemetry;
import io.swagger.v3.core.converter.ModelConverters;
import io.swagger.v3.oas.models.info.Info;
import io.swagger.v3.oas.models.servers.Server;
import java.nio.file.Path;
import java.util.List;
import org.apache.catalina.core.StandardHost;
import org.springdoc.core.customizers.OpenApiCustomizer;
import org.springframework.beans.factory.annotation.Value;
import org.springframework.boot.tomcat.servlet.TomcatServletWebServerFactory;
import org.springframework.boot.web.server.WebServerFactoryCustomizer;
import org.springframework.context.annotation.Bean;
import org.springframework.context.annotation.Configuration;
import tools.jackson.databind.json.JsonMapper;

/**
 * Builds the few objects of the lane and hands them to whoever asks (constructor injection, nothing hidden).
 * Settings come from the environment (section 13): LANE_SHARED, LANE_STATE, DRY_MODEL_FILE, OTEL_EXPORTER_OTLP_ENDPOINT.
 */
@Configuration
public class AppConfig {

    /** Our one JSON mapper (snake_case, nulls written) is the one Spring uses for requests and answers. */
    @Bean
    JsonMapper jsonMapper() { return Json.MAPPER; }

    @Bean(destroyMethod = "close")
    Telemetry telemetry(@Value("${OTEL_EXPORTER_OTLP_ENDPOINT:}") String otlp) {
        return new Telemetry(otlp);
    }

    @Bean
    EngineFiles engineFiles(@Value("${LANE_SHARED:../shared}") String shared) {
        return new EngineFiles(Path.of(shared));
    }

    @Bean
    ModelClient modelClient(@Value("${LANE_SHARED:../shared}") String shared, @Value("${DRY_MODEL_FILE:}") String file,
                            Telemetry telemetry) {
        Path modelFile = file.isBlank() ? Path.of(shared, "models", "local.md") : Path.of(file);
        return new ModelClient(EngineFiles.endpoint(modelFile), telemetry.tracer());
    }

    /**
     * The OpenAPI document: a relative server address, so Swagger UI's Execute also works behind the web
     * lane's proxy, and Problem, which is the type of no route's answer, added by hand.
     */
    @Bean
    OpenApiCustomizer openApiDocument() {
        return openApi -> {
            openApi.info(new Info().title("dry lane: java").version("0.1.0")).servers(List.of(new Server().url(".")));
            ModelConverters.getInstance().read(Problem.class).forEach((name, schema) -> openApi.getComponents().addSchemas(name, schema));
        };
    }

    /** Tomcat's own error pages (an address that cannot be decoded) become Problems too. */
    @Bean
    WebServerFactoryCustomizer<TomcatServletWebServerFactory> problemPages() {
        return factory -> factory.addContextCustomizers(context -> {
            if (context.getParent() instanceof StandardHost host) host.setErrorReportValveClass(ProblemValve.class.getName());
        });
    }

    @Bean
    Events events() { return new Events(); }

    @Bean(destroyMethod = "close")
    Instances instances(@Value("${LANE_STATE:./state}") String state, EngineFiles files, ModelClient model,
                        Telemetry telemetry, Events events) {
        return new Instances(Path.of(state).toAbsolutePath(), files, model, telemetry, events);
    }
}
