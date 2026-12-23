package dry.lane.domain;

import java.util.List;

/** What the model has written so far, while it is still writing. */
public record Growing(String words, String thought, List<String> calls) {}
