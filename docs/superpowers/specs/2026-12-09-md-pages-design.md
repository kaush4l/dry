# The UI architecture: one standard, written in Markdown

Written 2026-12-09 with the owner; rewritten the same day after the owner
named the real problem and asked for the five whys. Approved 2026-12-09.
**Steps 1, 3 and 5 are built.** Step 3, as built (2026-12-09):
`ui/components/<name>.md` takes words as `{title}` (`text`, `text, optional`
or `list`); a page shows one per record with `- project-card:
{data.projects}`. Records ship in `ui/data/projects/` and are kept in
`state/data/projects` by one tool, `save_data`, which also removes them. A
form sends what is typed by naming the input (`- called: title`) and using
the name in a press (`{typed.title}`); once taken, the inputs empty and the
dialog closes.
In a component, a press also sends the record's own words (`{title}`) and
its `{id}`, and an input can start filled in (`- starts: {title}`): that is
how a card's Edit and Remove are written. A dialog opens fresh each time.

Branch `dev/glass`.

## Changed 2026-12-15: fewer, plainer keys

The owner asked for files that say only the layout and where the data comes
from. `docs/ui/reference.md` has the whole grammar; where this page differs,
that one is right.

| File | Says | No longer says |
|---|---|---|
| object, `ui/objects/projects.md`, named as a page names it | `## data`: each value, its kind, a `hint`; `## source - app` when the app fills it | `## values`, `## place`, `live: yes` |
| component, `ui/components/project-card.md` | `## layout`, a record's values as `{title}` | which object it shows; `called`, `starts`, `{typed.title}` |
| page, `ui/pages/home.md` | `- project-card: projects`: a component, and the object it shows | `{data.projects}` |

- **A form comes from the object.** `- form: projects` on a page adds one, with
  a field for each value; `- form` in a component changes the record shown.
  `- field: Title` inside picks fields. `one of themes` is a list to pick from.
- **`- call: remove`** on a component's button removes the record shown.
- **Regions are `left` and `right`**, not `start` and `end`.
- **One card per preference became one object**, `preferences`, so the three
  choice components are gone.
- **Objects and components can be added while the app runs**, as pages could:
  `save_ui`, `confirm_ui` and `discard_ui` take a kind (object, component,
  page). Empty text takes one away. A change that breaks another file waits
  and cannot be kept.
- Width is still nowhere in these files: the app folds the columns and wraps
  the rows.

## Built 2026-12-12: the root, objects, and the reference

- **The frame is a file.** `ui/layout.md` gives each region its size; a
  column also `min`, `max`, `resizable` and `overlay`. The view reads the
  generated `LAYOUT` (no size constants left in `view.rs`). A resizable
  column has the library's handle on its inner edge and keeps a dragged
  width, clamped to its bounds, until the app closes. The library's panel
  group collapsed every panel but the last in the browser, so it is not used.
- **Objects.** `ui/objects/<name>.md`: `## values`, then `## place`. A
  component says `## object` instead of `## data`; places come from objects,
  so a page naming the wrong place stops the build. `- live: yes` under a
  place: the app fills it every time it reads state (`crates/app/src/live.rs`),
  nothing ships or saves there (`save-data` refuses). `app` is the first:
  theme, variation, font, project count, shown by `app-card` in `home`'s end.
- **Type is tokens.** `font-size-body`, `font-size-code`, applied app-wide in
  `bridge.rs`. The font family stays a preference.
- **The reference** `docs/ui/reference.md` is written by the build from the
  theme and `ui/`: grammar, tokens, frame, every element's keys, looks,
  sizes, what it holds and its gallery example, objects, components, pages.

## The naming rule (owner, 2026-12-09; wins over any example below)

One thing has one name, and its path is its name.

| Written | Means | Comes from | Built |
|---|---|---|---|
| `button.quiet.small` | an element, its look, its size | `ui/elements/button.md` | yes |
| `{theme.color.accent}` | a theme's value; element files only | `themes/` | no |
| `{data.projects}` | content | `ui/data/projects/`, then what is kept | yes |
| `{typed.title}` | what is typed now | the page's input `called: title` | yes |
| `{state.page}` | what is saved while running | `state/` | no |

- A file does not repeat its name inside. `look:` and `size:` are not
  words; the first value an element takes is the words on its line, and
  only the others are named.
- In saved pages, `- component: card` becomes `- card: ...` with step 4.
- `ui/pages/gallery.md` shows every element in every look and size; the
  build refuses to leave one out. `ui/library.md` gives the reason for each
  library component that is not an element; the build refuses one in neither.
- The lines inside an element's are what it holds: any elements, or parts
  of its own (`## holds` in its file says which).
- What pops up is written like the rest: its line is the words that open
  it, and the lines inside are what opens. A menu's or a command's items
  take a `call`, as a button does.
- `dry --page gallery` opens it; `dry --check` draws it in every theme.

Elements come in this order: simple ones, then those that hold others
or remember what is done to them or pop up (41 built), then those for
chat, tables and charts. The old
library page goes when the gallery covers it.

## The problem

In the owner's words: "The problem is not the number of code lines, the
problem is the lack of standardization, making it impossible to keep in
sync. Any localized fix makes it impossible to make anything the standard."

The owner's resume site (`kaush4l.github.io`, counted 2026-12-09) shows it:

| | Count |
|---|---|
| CSS | 6,570 lines in 15 files |
| Classes for a card | 8 |
| Classes for a button | 15 |
| Corner settings | 143, with 29 different values |
| `!important` (one rule forced over another) | 121 |

## Five whys

| Why | Because |
|---|---|
| **1. Why can't it be kept in sync?** | The same thing exists in many copies. Fixing one card leaves seven. |
| **2. Why are there copies?** | Each page needed something slightly different, and a copy was the quickest way to get it. |
| **3. Why was a copy quickest?** | The shared one had no way to ask for a difference. The site already had a library (MUI) and went around it. |
| **4. Why did nothing stop that?** | A page may set any colour, size or corner. A local fix looks exactly like proper code. |
| **5. Why may it?** | The standard was a habit, not part of the structure. Nothing enforced it, and a good local fix had no way back into it. |

Counts are facts; whys 2, 3 and 5 are Claude's reading of them.

**The root cause: a library alone does not make a standard.** dry repeats
it already. It has a shadcn-style library (`gpui-component` 0.10.0), and
still drew its own button, tag and card beside it.

One caution: shadcn/ui on the web *copies* each component into your
project for you to edit, which invites local fixes. `gpui-component` is a
pinned package we cannot edit, so here the library really is one copy.

## What changes because of it

| From | Improvement |
|---|---|
| Why 1 | **One owner.** Each element has one drawing, the library's. |
| Why 2, 3 | **Differences have names.** An element lists its `looks`, such as `primary` and `quiet`. Needing a new one means adding it to the list, and then every page has it. |
| Why 4 | **A local fix cannot be written.** Pages and components have no words for colour, size or corners. The build refuses them. |
| Why 5 | **The build keeps the standard.** It also prints how often each look is used, so a one-off shows. |

## Goals

- A change to the standard is made in one place and shows everywhere.
- A page says only what goes where and what data it holds.
- The library draws; we write no drawing code it already has.
- The build makes the skeleton. Objects attach to it while the app runs,
  each carrying its component and its data.
- A mistake stops the build, naming the file and line.

## Non-goals

- Changing pages without a build; more than one page; components that are
  handed other elements to hold.
- Wrapping all of the library now. An element is added when a page needs it.

## Anti-goals

- An escape hatch for "just this once".
- Two ways to draw the same thing.
- A model sending a tree. It names one component and its data.

## The architecture

Four layers. Each uses only the one above it in this table.

| Layer | Where | Says | Never says |
|---|---|---|---|
| **1. Tokens** | `themes/` | what values: colours, sizes | which element |
| **2. Elements** | `ui/elements/` + the library | what exists, and its looks | which page |
| **3. Components** | `ui/components/` | which elements group together | colour, size, corner |
| **4. Pages** | `ui/pages/` | what goes where, with what data | colour, size, corner |

```
ui/
  elements/     button.md  tag.md  card.md  input.md  ...
  components/   project-card.md
  pages/        home.md
  data/         projects/01-cell-explorer.md
```

### 1. Tokens

As built: a theme is a folder of values. One gap to close: the library has
141 colours and our tokens set 29 of them (`bridge.rs`). The rest keep the
library's own values, so they can drift from our theme. Each element that
joins brings its colours into the bridge first.

### 2. Elements

`ui/elements/button.md` is the contract: what the element takes and the
looks it has. The first look is the default.

```markdown
# button
Does one thing when pressed.

## data
- label: text
- call: tool

## looks
- primary
- quiet
- danger

## sizes
- medium
- small
```

Its drawing is a few lines of Rust that hand these to the library's own
`Button` (`quiet` is its `ghost`). Rust cannot call a component by a name
held in text, so this adapter is needed once per element. The build makes
an enum from `ui/elements/`, so a contract without an adapter does not
compile.

| Element | The library's |
|---|---|
| `button`, `tag`, `input` | the same names |
| `card` | `GroupBox`, its nearest |
| `heading`, `text`, `caption` | `Label` |
| `row`, `column`, `grid`, `place` | none: ours, they only arrange |

### 3. Components

Elements that are used together. Two sections and no more.

```markdown
# project-card
One project: its name, what it is, and what it uses.

## data
- title: text
- summary: text, optional
- tags: list, optional

## elements
- card
  - heading: {title}
  - text: {summary}
  - row
    - tag: {tags}
      - look: quiet
```

### 4. Pages

```markdown
# home

## content
- heading: Things built on purpose
- grid: 2
  - project-card: {data.projects}
    - empty: No projects yet
```

The sections are the five regions of the window. `{data.projects}` is a place:
it holds the files in `ui/data/projects/`, then whatever attaches.

### How a line reads

| Line | Means |
|---|---|
| `- text: Hello` | an element showing these words |
| `- text: {title}` | in a component: the value it was given; left out if missing |
| `- tag: {tags}` | in a component: one per item of the list |
| `- project-card: {data.projects}` | on a page: one per object in the place `projects` |
| `- place: {data.projects}` | on a page: the same, each object naming its own component |
| `- button`, then indented `- label: Open` | several values, by name |
| indented `- look: quiet`, `- size: small` | one of the element's listed looks or sizes |

### "This looks wrong here": where the fix goes

| What is wrong | Fix it in | Who gets the fix |
|---|---|---|
| a colour or a space | the theme | everything |
| every button | `elements/button` | every button |
| this *kind* of button should differ | a new look, with a name | every page can use it |
| the order, or the words | the component or page | that component or page |
| only this one, only here | nowhere: there is no way to write it | nobody |

The last row is the point, and it has a cost: a one-off tweak becomes a
decision about the standard.

### The count

The build writes a short report, and warns about what only one place uses:

```
button   primary 6   quiet 9   danger 1  <- used once
card     9
tag      quiet 14
```

A warning, never a stop: a new look always starts at one.

## How it runs

```
BUILD    ui/**/*.md → read → check → a Rust tree + the count
START    the tree draws at once: the skeleton, its buttons working
RUNNING  an object attaches to a named place → saved → drawn the same way
```

| Part | Where |
|---|---|
| Reader: Markdown to a nested tree, each problem with its line | core, `format/outline.rs` |
| Tree: its types, and filling a component with data | core, `ui.rs` |
| Build: read, check, write Rust, count | core, `build.rs` |
| Adapters: one per element, to the library | app, `elements/` |
| Drawing: one function walks the tree | app, `view.rs` |

The core still knows no GPUI.

**An attached object** is today's `Placed`, with `region` renamed `place`.
A place is a region or a name a page gives in braces. Entries already in
`state/page.md` keep working and are saved again with the new word. The
skeleton's ids hold a `/`, which a placed id cannot, so they never collide.

**A button** names a tool in `call`; the lines inside are what the tool is
called with (`- call: set-preferences`, and inside it `- variation: dark`).
A click runs it as a model's call does, then reloads; a refusal shows as
a notification. In the browser it waits its
turn and saves, as `dry.call` does.

## When something is wrong

| Wrong | Happens |
|---|---|
| A file with an unknown name, look, size or value; a colour or size where none belongs; a component inside itself | the build stops, naming file and line |
| A place with no shipped data and no `empty` words | the build stops: likely a misspelling |
| A button calls a tool the app lacks, or with what it refuses | `cargo test` fails |
| `state/page.md` names an unknown place | a note in the terminal or console; the rest draws |
| An attached object's component or data is wrong | one line saying why, in its place; the rest draws |

## What it costs

- **The look you approved by eye changes.** Our button, tag and card are
  drawn by `components/template.rs`: a glass tint, corners that follow the
  canvas, and springs under the pointer. The library draws its own. Colours
  and corners follow our theme through the bridge. Arriving on a spring can
  stay, as one wrapper around every element. The springing hover goes.
- **The library sets the limits.** A look it cannot draw waits, or becomes
  an element of ours, drawn once.

## Approaches considered

1. **The library draws; Markdown places.** Recommended. One copy of each
   element, already built and tested by others.
2. **Our own surfaces in a `standard.md`** (the emulation of 2026-12-09).
   One standard too, but we would draw and maintain every element the
   library already has.
3. **Markdown templates that set their own style** (this document's first
   version). Each component repeats its colours and reactions, which is the
   problem again in a new file type.

How the tree is made was settled before: the build generates it (owner).

## Decided by the owner

- The problem to solve is standardisation, not the number of lines.
- Start from the shadcn-style library already here.
- The build generates a tree as the skeleton; objects attach while the app
  runs, carrying their component and data.
- Components are templates in Markdown; pages place them and hold data.

## Steps

Each is one cycle: agree, build, walk through, check. The owner commits.

1. **One button, through all four layers.** Token, contract, adapter,
   page. Check: one line in `home.md` shows the library's button in our
   theme; a colour written in that page stops the build.
2. **The other elements.** `card`, `tag`, the words, and the arranging
   ones. Check: side by side with ours, so the owner decides on the look.
   Ours are deleted only then.
3. **Components and data.** `project-card` and the Projects section. Check:
   a screenshot on the desktop and in the browser.
4. **Attaching.** Check: `place_component` adds a card to `projects`, and
   it is there after a restart.
5. **Pressing.** Check: Light and Dark buttons change the whole window.
6. **The count.** Check: the report matches a count by hand.

Every step: all tests pass, and no `cargo clippy` warnings on the desktop
or wasm.

## Calls Claude made (the owner can overturn any)

- No escape hatch for a one-off.
- `card` is the library's `GroupBox`, until it proves too little.
- The count warns and never stops the build.
- One Markdown file per page, rather than a folder per element.

## Left to the builder

- Names of types and functions, and the form of the generated Rust.

## What this replaces in `2026-12-06-skeleton-design.md`

- A component as a Rust folder: now a contract and an adapter, or Markdown.
- The shared template (`components/template.rs`), once step 2 is agreed.
- The blank main page: it shows `home.md`, then what `state/page.md` places.
- `define_component` as the next step.
