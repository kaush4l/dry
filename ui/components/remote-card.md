This Mac's remote control: a phone that scanned a QR picture. Two buttons
open a code for one, each with what it lets the phone do: see only, or
type as the person. While a code is open they are gone, and
`remote-code-card` shows the code; the phone paired is `remote-phone-card`.

## layout
- card: {remote-card.title}
  - label: {about}
  - label: {watch-about}
  - label: {control-about}
  - row
    - button.small: {watch}
      - call: pair-device
        - open: yes
        - as: watch
    - button.primary.small: {control}
      - call: pair-device
        - open: yes
        - as: control
  - label: {listens}
