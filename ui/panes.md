The panes inside a page: how large each opens, how small and how large the
person may make it, and what it leaves to the pane beside it. The frame's
own columns are in `ui/layout.md`; this file is for every other pane whose
edge can be dragged.

A pane says `width` when it stands beside another, and `height` when it
stands over or under one. The size is px, or a share of the room it is in
(`40%`), so a wide window gives it more. `min` and `max` are px. `leaves`
is the least px that stay for what is beside it, tabs included. A pane
that `folds` can be put away with a button and brought back.

A narrow window needs no rule of its own, as in the frame: these numbers
decide. Of the panes of one screen, the one written last here narrows
first, towards its `min`. Where even that is too wide the page shows less
at once: the chat goes from three columns to two, then to one with tabs.

Dragged, a pane keeps its size in every theme and at the next start
(`state/window.md`); a double click on its edge gives the size here back.
The tool `set-preferences` does the same with `panes`.

## chat-talk
- width: 44%
- min: 320
- max: 1400
- leaves: 360

## chat-files
- width: 190
- min: 140
- max: 560
- leaves: 360
- folds: yes

## chat-terminal
- height: 30%
- min: 100
- max: 1200
- leaves: 180
- folds: yes

## chat-beside
- width: 45%
- min: 300
- max: 1400
- leaves: 300

## chat-pinned
- height: 260
- min: 80
- max: 900
- leaves: 260

## agents-list
- width: 220
- min: 150
- max: 480
- leaves: 340

## columns-narrow
- width: 312
- min: 220
- max: 640
- leaves: 380

## quests-beside
- width: 420
- min: 340
- max: 900
- leaves: 440
