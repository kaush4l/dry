# Visual guide: the frame and its demo pages

2026-12-12. A critic's read of the frame (`ui/layout.md`), the three pages
(`ui/pages/`), and the two screenshots of the showcase (narrow window with
glass cards; 800x600 with the older cards). It says what to change and why;
it names the file each point comes from. It adds nothing the owner did not
ask for: page navigation, one theme dropdown, a separate variation control.

Since 2026-12-15 the regions `start` and `end` are `left` and `right`, an
object's file has its plural name (`themes.md`), and the choice components are
gone (`docs/ui/reference.md` has the grammar). The text below is as written.

## 1. What is wrong now (most important first)

1. A page can be opened only by a flag or a URL (`dry --page showcase`,
   `?page=`: `crates/app/src/main.rs` lines 20, 126). The window never shows
   that other pages exist.
2. Themes and variations are the same control: both are `button.quiet.small`
   (`ui/components/theme-choice.md`, `variation-choice.md`), side by side in
   the header, so "Default Abyss … My Cat light dark" reads as one list
   (800x600 screenshot, top row).
3. Nothing shows which theme or variation is on: a quiet button has no
   pressed or current state (`ui/elements/button.md` has no such data).
4. Each page places the choosers itself, and differently: home puts them in
   `content` (`home.md`), showcase in `header` (`showcase.md`), gallery has
   its own Light/Dark buttons and no themes (`gallery.md`).
5. The theme row grows without bound: the list is every shipped theme, then
   every saved one (`ui/objects/theme.md`). Narrow, the header wraps to three
   lines and takes ~110 px (narrow screenshot).
6. The page title ("Showcase") sits in the header at the same size and
   weight as the buttons, pushed to the right edge (both screenshots).
7. Variation names are lower case ("light dark") beside capitalised theme
   names: they come raw from the theme file's section names.
8. The start column (240 px, `ui/layout.md`) is defined but no page uses it;
   the footer (44 px) is defined and holds nothing.
9. The showcase mixes made-up home devices ("Light", "Blinds", "Kettle") with
   element names ("Buttons", "Tags"): it is neither a demo nor a reference.
10. Cards in one row take equal width but not equal height, so a short card
    leaves a hole beside a tall one (narrow screenshot: Messages vs Progress).

## 2. The frame

The frame belongs to the app, not to a page. Every page gets the same
header and start column; a page fills only `content` (and `end`, if it has
something for it). Pages stop placing theme or variation controls.

| Region  | Holds                                                         | Why |
|---------|---------------------------------------------------------------|-----|
| header  | left: app name. right: theme select, then variation control   | The look applies to every page, so its controls live in the frame, once. |
| start   | the page list: Home, Gallery, Showcase, one per `ui/pages/*.md`, in that order | The owner's "the top level layout can point to the folders": the list is the folder. |
| content | the picked page: its title first, then what its file places    | The "render area". |
| end     | what the page puts there (home: `app-card`); nothing otherwise | A region with nothing in it draws nothing and gives its width to content. |
| footer  | nothing; not drawn                                            | No content asks for it. Keep the region in `ui/layout.md` for later. |

The page shown is kept with the other preferences (`state/`, beside theme
and variation, as `crates/app/src/state.rs` keeps them), so the app reopens
on it. `--page` and `?page=` stay as a way to open straight to a page; the
page list then marks that page.

### About 1280 px wide

```
+------------------------------------------------------------------------------+
| dry                          [ Abyss    v ]  ( Light | Dark | Midnight )     |  header 44
+---------------+--------------------------------------------------+-----------+
|  Home         |  Showcase                                        |           |
| [Gallery    ] |  How each element looks in this theme.           |  (empty:  |
|  Showcase  <  |                                                  |  content  |
|               |  ACTIONS                                         |  takes    |
|               |  +---------------------+ +---------------------+ |  the      |
|               |  | button              | | tag                 | |  width)   |
|               |  | [Primary] Quiet ... | | (Primary)(Quiet)... | |           |
|               |  +---------------------+ +---------------------+ |           |
|               |  INPUTS                                          |           |
|               |  +---------------------+ +---------------------+ |           |
|               |  | form                | | choices             | |           |
|               |  | ...                 | | ...                 | |           |
|               |  +---------------------+ +---------------------+ |           |
|   start 240   |                     content                      |  end 280  |
+---------------+--------------------------------------------------+-----------+
```

`<` marks the current page: an `color-accent-muted` fill with
`color-text-accent` text. `[Gallery]` is the pointer wash
(`color-overlay-hover`). On home, `end` holds `app-card`.

### 375 px wide

Per `ui/layout.md`, `end` folds first (after content), then `start` (before
content). The page list then renders as one row of three tabs at the top of
content, not as a stacked list, so the page starts above the fold.

```
+-----------------------------------+
| dry   [Abyss v] (Light|Dark|Mid…) |  header 44: one line, never wraps
+-----------------------------------+
| ( Home | Gallery | Showcase )     |  folded start: one row
|                                   |
| Showcase                          |
| How each element looks in this    |
| theme.                            |
| ACTIONS                           |
| +-------------------------------+ |
| | button                        | |
| | [Primary] Quiet [Danger]      | |
| +-------------------------------+ |
| | tag                           | |
| +-------------------------------+ |
| ...                               |
| (folded end, e.g. app-card)       |
+-----------------------------------+
```

At 375 the header must fit in 375 − 2 × `space-margin` (12) − 2 ×
`space-inset-lg` (16) = 319 px. The app name drops first (it is decoration);
a variation control with more than three choices shows the current one and
opens the rest (see gaps, item 2).

## 3. Theme and variation controls

Order, left to right in the header's right end: **theme select**, then
**variation control**, `space-gap-md` (8) apart. Theme first: the variations
listed depend on it.

**Theme select** (`select` element)
- Shows the current theme's name ("Abyss"), with a down mark.
- The list: every shipped theme in folder order with Default first, then
  every saved one (the order `ui/objects/theme.md` gives). A `separator`
  between shipped and saved, when there are saved ones.
- Picking calls `set-preferences` with `theme` (the call `theme-choice.md`
  makes today). No Apply button: the theme shows at once.
- Accessible name "Theme"; no drawn label, the name in the box says it.

**Variation control** (a segmented control: `radio` drawn as joined buttons)
- One segment per variation of the shown theme, in `variations()` order
  (`crates/core/src/theme.rs` line 103): Light, Dark, then the theme's own
  (Abyss: Midnight). Shown with a capital first letter; the stored name stays
  as written in the theme file.
- The current one is filled (`color-accent-muted`, `color-text-primary`);
  the rest are plain text on the canvas.
- Picking calls `set-preferences` with `variation`.
- Default on first start: the first theme in its first variation, Default in
  Light (`crates/core/src/look.rs` line 21). No following the OS.

**When a theme lacks the current variation**: the app shows the base that
variation starts from (Midnight comes from Dark, so Dark shows), and the
segment for that base is marked current (`look.rs` lines 44-51). The stored
preference stays Midnight, so going back to Abyss shows Midnight again. No
message: the marked segment says what is shown.

**A theme's own variations** appear only while that theme is shown; they
sit after Light and Dark, in the order the theme file gives them, with no
other mark. Switching theme rebuilds the segments.

## 4. Hierarchy and glass layering

### Layers, back to front (spec `2026-12-12-theme-folders-glass-design.md` §2)

| # | Surface                  | Kind  | Fill / edge                                                  | Shadow | Corners |
|---|--------------------------|-------|--------------------------------------------------------------|--------|---------|
| 0 | background picture       | -     | `picture-background`, else `color-background-body`           | -      | -       |
| 1 | work canvas              | glass | `color-glass` over the picture blurred by `glass-blur`; rim `color-glass-edge`; top line `color-highlight` | large, `color-shadow` | `radius-lg` |
| 2 | header, start column     | none  | sit straight on the canvas; one `color-border` hairline under the header and right of start | -      | -       |
| 3 | card                     | tint  | `color-card`; rim `color-glass-edge`; top line `color-highlight` | small (2 px down, 8 blur, as `elements.rs` line 301) | concentric: `radius-lg` less the space to the canvas edge |
| 4 | controls on a card       | solid | buttons `color-accent` / `color-on-accent`; inputs and the select box `color-background-surface`, edge `color-border-control` | - | `radius-sm` |
| 5 | open select list, popover, dialog | solid | `color-background-surface`, rim `color-border` | large | `radius-md` |

Rules that follow from the spec:
- Header and start are **not** tinted panels. One tint layer (cards) over one
  glass layer (canvas) is the most the spec allows ("no glass on glass"),
  and a tinted sidebar would make cards a tint on a tint.
- A floating `end` (`overlay: yes`, as Corporate's `layout.md` sets) is
  layer 5: solid, large shadow, so it reads above the cards it covers.
- Colour only on solid fills (spec rule 6): the current page and the current
  variation use `color-accent-muted`, never a coloured tint on a card.

### Type

Since 2026-12-23 text has named styles, each a few tokens of the theme
(`font-scale-title`, `font-weight-title`), and code asks for one by its name
(`crates/app/src/text.rs`; the names and what they come to by default are in
`docs/ui/reference.md`):

| Style | For | Size | Weight |
|---|---|---|---|
| title | a page's name | 1.6x | bold |
| section | the name of a page's part | 1.25x | bold |
| heading | a heading over cards | 1x | semibold |
| label | a card's title, a name over a few lines or in a tile | 0.875x | semibold |
| body | all other text | `font-size-body` | regular |
| small | quieter words | 0.875x | as around it |
| note | hints | 0.75x | as around it |
| stat, figure, clock | numbers | 1.8x, 2x, 4x | bold |
| code | code and terminals | `font-size-code` | as around it |

Which picture each sign of the app is stands in `ui/icons.md`. What follows
is as it was written before.

The tokens give one text size, `font-size-body` (16), and two text colours
for weight of meaning, `color-text-primary` and `color-text-secondary`.
Within that:

| Text                  | Size                | Weight   | Colour                  |
|-----------------------|---------------------|----------|-------------------------|
| page title            | one step above body (gap 4) | semibold | `color-text-primary`    |
| page subtitle         | body                | regular  | `color-text-secondary`  |
| section label         | small (as card title) | semibold | `color-text-secondary` |
| card title            | small (`text_sm`, `elements.rs` line 317) | semibold | `color-text-secondary` |
| body, control text    | `font-size-body`    | regular  | `color-text-primary`    |
| current page in list  | body                | semibold | `color-text-accent`     |

Section labels and card titles share a size; a section label is told apart
by sitting on the canvas, outside any card, with more space above it.

### Spacing rhythm and grid

Everything steps on 4 px, using only the spacing tokens:

- Canvas from the window edge: `space-margin` (12).
- Inside the canvas (header, start, content edges): `space-inset-lg` (16).
- Between cards, across and down: `space-gap-lg` (12).
- Above a section label: `space-inset-lg` (16) + `space-gap-lg` (12) = 28;
  below it: `space-gap-md` (8).
- Inside a card: `space-inset-md` (12); between its children: `space-gap-md` (8).
- Between controls in a row: `space-gap-md` (8); a label and its secondary
  words: `space-gap-sm` (4).
- Page list items: `space-inset-sm` (8) padding, `space-gap-sm` (4) apart,
  `radius-sm` corners.

Alignment: one left edge for the page title, section labels and the first
card in each row; the app name lines up with the page list's text. In the
header, the controls' right edge lines up with the right edge of the last
card. Cards in one row share width (as now) and stretch to the tallest one's
height, so no hole opens beside a short card.

## 5. The showcase as a reference sheet

The gallery already shows every element in every look (`gallery.md`). The
showcase answers a different question: "what does this theme look like in
use?" So it keeps a few realistic cards, grouped by what elements do, and
names each card by its element(s), as the gallery does.

Title: "Showcase". Subtitle: "How each element looks in this theme."

| Section  | Cards (left to right)                                           | Width |
|----------|-----------------------------------------------------------------|-------|
| Actions  | `button` (all looks + small) · `tag` (all looks)                | halves |
| Inputs   | `form` (name, plan select, checkbox, Save) · `choices` (switch ×2, radio, slider, rating) | halves |
| Feedback | `alert` (all four) · `progress` (the three bars)                | halves; the two are about the same height |
| Data     | `description-list` in `tab` (Week / Month) · `avatar` (the contacts) | halves |
| Steps    | `stepper` with `pagination` under it                             | full width (it is a line, wide by nature) |

What changes from `showcase.md` today:
- The four home-device cards go into one `choices` card: switches with their
  room as the label ("Living room", "Kitchen"), beside radio, slider and
  rating from the old Settings card. One card, not four, so the sheet starts
  with what a theme is judged by: buttons and tags.
- Two cards per row everywhere but Steps. At 375 each row becomes one card
  per line (the row wraps, `ui/layout.md`), in the same order.
- A section label on the canvas before each group, so the sheet scans by
  group.
- The page no longer has a `## header` section; its title comes first in
  content.

## 6. Element gaps

What the frame needs that `ui/elements/` cannot say yet, and the smallest
addition to each contract.

1. **Select that acts on a pick** (`select.md` holds only `option: text`).
   Add `- call: tool` to its data, called with the picked option, and
   `- current: text` naming the option shown. The theme select is
   `select` with options from `{data.themes}`, `current: {theme}`,
   `call: set-preferences`.
2. **Segmented control** (`radio.md` holds only `option: text`, no call, no
   current, one look). Add `## looks: list, segmented` (list = today's
   radios; segmented = joined buttons, the current one filled), plus the same
   `call` and `current` as select. When the segments do not fit, segmented
   shows the current one and opens the rest as a list.
3. **Page list with a current page** (no element: `link.md` opens web pages
   only; `sidebar` is "not built yet" in `ui/library.md`). Add a `nav`
   element: `## holds - item: text, page`, `## data - current: page`. It
   draws a vertical list in `start`, and one row of tabs when `start` folds
   into content.
4. **Page title** (`label.md` has one size). Add `## sizes: medium, large`
   to label; `large` is the page title, one step above `font-size-body`.
   If the step should vary by theme, one token, `font-size-title`, in
   `themes/default/theme.toml`.
5. **Button with a current state** (`button.md`): not needed once 1-3 exist;
   the choosers move to select and segmented, and `theme-choice.md` and
   `variation-choice.md` become the data feeding them.
6. **Pages as data** (the page list must come from `ui/pages/`, not be typed
   in a page). Add an object `ui/objects/page.md`: `## values - name: text`,
   place `pages`, `live: yes`, as `theme.md` and `variation.md` do for
   themes and variations.
