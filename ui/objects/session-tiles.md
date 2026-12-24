The terminal sessions that have not ended, the dashboard's tiles: each
with what it runs and where (on this computer, in a Linux machine, on
another dry); then, when some ended, one tile that counts them and opens
the server page, where each is started again or taken away. Each is a tile (`ui/components/thing-tile.md`): `name` is the thing's
name, `says` one line on how it stands, `state` one of the five words of
`running` where the thing runs, `meter` a number from 0 to 100 where it has
a measure, `open` any words while it is the one shown, and `to` what a
press opens, as the tool `go-to` takes it.

## data
- name: text
- says: text, optional
- icon: text, optional
- state: text, optional
- meter: text, optional
- open: text, optional
- to: text

## source
- app
