A device being paired: the code and the link, the link's picture for a
phone's camera, and the words both screens must show. A button closes it;
with no code open, another makes a new one.

## layout
- card: Pair a device
  - label.figure: {code}
  - label: {about}
  - qr: {link}
  - label: {check}
  - row
    - button.primary.small: {again}
      - call: pair-device
        - open: yes
    - button.quiet.small: Close
      - call: pair-device
        - open: no
