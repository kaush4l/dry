One project: its name, what it is, and what it uses.

## layout
- card: {title}
  - label: {about}
  - row
    - tag.quiet.small: {uses}
  - row
    - dialog: Edit
      - form
    - dialog: Remove
      - label: {title}
      - button.danger: Remove
        - call: remove
