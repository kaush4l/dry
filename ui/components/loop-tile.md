A place on the map: a task, one of its parts, or where its parts come together. Its
name, who works on it in the order it passes, what sent it back, what is to be seen of the
work, and how it stands at this moment; where a model says nothing for long, a way to stop it. Where there are many, only the signs of its steps, in one line.

## layout
- place: {spoken}
  - key: {key}
  - within: {within}
  - joins: {joins}
  - state: {state}
  - open: {open}
  - call: open-quest
    - quest: {quest}
    - item: {item}
  - label.name: {name}
  - flow.down: {steps}
  - flow: {signs}
  - label: {why}
  - label.moment: {says}
  - row
    - button.quiet.small: {stop}
      - call: stop-quest
        - quest: {quest}
  - label.moment: {foot}
    - state: {state}
