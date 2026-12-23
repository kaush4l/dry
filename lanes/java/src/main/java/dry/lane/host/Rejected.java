package dry.lane.host;

/** A request the instance cannot take: carries the HTTP status and the code of the Problem it becomes. */
public class Rejected extends RuntimeException {
    public final int status;
    public final String code;

    public Rejected(int status, String code, String sentence) {
        super(sentence);
        this.status = status;
        this.code = code;
    }

    public static Rejected notNow(String sentence) { return new Rejected(409, "not_now", sentence); }

    public static Rejected badRequest(String sentence) { return new Rejected(400, "bad_request", sentence); }

    public static Rejected notFound(String sentence) { return new Rejected(404, "not_found", sentence); }
}
