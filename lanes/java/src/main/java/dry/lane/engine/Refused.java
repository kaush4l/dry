package dry.lane.engine;

/** Why something heard cannot be heard now. The run is unchanged; the sentence is shown to the person. */
public class Refused extends RuntimeException {
    public Refused(String sentence) {
        super(sentence);
    }
}
