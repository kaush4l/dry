One thing that waits for the person, and why. A change that waits has two
buttons: one keeps it, the other drops it; one that takes something away says
so, on the button too. What only says something
(`notice-card`) has none.

## layout
- alert.warning: {about}
  - title: {title}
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
