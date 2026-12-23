One tab in a pane's strip: a mark for how its thing stands, its name, cut
where the strip is too narrow, and a small button that closes it. The tab
its pane shows is marked as a picked page is. A press on its name shows
it, and gives its pane the focus.

## layout
- action-line: {name}
  - state: {state}
  - picked: {shown}
  - call: show-tab
    - to: {id}
- button.quiet.small: ×
  - call: close-tab
    - tab: {id}
