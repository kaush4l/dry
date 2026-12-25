Everything the command palette lists, a line each, in the order it shows
them while nothing is typed: every page a person is shown the way to;
everything that runs (the object `running`, in its order), which a press
opens; a line to go to the next thing that needs the person; what the
workspace's panes can be told (split, close a tab, the next tab and pane,
move a tab, more room and less, only this pane); every kind of
session there is to start here, in each mode it can run in, and every
engine; the shown theme's variations and every theme; what the open
instance and the open session can be told with one press (stop, try again,
shorten its run), while they can; and every binding of the keys file that
is none of those. Built from what the other objects hold, so nothing is
listed here that the app does not have.

`name` is what the line says, `kind` a few words on what it is (`page`,
`instance`, `session`, `task`, `workspace`, `start a session`, `theme`, `key`), `keys` the
chord bound to the same call in the keys file, as this machine's keyboard
has it, and `state` how a thing that runs stands (one of the five words of
`running`). `tool` is the tool a press calls, as the app calls it, and
`with` what it is called with, as JSON. No tool that needs words typed is
listed: a palette that then asks for a name, a folder and a text is a form.

## data
- name: text
- kind: text
- keys: text, optional
- state: text, optional
- tool: text
- with: text, optional

## source
- app
