One engine's page: where the work with it is done. On top, what the open
run drew last, while it draws. Then the engine this page shows, by its
name and what it is for: the helper, until another is picked. Then the
box that starts a run of it with its first words, in one press, which is
all a person needs to say. What need not be chosen stands behind one
"more": a tile for every engine there is, where a press on another shows
that one here instead, and the box that starts a run in a folder of your
own. Then its runs, newest first, a tile each, the open one marked; then
the open run itself: what was said and done in it, oldest first, and
what it changed. The right column is the open run's: its question when
it asks one, its panel with the box for what to tell it next and the
phase of its work, the artifacts it keeps in front of itself, and the
model it asks.

Nothing here names an engine. Which one is shown is a preference
(`set-preferences` with `engine`), and it follows the run that is opened,
so the page shows one engine and its runs together. Another engine the
app is given shows as one more tile. How everything stands, of every
engine at once, is on the dashboard; models are kept on the page Models.

## content
- page-title: {home.about}
- engine-heading: home-engine
- add-model
- new-run-form: new-run
- own-run-form: own-run
- collapsible: {home.more}
  - grid
    - thing-tile: engine-tiles
  - new-instance-card: new-instance
  - start-button: starting
- label.heading: {home.its-runs}
  - about: {home.about-runs}
- grid
  - thing-tile: engine-runs
    - empty: {home.no-run}
      - about: {home.type-above}
- grid
  - earlier-picture: earlier-pictures
- turn-line: turns
- label.heading: {home.changed}
  - about: {home.about-changed}
- changed-file: changed
  - empty: {home.nothing-changed}

## right
- question-card: question
- instance-panel: instance
  - empty: {home.none-open}
    - about: {home.open-one}
- label.heading: {home.artifacts}
  - about: {home.about-artifacts}
- artifact-card: artifacts
  - empty: {home.no-artifact}
- model-choice: asked-model
- starting-line: starting
