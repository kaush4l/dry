The app itself, the dashboard's tiles: the theme it wears and in which
variation, its font, the pet beside it, and what its state is kept in (a
database, or files) with how much that is. A press opens the settings, or
the state page for what is kept. Each is a tile (`ui/components/thing-tile.md`): `name` is the thing's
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
