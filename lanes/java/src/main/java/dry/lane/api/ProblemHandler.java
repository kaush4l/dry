package dry.lane.api;

import dry.lane.domain.Problem;
import dry.lane.host.Rejected;
import jakarta.servlet.http.HttpServletRequest;
import org.springframework.http.ResponseEntity;
import org.springframework.web.bind.annotation.ExceptionHandler;
import org.springframework.web.bind.annotation.RestControllerAdvice;

/** Every error a client sees is a Problem: one sentence and a code. No stack trace, no framework page. */
@RestControllerAdvice
public class ProblemHandler {

    @ExceptionHandler(Rejected.class)
    ResponseEntity<Problem> rejected(Rejected rejected) {
        return answer(rejected.status, rejected.code, rejected.getMessage());
    }

    /** A body that is not JSON, a value that is wrong, a missing parameter: the person's request is at fault. */
    @ExceptionHandler({org.springframework.http.converter.HttpMessageNotReadableException.class,
            org.springframework.web.method.annotation.MethodArgumentTypeMismatchException.class,
            org.springframework.web.bind.MissingServletRequestParameterException.class,
            org.springframework.web.HttpMediaTypeNotSupportedException.class})
    ResponseEntity<Problem> unreadable(Exception problem) {
        return answer(400, "bad_request", "The request could not be read: send JSON with the fields the route takes.");
    }

    /** An unknown route, or a known one with the wrong method. */
    @ExceptionHandler({org.springframework.web.servlet.resource.NoResourceFoundException.class,
            org.springframework.web.servlet.NoHandlerFoundException.class,
            org.springframework.web.HttpRequestMethodNotSupportedException.class})
    ResponseEntity<Problem> noRoute(HttpServletRequest request) {
        return answer(404, "not_found", "There is no route " + request.getMethod() + " " + request.getRequestURI() + ".");
    }

    @ExceptionHandler(Exception.class)
    ResponseEntity<Problem> broke(Exception problem) {
        problem.printStackTrace(); // for the person at the keyboard; never sent to the client
        return answer(500, "internal", "Something broke inside the lane. Look at its console.");
    }

    private static ResponseEntity<Problem> answer(int status, String code, String sentence) {
        return ResponseEntity.status(status).body(new Problem(sentence, code));
    }
}
