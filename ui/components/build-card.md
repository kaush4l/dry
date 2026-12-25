One run in numbers: what it was asked, how it stands, and what it took. A
press on its name opens the run.

## layout
- card
  - status-line.heading: {name}
    - about: {asked}
    - state: {state}
    - call: go-to
      - to: {to}
  - label.quiet: {doing}
  - description-list
    - entry: {build-card.model}
      - label: {model}
    - entry: {build-card.time}
      - label: {time}
    - entry: {build-card.answers}
      - label: {answers}
    - entry: {build-card.calls}
      - label: {calls}
    - entry: {build-card.failed}
      - label: {failed}
    - entry: {build-card.read}
      - label: {read}
    - entry: {build-card.wrote}
      - label: {wrote}
