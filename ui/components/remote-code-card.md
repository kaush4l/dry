The code open for a remote control: its QR picture for the phone's camera,
the code, until when it works and what the phone that scans it may do,
whom that phone replaces, and what its browser will say the first time.
One button opens a code whose link names the Mac's address instead of its
name, for a phone that does not find the name; the other closes the code.

## layout
- card: {remote-code-card.title}
  - qr: {link}
  - label.figure: {code}
  - label: {waiting}
  - label: {replaces}
  - label: {certificate}
  - row
    - button.quiet.small: {by-address}
      - call: pair-device
        - open: yes
        - as: {opened-as}
        - by: address
    - button.quiet.small: {remote-code-card.close}
      - call: pair-device
        - open: no
