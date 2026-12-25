The super agent's page (docs/super-agent.md): one box to say what you want
done (while it is empty, with a few things to say under it), and below a map of what became of all
that was said there. On top of the map is the super agent, with one counted sentence and what only you can
answer; a line goes from it to each task, which says who works on it, in the order it passes, and how
it stands; under that is what is done. A press on a task opens it beside the map: in short, or in
its details, with a box of its own for what you have to say to it. On a phone it stands in the
place of the map.

The box and its button stand above all that grows, so they stay where they are while
the work goes on. The sentences are values of the one record `loops-said`, so that
they are in the app's language.

## content
- beside
  - pane: trail
    - loop-trail: loop-opened
  - pane: page
    - page-title.hero: {quests.hero}
    - model-chip
    - add-model
    - quest-box
    - loops-note: loops-said
    - map
      - super-tile: loops-said
      - loop-tile: loops-going
    - quests-empty: loops-said
    - loops-heading: loops-said
    - loop-done: loops-done
    - quests-more: loops-said
  - pane: head
    - loop-head: loop-opened
    - row
      - loop-pick: loop-tries
    - row
      - loop-pick: loop-who
      - loop-pick: loop-sides
    - row
      - loop-tab: loop-tabs
  - pane: body
    - quest-question: loop-asks
    - loop-line: loop-lines
  - pane: foot
    - loop-say: loop-opened
