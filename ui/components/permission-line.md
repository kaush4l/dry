One ability of the app: its name, how it stands, who decides and what does it,
and at the other end its state. A button is there only where pressing it
does something: the system is made to ask, or its settings are opened.

## layout
- tag.quiet: {group}
- setting: {name}
  - about: {about} {source}
  - tag.success.small: {ready}
  - tag.primary.small: {will-ask}
  - tag.warning.small: {refused}
  - tag.quiet.small: {not-here}
- button.small: {ask}
  - call: permission
    - what: {id}
    - act: ask
- button.quiet.small: {settings}
  - call: permission
    - what: {id}
    - act: settings
