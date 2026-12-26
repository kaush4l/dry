The head of what is open beside the map: its name, how much it took in one line, which a
press opens, and what can be done with all of it. Over one who works stands the mission that it is a part of.

## layout
- row
  - button.quiet.small: {parent}
    - call: open-quest
      - quest: {quest}
- row
  - label.name: {name}
  - button.quiet.small: {stop}
    - call: stop-mission
      - mission: {quest}
  - button.quiet.small: {go-on}
    - call: go-on-with-mission
      - mission: {quest}
  - button.quiet.small: {close}
    - call: open-quest
- pick.line: {took}
  - open: {took-open}
  - call: open-quest
    - quest: {quest}
    - item: {item}
    - page: {took-page}
