One Linux machine a browser page runs: whose it is, the memory it uses,
and the button that stops it. Stopping a session's stops the session; an
instance's is made again by its next command.

## layout
- card: {belongs}
  - label: {memory}
  - row
    - button.quiet.small: Stop
      - call: stop-kernel
        - id: {id}
