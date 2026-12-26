One instance at work: its run from the first word to the last, what it
waits for, what it keeps in front of itself, and what to tell it next. An
instance is worked with on the home page, among its engine's runs; this
page shows one alone, and the workspace's tabs and older links lead here.

## content
- page-title
- newest-picture-card: newest-picture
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
  - empty: {instance.none-open}
    - about: {instance.open-one}
- label.heading: {home.artifacts}
  - about: {home.about-artifacts}
- artifact-card: artifacts
  - empty: {home.no-artifact}
- model-choice: asked-model
- button.quiet: {instance.back}
  - call: set-preferences
    - page: home
