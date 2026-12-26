The page the app opens on: how everything stands, to be read at a glance,
as the dashboard of a house is. Nothing is typed here; a press on a tile
opens the thing it names, where the work is done.

It is two columns (`columns`). The narrow one is read first, and is on the
left in a wide window and on top in a narrow one: the time and the day,
three figures (how many things need you, how many run, the memory the
Linux machines use), then a tile for each thing that needs you, then what
the person's own tools say (`own-tools`). The wide
one is a section for each kind of thing: a heading with its count on the
same line, then a grid of tiles, all of one size, as many in a line as
fit. Every tile is the one component `thing-tile`, so all of them are
restyled in `ui/components/thing-tile.md`. The runs come first there, as
cards (`build-card`): how each stands and what it took, so that one task
given to two models can be compared.

To change the dashboard, change this file (`save` with the kind `page` and
the name `dashboard`; `remove` puts it back as shipped). A section is
three lines: its heading, `- grid`, and the tiles of one object inside,
with what to say when there are none. Move the three lines to move the
section, take them away to remove it, write three more to add one: every
object of tiles has the same values (`run-tiles`, `session-tiles`,
`machine-tiles`, `device-tiles`, `model-tiles`, `engine-tiles`,
`failure-tiles`, `app-tiles`, `waiting`, `engine-runs`).

## content
- columns
  - column: narrow
    - clock
    - grid
      - stat-tile: summary
    - label.heading: {dashboard.needs-you}
    - grid
      - thing-tile: waiting
        - empty: {dashboard.nothing-needs-you}
    - waiting-card: notices
    - own-tool-card: own-tools
  - column: wide
    - label.heading: {dashboard.runs}
      - about: {dashboard.about-runs}
    - build-card: builds
      - empty: {dashboard.no-runs}
        - about: {dashboard.start-run}
    - sessions-heading: counts
    - grid
      - thing-tile: session-tiles
        - empty: {dashboard.no-sessions}
          - button.small: {dashboard.open-server}
            - call: set-preferences
              - page: server
    - label.heading: {dashboard.this-app}
    - grid
      - thing-tile: app-tiles
    - label.heading: {dashboard.projects}
      - about: {dashboard.about-projects}
    - grid
      - project-card: projects
        - empty: {dashboard.no-projects}
          - about: {dashboard.add-below}
    - dialog: {dashboard.add-project}
      - form: projects
        - field: {project-card.title}
        - field: {project-card.about}
        - field: {project-card.uses}
        - button: {dashboard.add}
