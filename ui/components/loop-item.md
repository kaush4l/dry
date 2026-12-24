One item of the loop that is open, beside its sign in the flow: who has it,
when it is done, how it was seen or what was found wrong, the last call while
somebody works on it, all that is kept of it, and, of one that is made, a box to
send it back with the reason.

## layout
- flow.large: {sign}
  - on: {on}
  - card.tile
    - label.heading: {title}
      - about: {who}
    - label.quiet: {done-when}
    - label.quiet: {helper}
    - label.quiet: {rounds}
    - flow.small: {bars}
    - label: {seen}
    - label.line: {last}
    - card.noted
      - flow.large: {off}
        - label: {off-why}
        - label.quiet: {off-did}
    - collapsible: {all-title}
      - label.code: {all}
    - collapsible: {send-back}
      - quest-box: {send-back-say}
        - quest: {quest}
        - item: {item}
        - button: {send-back}
