This app as a server: whether it is on and where it is reached, the buttons
that turn it on or off and pair a device, and, while it is on, whether
paired devices may start instances and answer their questions, and what
they may do with the sessions here: see them, type into them, open them.

## layout
- card: {server-card.title}
  - label: {state}
  - row
    - button.primary.small: {start}
      - call: serve
        - on: yes
    - button.quiet.small: {stop}
      - call: serve
        - on: no
    - button.small: {pair}
      - call: pair-device
        - open: yes
  - label: {starting}
  - row
    - button.quiet.small: {allow}
      - call: allow-starting
        - answer: yes
    - button.quiet.small: {forbid}
      - call: allow-starting
        - answer: no
  - label: {answering}
  - row
    - button.quiet.small: {answer-yes}
      - call: allow-answering
        - answer: yes
    - button.quiet.small: {answer-no}
      - call: allow-answering
        - answer: no
  - label: {seeing}
  - row
    - button.quiet.small: {see-yes}
      - call: allow-seeing-sessions
        - answer: yes
    - button.quiet.small: {see-no}
      - call: allow-seeing-sessions
        - answer: no
  - label: {typing}
  - row
    - button.quiet.small: {type-yes}
      - call: allow-typing
        - answer: yes
    - button.quiet.small: {type-no}
      - call: allow-typing
        - answer: no
  - label: {opening}
  - row
    - button.quiet.small: {open-yes}
      - call: allow-opening-sessions
        - answer: yes
    - button.quiet.small: {open-no}
      - call: allow-opening-sessions
        - answer: no
