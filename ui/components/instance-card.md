One instance: its name, what it is doing now, and the last thing that
happened in it.

## layout
- card: {name}
  - label: {doing}
    - about: {last}
  - row
    - button.quiet.small: Open
      - call: set-preferences
        - page: instance
        - instance: {id}
