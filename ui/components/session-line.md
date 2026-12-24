One session in a list (the server page lists them all):
what it runs and where, how it stands, where its
program runs and (in a browser page) what its Linux machine uses, and the
buttons that open it, stop it, and remove it (behind a dialog that asks
first, since removing one that runs ends its program).

## layout
- card: {name}
  - label: {state}
    - about: {about}
  - row
    - tag.quiet.small: {mode}
  - label: {uses}
  - row
    - button.quiet.small: {open}
      - call: set-preferences
        - page: server
        - session: {id}
    - button.quiet.small: {stop}
      - call: stop-session
        - id: {id}
  - dialog: {session-line.ask-remove}
    - row
      - button.danger.small: {session-line.remove}
        - call: remove-session
          - id: {id}
