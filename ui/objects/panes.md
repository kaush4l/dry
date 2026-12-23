The panes of the workspace, in reading order: down the tree of splits,
each split's parts first to last. Its id is its number, counted from 1,
which is what `focus-pane` and `move-tab` take. `name` is that number,
`tabs` how many tabs it has, and `shows` the name of the one it shows
(nothing in an empty pane). `state` is how the thing it shows stands, one
of the five words of `running`; `waiting` for an empty pane, an artifact
or a page. `focused` holds any words while it is the pane with the focus,
and nothing otherwise. There is always one pane at least.

## data
- name: text
- tabs: text
- shows: text, optional
- state: text
- focused: text, optional

## source
- app
