The two buttons that ask something of the server this app is paired with:
its sessions, and a new shell on it. They are not there where this app
cannot connect.

## layout
- row
  - button.quiet.small: {ask}
    - call: far-sessions
  - button.quiet.small: {shell}
    - call: start-session
      - kind: shell
      - mode: connect
