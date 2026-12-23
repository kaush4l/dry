Every tab of the workspace's panes, in reading order: a pane's tabs first
to last, pane after pane. Its id is what the tab shows, written as the
tools take it: `session:shell-1`, `instance:helper-1`,
`artifact:helper-1/plan`, `page:settings/keys`. `name` is what the strip
says: the session's or the instance's name, the artifact's name with its
instance's, the page's title. `kind` is one of `session`, `instance`,
`artifact`, `page`, and `thing` the id of that thing alone. `pane` is the
number of its pane, counted from 1.

`state` is how a session or an instance stands, one of the five words of
`running` (`needs-you`, `working`, `waiting`, `failed`, `ended`), so a tab
has the mark its line in the list of what runs has; an artifact and a
page have none. `shown` holds any words while it is the tab its pane
shows, and `focused` while its pane is the one with the focus; each holds
nothing otherwise.

## data
- name: text
- kind: text
- thing: text
- pane: text
- state: text, optional
- shown: text, optional
- focused: text, optional

## source
- app
