One pane as a small mark, in the row that switches panes where the
window is too narrow or too low to show them side by side: its number,
and the mark of the thing it shows. The pane with the focus, which is
the one shown, is marked as a picked page is. A press gives that pane
the focus, and so shows it.

## layout
- status-line: {pane-mark.name}
  - state: {state}
  - open: {focused}
  - call: focus-pane
    - to: {id}
