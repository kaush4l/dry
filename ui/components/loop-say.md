The foot of what is open: its own box, who hears what is said there, and what can be
done with all of the task. What is said here is said to all who work on it, while it goes
on and after its end; of a part that is done it sends that back. The box at the top of
the page always gives a new task.

## layout
- quest-box: {say}
  - quest: {quest}
  - item: {back}
  - button: {tell}
- row
  - label.quiet: {hear}
  - button.quiet.small: {stop}
    - call: stop-quest
      - quest: {quest}
  - button.quiet.small: {go-on}
    - call: go-on-with-quest
      - quest: {quest}
  - button.quiet.small: {forget}
    - call: forget-quest
      - quest: {quest}
