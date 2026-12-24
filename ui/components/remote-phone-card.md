The phone that is this Mac's remote control: its name, what it may do, the
button that changes that (to watch only, or to remote control), and the
button that revokes it, behind a dialog that asks first.

## layout
- card: {name}
  - label: {may}
  - row
    - button.quiet.small: {to-watch}
      - call: grant-device
        - id: {id}
        - grant: watch
    - button.quiet.small: {to-control}
      - call: grant-device
        - id: {id}
        - grant: control
  - dialog: {remote-phone-card.ask-revoke}
    - row
      - button.danger.small: {remote-phone-card.revoke}
        - call: forget-device
          - id: {id}
