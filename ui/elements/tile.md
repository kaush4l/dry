One thing as a tile, to be read at a glance among others of its size: a
small mark for how it stands, its name under the mark, and under the name
one line of quieter words, each cut to one line where it is too long.
Pressed, with the pointer or the keyboard, it does one thing: opens what it
names.

`state` is how the thing stands, one of the five words a `status-line`
takes, with the same mark: `needs-you`, `working` and `failed` (a full dot,
and the tile is tinted with that state's colour, so one that is active
reads apart from the rest), `waiting` (a ring), `ended` (a ring, and its
words quieter). With no state there is no mark: the tile is a thing that
does not run. `meter` holds a number from 0 to 100 while the thing has a
measure (memory in use, of the most it may use), drawn as a small bar at
the tile's foot. `open` holds any words while it is the one shown, which
marks the tile as a picked page is marked.

As a figure, its name is a number to read from across the room, with no
mark: the words under it say what it counts.

## data
- name: text
- about: text, optional
- state: text, optional
- meter: text, optional
- open: text, optional
- call: tool

## looks
- thing
- figure
