One paired device: its name, when it paired and was last seen, and the
button that removes it, behind a dialog that asks first.

## layout
- card: {name}
  - label: {paired}
  - dialog: Remove {name}?
    - row
      - button.danger.small: Remove
        - call: forget-device
          - id: {id}
