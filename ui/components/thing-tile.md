One thing as a tile, the same for every kind of thing the dashboard and
the home page show: a run, a session, a Linux machine, a device, a model,
an engine. Change this file and every tile changes. Its mark and tint say
how the thing stands, its name and one line under it say the rest, and a
press opens it (`go-to`, with what the record says it leads to).

## layout
- tile: {name}
  - about: {says}
  - icon: {icon}
  - state: {state}
  - meter: {meter}
  - open: {open}
  - call: go-to
    - to: {to}
