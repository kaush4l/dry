package dry.lane.domain;

import java.util.List;

/** One instance in a list. {@code version} grows by one whenever this or the run changes. */
public record Summary(String id, String name, String engine, Mode mode, Pace pace, Doing doing, String last,
                      Call asks, int turns, List<String> lacks, Used used, Integer full, String phase,
                      int held, int version) {}
