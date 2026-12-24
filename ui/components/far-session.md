One session that runs on the server this app is paired with, and the
button that attaches to it: it then shows among this app's own sessions,
and is typed into from here, as by a remote control.

## layout
- row
  - label: {name}
    - about: {about}
  - button.quiet.small: {far-session.attach}
    - call: attach-session
      - id: {id}
