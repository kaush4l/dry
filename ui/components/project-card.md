One project: its name, what it is, and what it uses.

## layout
- card: {title}
  - label: {about}
  - row
    - tag.quiet.small: {uses}
  - row
    - dialog: {project-card.edit}
      - form
        - field: {project-card.title}
        - field: {project-card.about}
        - field: {project-card.uses}
    - dialog: {project-card.remove}
      - label: {title}
      - button.danger: {project-card.remove}
        - call: remove
