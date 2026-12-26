One that is not on the map, in one line: its name, and how it stands. A press shows it
there. What it made is started and ended beside it.

## layout
- row
  - pick.line: {line}
    - sign: {sign}
    - about: {foot}
    - open: {open}
    - call: open-quest
      - quest: {quest}
  - button.quiet.small: {run}
    - call: run-made
      - mission: {quest}
  - button.quiet.small: {end}
    - call: run-made
      - mission: {quest}
      - open: off
