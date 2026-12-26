The instance open on its page: what it is doing, the phase of its work
when its engine has phases, where its files are, a box for what to tell it
next, and the buttons that stop it or try again.

## layout
- card: {name}
  - label: {doing}
    - about: {folder}
  - label: {phase}
  - label: {asks}
  - label: {used}
  - form
    - field: {instance-panel.message}
    - button: {instance-panel.send}
  - row
    - button.danger.small: {stop}
      - call: stop-instance
        - id: {id}
    - button.quiet.small: {retry}
      - call: retry-instance
        - id: {id}
    - button.quiet.small: {shorten}
      - call: shorten-instance
        - id: {id}
    - button.quiet.small: {terminal}
      - call: open-in-terminal
        - id: {id}
