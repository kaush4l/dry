package dry.lane.model;

import dry.lane.domain.Api;

/**
 * The model could not be asked or did not finish; the message is the sentence a person reads. Every sentence
 * of section 16 is written here, once, so a failure can be found by its words.
 */
public class ModelFailed extends Exception {
    public ModelFailed(String sentence) {
        super(sentence);
    }

    public static ModelFailed answered(int status, String body) {
        return new ModelFailed("The model server answered " + status + ": " + firstCharacters(body.trim(), 400));
    }

    public static ModelFailed notReached(String detail) { return new ModelFailed("The model's server could not be reached. " + detail); }

    public static ModelFailed notJson() { return new ModelFailed("The model's server sent something that is not JSON."); }

    public static ModelFailed stoppedInTheMiddle(String why) { return new ModelFailed("The model server stopped in the middle of its answer: " + why); }

    public static ModelFailed unfinished() { return new ModelFailed("The model's answer ended before it was finished."); }

    public static ModelFailed cutOff(Api api) {
        return new ModelFailed("The model's answer was cut off: it passed the endpoint's answer limit. Raise " + api.limitKeysText() + " in the endpoint's file.");
    }

    public static ModelFailed tooMuch(String address) {
        return new ModelFailed("The model server at " + address + " sent more than 64 MB without ending its reply, so the call was cut off.");
    }

    public static ModelFailed keyNotSet(String name) { return new ModelFailed("The model's key is read from the environment variable " + name + ", which is not set."); }

    public static ModelFailed keyNotSent(String address) { return new ModelFailed(address + ": a key is only sent over https://, or to this machine."); }

    public static ModelFailed keyRepeated() { return new ModelFailed("The model server's answer repeats the key, so it was not kept."); }

    /** {@code how} is `exit 3` or `a signal`; {@code errors} is what the program wrote as errors. */
    public static ModelFailed ended(String command, String how, String errors) {
        return new ModelFailed("`" + command + "` ended with " + how + ": " + (errors.isBlank() ? "it wrote no reason." : firstCharacters(errors.trim(), 600)));
    }

    public static ModelFailed couldNotStart(String command, String why) { return new ModelFailed("`" + command + "` could not be started: " + why + "."); }

    public static ModelFailed stopped(String command) { return new ModelFailed("`" + command + "` was stopped."); }

    /** The first characters of a text, counted as people count them (a letter outside the basic plane is one). */
    private static String firstCharacters(String text, int most) {
        return text.codePointCount(0, text.length()) <= most ? text : text.substring(0, text.offsetByCodePoints(0, most));
    }
}
