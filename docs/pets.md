# How a pet lives, reacts, and is drawn

What a pet's file may say, key by key, is in [ui/pets.md](ui/pets.md). This
page is why it is built so, what it costs, and how to draw one that reads.

## How it lives

```text
pets/<name>/pet.md ─► Pet ─► Alive ◄─ sees: the pointer, the hour, its room
 (checked whole)              ▲  │
                              │  └─► a picture, and when the next one is due
the app ─► events ─► its hooks┘
```

`dry_core::pet` is a pure machine: no clock, no window. Given what it sees
and a time, it answers with rectangles and **when the next picture is due**.
The app paints that and sleeps until then. So a pet that does not move costs
nothing, and that is the rule everything here is built on.

## What it costs

Measured on 22 December on an M4 Max with other builds running, own code at
`opt-level` 2, the dashboard shown. *Before* is the app without the changes
of this page.

| Pictures | Before | Now |
|---|---|---|
| the cat's first minute alone | 2001 | 509 |
| asleep, or a land that stopped or rests | 0, or 1 a minute | the same |
| a minute of `thinking` | – | 71 |
| a minute of `waiting`, then each one after | – | 223, then about 100 |
| the land, going | 1435 | 1435 |

| Time | Before | Now |
|---|---|---|
| a cat's picture, on a Mac, whole app | 5.2 ms | 3.3 ms |
| a cat's picture in Chrome, the page's thread | 4.6 ms | 4.3 ms |
| the cat's first minute in Chrome | 4.7 s | 2.0 s |
| fifty seconds of an agent at work in Chrome | – | 1.8 s |
| ten seconds of the land, on a Mac and in Chrome | 0.5 s, 0.25 s | the same |

The counts are exact, from the pet itself on a 120 Hz screen. The times come
from short runs on a busy machine: take them as sizes, not as figures. The
graphics chip took about 0.6 ms a picture both times.

GPUI draws the whole window for every picture: a smaller rectangle cannot be
redrawn alone. What is spared is the work before that: the glass and the page
are kept from the last time, and only the pet is made again (`Stage` in
`view.rs`). So the cost is the count of pictures, and a pet must justify each:

- at rest, held in a pose, or asleep: none, but for a blink;
- a tail or a head moves: 30 a second. A run, a jump, a hop, hearts: 60;
- the land: 24, and none once it rests or stops;
- a covered window on a Mac: none (measured); a hidden page: none, since a
  browser gives it no frames.

While a column has more to read below its lower edge, words stand where the
pet walks: it is drawn faint there (`UNDER_WORDS` in `pet.rs`), and whole
again once the column is read to its end or needs no scrolling.

### In low power

One setting, *Low power* on the settings page (`saving` in the preferences):
off, on, or as the system says. In low power a pet moves in ten pictures a
second and does nothing of itself: it holds still, then sleeps. It still
answers the pointer, a click and every hook. A land stops after 15 seconds,
and only the pointer over its lane sets it off again. Springs are skipped, as
with reduced motion. The wallpapers are still pictures and cost nothing.

A computer and a phone tell the app when the system is in its own low power
mode. A browser tells the battery at most (Chrome does, Safari and Firefox do
not): there, *as the system says* is on battery with a fifth or less left.

What a pet asks for in its first minute, from the pet itself on a given clock
(a test holds these; the room is another than above, so are the counts):

| Pictures in a minute | Normal | Low power |
|---|---|---|
| cat, alone | 607 | 7 |
| cloud, domino, midnight, patch, alone | 114, 802, 755, 511 | 7, 3, 3, 7 |
| the land | 1441 | 188 |
| cat, `thinking` | 85 | 11 |
| cat, `waiting` | 266 | 62 |

Measured on 23 December on an M4 Max with other builds running, the
dashboard shown in 720 by 560. *Before* is without the changes of that day:
the cat's picture worked out a row at a time, not a sample at a time (the
pictures are the same), the pointer waiting for the next picture of a pet
that moves anyway, and the last picture painted again when the window is
drawn for another reason. Each figure is the middle of its runs, with the
least and the most where they lie far apart.

| On a Mac | No pet | Before | Now | Low power |
|---|---|---|---|---|
| cat, 57 s alone: processor | 0.01 s | 1.09 s | 0.60 s | 0.02 s |
| the land, 57 s going: processor | 0.01 s | 1.20 s | 0.96 s (0.91–1.21) | 0.14 s |
| cat, graphics chip, 57 s | 0.00 s | 0.23 s (0.11–0.24) | 0.24 s | 0.00 s |
| the land, graphics chip, 57 s | 0.00 s | 0.61 s (0.26–0.62) | 0.62 s (0.47–0.63) | 0.08 s |
| cat, 10 s of the pointer moving | 0.09 s | 1.54 s (1.19–1.70) | 0.89 s (0.61–0.98) | 0.21 s (0.14–0.45) |
| the land, 10 s of the pointer moving | 0.09 s | 0.64 s (0.42–0.79) | 0.30 s (0.26–0.61) | 0.18 s (0.14–0.19) |
| memory once still | 34 MB | 35 MB | 35 MB | 33 MB |

The first four rows and the last are from three runs each (two with no pet). Two are
left out, the cat's first *now* and first *low power*: their windows were
drawn 1742 and 305 times, where the others were 461 and 2, probably for a
real pointer over them. The two rows of the moving pointer are a second
series, up to five runs each, in which the pointer's moves were counted; the
most in low power and in the land's *now* are runs a real pointer came into.
Three runs of that series ended before their time, for a reason not known.

**How soon it answers.** A pet at rest takes the pointer in at once. One on
the move does so at its next picture, so its answer comes later than it did,
in low power by up to a tenth of a second. That is the price of fewer
pictures. A click and an event never wait. From the pointer's move to the
pet's own picture of it:

| Middle, and 95 of 100 within | Before | Now | Low power |
|---|---|---|---|
| cat, on a Mac | 6 ms, 8 ms | 5 ms, 17 ms | 39 ms, 93 ms |
| the land, on a Mac | 6 ms, 8 ms | 21 ms, 50 ms | 40 ms, 95 ms |
| cat, in Chrome | 9 ms, 13 ms | 10 ms, 18 ms | 61 ms, 98 ms |
| the land, in Chrome | 7 ms, 8 ms | 22 ms, 45 ms | 52 ms, 92 ms |

The page itself does not wait for the pet. From a change of the page to its
picture, on a Mac: 4.8 ms with no pet; with the cat 6.6 ms before, 5.8 now,
5.7 in low power; with the land 7.3, 6.9 and 5.9. For the land, *now* was the
slower one in an earlier series (8.2 against 6.6 ms), so no gain is claimed.

| In Chrome | No pet | Before | Now | Low power |
|---|---|---|---|---|
| cat, 47 s alone: script | 0.01 s | 1.11 s | 0.68 s | 0.01 s |
| cat, 10 s of the pointer moving | 0.09 s | 1.32 s | 0.96 s | 0.23 s |
| the land, 47 s going: script | 0.01 s | 0.85 s | 0.83 s | 0.14 s |
| memory of the app (wasm), and of scripts | 12, 2 MB | 13, 3 MB | 13, 3 MB | 13, 2 MB |

Under a moving pointer the same run may take twice as long as another, so
read those rows as sizes. The counts of pictures hardly differ, unless
something else draws the window.

**Memory.** While pictures come the app holds about 264 MB, most of it the
graphics driver's, with a pet or without; once the window is still it gives
that back. The most in a whole run was 264 to 272 MB with no pet, and 264 to
269 MB with one. In the earlier series it went higher in some runs with a
pet, to 283 MB before and 294 and 316 MB after, and stayed at 264 MB in the
two with none. The highest were runs drawn more often than the pet asked for.
So a pet's own share is smaller than what runs differ by, but it is not shown
to be nothing.

## Events

The app says what happens, once, from the place that knows it
(`crates/app/src/events.rs`); the list is `dry_core::Event`. It does not know
what a pet is, and while nobody listens it says nothing and runs no timer.

| From | Events |
|---|---|
| the pet itself | `pointer-near`, `pointer-away`, `pressed` |
| the person | `typing`, `typing-stopped`, `idle` (a minute), `back` |
| the window | `page-changed`, `theme-changed` |
| the agent | `asked`, `thinking`, `using-tool`, `waiting`, `replied`, `item-done`, `phase-done`, `answered`, `error`, `stopped` |
| what runs | `instance-starting`, `instance-running`, `instance-waiting`, `instance-ended`, `instance-failed` |
| the clock | `morning` 6, `afternoon` 12, `evening` 18, `night` 22 |

Each matters **little** (typing, the page, the hour), **some** (how the work
goes) or **much** (`waiting`, `answered`, `error`, `phase-done`,
`instance-waiting`, `instance-failed`).

## Hooks

```markdown
## hooks
- take: playful
- thinking: look-up, until answered
- item-done: hop
- error: ears-down for 4s
- typing: nothing
```

`take` begins with a template: `calm` (only what the person would want to
know), `playful` (glad of every step) or `observer` (watches, no fuss). A
line of its own takes the place of the template's. With neither `for` nor
`until`, what goes on is held as long as it does (`thinking` until
`answered`, `error` or `stopped`), and the rest is done once.

- A cat's poses: `look-up`, `look-at-you`, `wave`, `tilt`, `knead`, `hop`,
  `ears-down`, `purr`, and those it does alone: `wash`, `yawn`, `stretch`,
  `loaf`, `look`, `sulk`.
- A land's: `go`, `stop`, `slow`, `fast`, `next-time`, and a drawing out of a
  layer: `smoke from train`.

Rules, so it never flickers (`pet/reacting.rs`): one held pose and one moment
over it, which then goes back to the pose. What shows, shows 0.7 s at least.
What matters more comes in; what matters as much waits its turn, 3 s at most;
what matters less is let go of. A hold nobody ends ends after ten minutes.
Asleep, a pet wakes only for what matters much. A held pose that moves is
done again after longer and longer.

Picking a pet attaches its hooks; picking another, or `none`, lets go of
them. A saved file is taken up at once, where the pet is. Settings →
Company → Reactions: `all`, `few` (only what matters much) or `none`. With
reduced motion it takes each pose at once and holds it.

## Drawing one

**Begin with the job.** Write the one thing each pose must tell, in a word:
*thinking*, *look here*, *oh no*. A pose that needs two words is two poses.

**Size and grid.** Draw at the size it is seen: a body 45 to 90 px tall; a
lane 40 to 120 px, in cells of 2 px. A figure in a lane is 8 to 30 cells
wide. What is under 2 cells is not seen; an eye is 2 cells or more.

**Palette.** Five to eight colours a figure: outline, body, body in shade, a
pale, an accent, the eye. The outline is the darkest and all round, since the
page behind may be any colour. Shade from one side. Look at it in light and
dark, and at each time of day.

**Silhouette first.** Fill it with one colour: is it still the creature, and
the pose still the pose? If not, move a limb out of the body; do not add
detail inside. The head is a third of the height or more, for the eyes carry
the mood.

**Poses.** Change the outline, not only the face:

| Pose | What moves |
|---|---|
| at rest | weight low, one line from ear to tail |
| thinking | nose and eyes up, away from the person; a sign over it |
| waiting for you | face straight out, eyes wide; a paw up beside the head |
| worried | lower, ears out flat, mouth flat |
| glad | off the floor, eyes shut in arcs |

**Movement.** Down before up, and past the end before it settles. A hop: 140 ms
down (flat by a fifth), 340 ms in the air (longest as it leaves and lands,
round at the top), 100 ms flat, then a smaller one. The volume stays: what
gets flatter gets wider.

**How many, how long.** A drawn loop has 2 to 4 pictures, six a second.
A moment lasts 0.7 to 2.5 s. What is held must be a **still**: no breathing,
no bobbing. What repeats, repeats rarely.

| Do | Do not |
|---|---|
| look at it at 1×, across the desk | judge it only at 8× |
| one idea a pose | a second colour change, a second sign |
| draw your own creature | draw anyone's known character |
| let it rest | loop for ever to look alive |
| share pictures between poses | draw a pose for every event |

### A whole one

A snail on a wall. It is slow, so when the work is done it only looks out.

````markdown
A snail that crosses a garden wall, all day.

## place
- height: 60
- cell: 2
- ground: 4

## times
- day: 7
- night: 20

## colours
- sky: #CFE6F5
- wall: #A9826B
- ink: #3A2A2A
- shell: #D9825B
- light: #F2B28C
- skin: #E8D9A8
- leaf: #5FA75C

## night
- sky: #15204A
- wall: #4A3A3A

## pens
- k: ink
- s: shell
- l: light
- b: skin
- g: leaf

## layers
- sky
  - is: fill
  - colours: sky
- leaves
  - is: row
  - draws: leaf
  - every: 23
  - speed: 1.5
- wall
  - is: fill
  - colours: wall
  - ground: yes
- snail
  - is: thing
  - draws: snail
  - across: 30

## behaviour
- rests-after: 60

## hooks
- take: calm
- thinking: slow
- phase-done: heart from snail

## drawings
### snail
```
...........*k.k
...kkkkk....k.k
..kslllsk...kbk
.kslkkslsk.kbbbk
.kslsklslk.kbkbk
.kssllllsk.kbbbk
.kkssssskkkbbbk.
kbbkkkkkbbbbbbk.
.kkkkkkkkkkkkk..
```
### leaf
```
..gg
.ggg
ggg.
gg..
g...
```
### heart
```
.....
.s.s.
.sss.
..s..
```
```
s...s
ss.ss
.sss.
..s..
```
````
