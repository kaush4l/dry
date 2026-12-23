One engine's page: where the work with it is done. On top, the engine
this page shows, by its name and what it is for, and a tile for every
engine there is: a press on another shows that one here instead. Then the
box that starts a run of it with its first words, in one press; then its
runs, newest first, a tile each, the open one marked; then the open run
itself: what was said and done in it, oldest first, and what it changed.
The right column is the open run's: its question when it asks one, its
panel with the box for what to tell it next and the phase of its work,
the artifacts it keeps in front of itself, the model it asks, and a box
to start a run in a folder of your own.

Nothing here names an engine. Which one is shown is a preference
(`set-preferences` with `engine`), and it follows the run that is opened,
so the page shows one engine and its runs together. Another engine the
app is given shows as one more tile. How everything stands, of every
engine at once, is on the dashboard; models are kept on the models page
(Settings, then Models).

## content
- page-title
- engine-heading: home-engine
- grid
  - thing-tile: engine-tiles
- notice-card: model-warning
- new-run-form: new-run
- label.heading: Its runs
  - about: Newest first; a press opens one here
- grid
  - thing-tile: engine-runs
    - empty: No run yet
      - about: Type its first words above.
- turn-line: turns
- label.heading: What it changed
  - about: With its own tools. Files changed by commands it ran in the terminal are not listed.
- changed-file: changed
  - empty: Nothing was changed yet

## right
- question-card: question
- instance-panel: instance
  - empty: No run is open
    - about: Start one with its first words, or press one of its runs.
- label.heading: Its artifacts
  - about: Texts it keeps in front of itself, such as its plan. Its model is shown each of them at every step, as it is then.
- artifact-card: artifacts
  - empty: No artifact yet
- model-choice: asked-model
- starting-line: starting
- new-instance-card: new-instance
- start-button: starting
