package dry.lane.domain;

/** One instance opened: its summary, its whole run and what is being written now. */
public record Shown(Summary instance, Run run, Growing growing) {}
