What is open on the page Every part, the way back, and a change of it that
waits, with its two buttons.

## layout
- row
  - button.quiet.small: {back}
    - call: open-part
      - kind: {back-kind}
- label: {note}
- label.heading: {title}
  - about: {about}
- label: {said}
- alert.warning: {warning}
- card: {waits}
  - label.code: {changes}
  - row
    - button.primary.small: {keep}
      - call: confirm-ui
        - kind: {kind}
        - name: {name}
        - change: {change}
    - button.quiet.small: {drop}
      - call: discard-ui
        - kind: {kind}
        - name: {name}
        - change: {change}
- label.code: {shown}
