This app as a server, and the devices paired with it, the dashboard's
tiles: first the server itself (whether it listens, and at which address),
then each paired device with when it paired and was last seen. A press
opens the pairing page, where each is changed. (The phone that steers this
app as a remote control gets its tile here once the server says which
device that is: `board.rs`, `devices`.) Each is a tile (`ui/components/thing-tile.md`): `name` is the thing's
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
