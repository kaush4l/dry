# Pets

A pet is one Markdown file. The app ships those in `pets/<name>/pet.md`; one
you save goes to `state/pets/<name>/pet.md`. Pick one in Settings, under
Company. A file with a mistake is refused, and every mistake names its line.
How pets live, what they cost and how to draw one: [../pets.md](../pets.md).

## Share one

Pets go from person to person as themes do:

1. `read` with `{ "address": "pet/journey", "with_files": "yes" }` gives one JSON value.
2. Change its `name`, and whatever you like in its `text`.
3. `save` takes that value as it is. A new pet is there at once; a change
   to one already saved waits for `confirm_ui`.

The same goes for pages, components, objects, themes and the rest
(`dry --call list` names every kind).

## The two kinds

**A body** lives behind the page. Every cat is the same body; its file makes
it a cat of its own, in how it looks and in what it does. Five ship:

| Pet | Looks | Ways |
|---|---|---|
| `cat` (Marmalade) | round orange tabby, blue collar | plays, tries every jump, loves a click |
| `midnight` | slim and black, tufted ears, narrow eyes | fastest, jumps highest, sleeps last |
| `cloud` | white and fluffy, sleepy eyes | gets up only when it must, loafs, soon asleep |
| `patch` | calico, folded ears, bobtail, scarf | huffs twice before it lets you |
| `domino` | tuxedo and bow | walks, washes often |

| In `## looks` | One of |
|---|---|
| `size` | 0.5 to 3; 1 is about 62 px tall |
| `coat` | `plain`, `tabby`, `patches`, `points`, `tuxedo` |
| `build` | `slim`, `round`, `fluffy` |
| `ears` | `up`, `folded`, `tufted` |
| `tail` | `long`, `plume`, `bob` |
| `eyes` | `round`, `sleepy`, `sharp` |
| `wears` | `nothing`, `collar`, `scarf`, `bow` |

| In `## behaviour` | Means |
|---|---|
| `body: cat` | which body; `cat` is the only one so far |
| `speed` | its top speed, px a second |
| `reach` | how high it jumps, px |
| `naps-after` | seconds alone before it sleeps |
| `stays-put` | how far away the pointer must be before it gets up, px |
| `when-clicked` | `purrs`, `huffs`, or `huffs-first` (twice, then it purrs) |
| `left-alone` | what it does by itself: `wash`, `yawn`, `stretch`, `loaf`, `look`, `sulk`; one named twice comes up twice as often |

In `## colours` it must say `fur`, `outline`, `far` (the far legs and the
tail) and `heart`. It may say `mark` and `spot` (its coat's marks), `pale`
(muzzle, chest, paws), `eye`, `pupil`, `light`, `nose` and `wear`; one left
out takes the colour of another.

Its face is not in the file: its pupils, lids, ears, mouth and cheeks follow
from what it is doing.

**Land that goes by** (`pets/journey/pet.md`) has a lane at the bottom:

| Section | Says |
|---|---|
| `place` | the lane's `height` and one `cell` in px; `ground`, the cells under the ground line |
| `times` | the parts of the day, each with the hour it starts |
| `colours` | every colour by name: `#RRGGBB`, or the theme's, `color-accent` |
| a time's name | the colours that differ then; they turn over 45 minutes |
| `pens` | a letter for each colour, to draw with |
| `layers` | what lies over what, the farthest first |
| `behaviour` | `rests-after` (seconds without the pointer) and what a `click` on a layer does |
| `drawings` | the pictures, a letter for each cell |

The lane has its own room: the page ends above it and never runs under it.
In a window too short to leave the page 240 px, the lane is not shown.

## Hooks

`## hooks` says what it does when something happens in the app, a line each:
`- item-done: hop`, `- error: ears-down for 4s`,
`- thinking: look-up, until answered`. `take: calm`, `playful` or `observer`
begins with a standard set, and `nothing` takes a line of it away. The
events, the poses and the rules: [../pets.md](../pets.md).

## Layers

| `is` | Draws | Says |
|---|---|---|
| `fill` | the sky, or the ground with `ground: yes` | `colours`, top to bottom |
| `ridge` | hills, or peaks with `sharp: yes` | `colour`, `edge`, `height: 3 to 13`, `long`, `speed` |
| `row` | things that go by: trees, clouds | `draws`, `every`, `up`, `even`, `speed` |
| `thing` | what stays: the sun, the train | `draws`, `across` (0 to 100), `up`, `puffs`, `every` |

`speed` is cells a second: far layers slow, near ones fast. `only: night`
shows a layer at that time alone. Where a hill or a tree stands is worked out
from how far along it is, so the land never ends and never repeats.

## Clicks

`- trees: birds` lets the drawing `birds` out of what was clicked.
`next-time` turns to the next part of the day, and `stop-or-go` stops it or
sets it off again.

## Drawings

`.` is clear. `*` is clear too, and is where puffs come out. Two or more
blocks under one name are the pictures of something that moves.
