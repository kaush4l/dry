The frame every page sits in: how tall its rows are, how wide its columns,
how far the person may drag them, and whether a column floats over the
content. Sizes are px. Pages say only what goes in each region; this file
says how the regions behave, for every page at once.

What a region `shows` is the app's own, on every page, before what the
page puts there: `pages` is the list of pages (the dashboard first,
settings last, and those a person saved before it; home, an instance and
the workspace open from a tile, a chord or the palette), `themes` and `variations`
pick the look, and `running` is everything that runs (the object `running`),
a line each as `ui/components/running-line.md` lays one out, the ones that
need the person first, under a heading that counts them; a press on a line
opens it where it is worked on. Its heading is the app's own state in a word or two, and is there on every
page also while nothing runs: that no model is set, that it is ready, that it is at work, or how many need the person. `palette` is the
small button that opens the command palette (the element `palette`), which
lists what the app can do with one press, over the page. In a column folded
into the content, `pages` is a row of tabs and `running` a row of marks
with names: only of what has not ended, then one that counts the ended
and opens the server page.

A narrow window needs no rule of its own: these numbers decide. The content
keeps its `min`. When it cannot, the right column narrows towards its `min`,
then the left column does; when even that is short, the right column folds
into the content (after it), then the left column (before it). Inside, each
element fills the width it is given, and a row wraps what does not fit. A
row's `height` is its least: when what it holds wraps, it grows, and the
columns take what is left.

A column the person dragged keeps that width in every theme, within that
theme's bounds, and at the next start (`state/window.md`, beside where the
window is); a double click on its edge gives the width here back. The panes
inside a page are in `ui/panes.md`.

## header
- height: 44
- shows: palette, themes, variations

## left
- width: 240
- shows: pages, running
- min: 160
- max: 420
- resizable: yes

## content
- min: 320

## right
- width: 280
- min: 240
- max: 480
- resizable: yes

## footer
- height: 44
