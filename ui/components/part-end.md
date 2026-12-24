What else can be done with the thing that is open: copy it, put it back as it
ships, or delete it, asked about first; or who uses it, while it cannot go.

## layout
- row
  - label: {copy}
  - clipboard: {text}
  - dialog: {remove}
    - label: {remove-about}
    - label: {remove-then}
    - button.danger: {remove}
      - call: remove
        - kind: {kind}
        - name: {name}
  - button.quiet: {take-away}
    - call: remove
      - kind: {kind}
      - name: {name}
- alert.info: {used-by}
  - title: {used}
