package dry.lane.api;

import io.swagger.v3.oas.annotations.Hidden;
import java.util.Map;
import org.springframework.core.io.ClassPathResource;
import org.springframework.core.io.Resource;
import org.springframework.http.MediaType;
import org.springframework.http.ResponseEntity;
import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.PathVariable;
import org.springframework.web.bind.annotation.RestController;

/**
 * Swagger UI as one plain page. Every address in it is relative (docs/..., openapi.json), so it also works
 * behind the web lane's proxy at /lane/java/docs. The two files come from the swagger-ui webjar.
 */
@RestController
@Hidden
public class DocsApi {
    private static final String WEBJAR = "META-INF/resources/webjars/swagger-ui/5.36.0/";
    private static final Map<String, String> FILES = Map.of(
            "swagger-ui.css", "text/css", "swagger-ui-bundle.js", "text/javascript");
    private static final String PAGE = """
            <!doctype html><html><head><meta charset="utf-8"><title>dry lane: Swagger UI</title>
            <link rel="stylesheet" href="docs/swagger-ui.css"></head>
            <body><div id="ui"></div><script src="docs/swagger-ui-bundle.js"></script>
            <script>SwaggerUIBundle({ url: "openapi.json", dom_id: "#ui" })</script></body></html>""";

    @GetMapping(value = "/docs", produces = MediaType.TEXT_HTML_VALUE)
    public String page() { return PAGE; }

    @GetMapping("/docs/{file}")
    public ResponseEntity<Resource> file(@PathVariable String file) {
        String type = FILES.get(file);
        if (type == null) return ResponseEntity.notFound().build();
        return ResponseEntity.ok().contentType(MediaType.parseMediaType(type)).body(new ClassPathResource(WEBJAR + file));
    }
}
