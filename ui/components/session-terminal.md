The open session: its name and how it stands, its terminal, which takes
the keyboard when pressed and the height its column has left, and under
it the line that says how it stands, with the button that stops its
program and the one that takes the session away (behind a dialog that
asks first, since taking away one that runs ends its program).

## layout
- label.heading: {name}
  - about: {about}
- terminal.fill: {id}
- row
  - label: {state}
  - button.danger.small: {stop}
    - call: stop-session
      - id: {id}
  - dialog: {session-line.ask-remove}
    - row
      - button.danger.small: {session-line.remove}
        - call: remove-session
          - id: {id}
