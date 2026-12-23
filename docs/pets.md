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
