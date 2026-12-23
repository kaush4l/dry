package dry.lane.domain;

/** How many tokens one answer took, as the model server counted them. */
public record Used(long read, long wrote) {
    public static final Used NONE = new Used(0, 0);

    public Used plus(Used other) { return new Used(read + other.read, wrote + other.wrote); }
}
