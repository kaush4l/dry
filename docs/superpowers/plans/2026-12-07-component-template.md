# The Component Template Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give `button`, `input`, `tag` and `library` the template the card already has (a tint plate on the work canvas, concentric corners, token spacing, type, and springs), from one shared module.

**Architecture:** The card's template moves into `components/template.rs`: a `Template` value read from the look on every draw, `plate` (the surface), `answer` (the hover wash on a spring) and `arrive` (the rise-and-fade on a spring). The card is rebuilt on it, with no visible change; then each other component is built on it, one task each. The library's height comes from the layout's own measures (`view::content_height`), not a fixed number.

**Tech Stack:** Rust, GPUI (`gpui-pre` 0.3.12: `with_spring`, `SpringAnimation`, `use_keyed_state`, `track_focus`), gpui-component 0.10.0 (`Input`).

**Spec:** `docs/superpowers/specs/2026-12-06-skeleton-design.md`, section "The layout: a background, one work canvas, the template (owner, 2026-12-07)". The card (`crates/app/src/components/card/mod.rs`, as of this plan) is the reference the owner approved by eye.

## Global Constraints

- No new dependencies; `gpui-pre` =0.3.12 and `gpui-component` =0.10.0 as pinned.
- The owner's standard (`~/Downloads/Dev/leetcode-export/STANDARD.md`): no state in closures or statics (a closure captures only values read before it; state that outlives a frame is GPUI element state, `window.use_keyed_state`, or `Kept`); guard clauses; never kill the app (no `unwrap`/`expect` on paths the running app takes); comments say why; tests now.
- Colours and sizes come from tokens only (`dry_core::id::*` through `Template` or `look`). The only literals allowed are the ones this plan names: `RISE` (8 px), `PRESSED` (0.7), the input's width (360 px, as today), `HEADER` (44 px, already in view.rs).
- Every movement is a spring from `crate::motion` (`ARRIVE`, `ANSWER`); no `with_animation`, no timed transitions.
- Only the work canvas is glass. A component never paints the frosted copy; it is a tint (`color-card`) or no surface at all.
- Each component's data is unchanged: card `{title?, text}`, button `{label}`, input `{placeholder?}`, tag `{text}`, library `{}`. `every_component_is_described_as_a_tool_is` must still pass untouched.
- Both targets stay clean: `cargo clippy --workspace --all-targets` and `cargo clippy -p dry --target wasm32-unknown-unknown`, zero warnings; `trunk build` succeeds.
- Commits: the owner commits, or says Claude may. An implementer does not commit unless the controller says the owner allowed it; never push. Never touch `state/` or `docs/wick-motion/`.
- Comments and docs read like the existing files: plain words, short sentences, the why.

## Review Focus

1. **Reduced motion:** with the system's reduced motion on, every component is drawn at its spring's end (in place, fully shown, no wash unless hovered). GPUI does this for `with_spring`; a reviewer checks nothing animates another way.
2. **A small window:** the library is as tall as the canvas leaves, never a negative height, at any window size (pinned by `the_content_is_as_tall_as_the_canvas_leaves`, Task 4).
3. **A theme switch while the pointer is over something:** the wash and every colour follow the new theme at once. `Template` is read on every draw; no closure may keep a colour past the frame it was read in.
4. **The keyboard:** a button still takes focus with Tab and shows it (a `color-accent` rim), as the library's button did. An input shows its focus rim while focused and loses it after.
5. **Many of one component on a page:** two cards, buttons or inputs each keep their own hover, focus and arrival. Every element id is built from the component's page id (and a row's index), never a fixed string.

---

### Task 1: The template module; the card built on it

**Files:**
- Create: `crates/app/src/components/template.rs`
- Modify: `crates/app/src/components/mod.rs` (add `mod template;` after the component `mod` lines, with a line saying it is the shared template, not a component: it has no `component!`)
- Modify: `crates/app/src/components/card/mod.rs` (draw through the template; its module doc keeps the template's rules and points to `template.rs`)

**Interfaces:**
- Consumes: `glass::card_radius(look: &Look) -> f32`; `motion::{ARRIVE, ANSWER}`; `bridge::{CurrentLook, hsla}`.
- Produces, in `template.rs`:
  ```rust
  /// How far below its place a component starts when it arrives.
  pub const RISE: f32 = 8.;

  /// The template's colours and measures, read from the look on every draw.
  #[derive(Clone, Copy, Debug, PartialEq)]
  pub struct Template {
      pub tint: Hsla,            // color-card
      pub edge: Hsla,            // color-glass-edge
      pub wash: Hsla,            // color-overlay-hover
      pub focus: Hsla,           // color-accent
      pub primary_text: Hsla,    // color-text-primary
      pub secondary_text: Hsla,  // color-text-secondary
      pub padding: Pixels,       // space-inset-md
      pub padding_small: Pixels, // space-inset-sm
      pub gap: Pixels,           // space-gap-sm
      pub radius: Pixels,        // glass::card_radius
      pub radius_small: Pixels,  // radius-sm
  }
  impl Template {
      pub fn read(look: &Look) -> Template;
      /// The look the app shows now (`CurrentLook`), read.
      pub fn current(cx: &App) -> Template;
  }

  /// The template's surface for the component `id`: a column, `relative`,
  /// with the tint, the 1 px rim, `radius` corners, `padding` and `gap`.
  /// Its element id is `id`.
  pub fn plate(id: &str, template: &Template) -> Stateful<Div>;

  /// Make `element` answer the pointer: a `wash` layer with `radius`
  /// corners springs in (ANSWER) while the pointer is over it and out
  /// after. Adds the layer as `element`'s first child, so call it before
  /// adding the component's own children. `key` names the hover state;
  /// it is unique per element (a component's page id, a row's index).
  pub fn answer(element: Stateful<Div>, key: &str, template: &Template, radius: Pixels, window: &mut Window, cx: &mut App) -> Stateful<Div>;

  /// Arrival: `element` rises `RISE` px into place and fades in on the
  /// ARRIVE spring, the first time it is drawn under `key`.
  pub fn arrive<E: Styled + IntoElement + 'static>(element: E, key: &str) -> AnyElement;
  ```
- Element ids inside: hover state `"{key}-hovered"`, wash spring `"{key}-highlight"`, arrival spring `"{key}-arrive"`. These are the card's ids today, so its look and motion stay exactly as approved.

- [ ] **Step 1: Write the failing test** in `template.rs`:

```rust
#[test]
fn a_template_is_read_from_the_look() {
    let look = dry_core::Look::new(vec![dry_core::Theme::default_theme()]);
    let template = Template::read(&look);
    assert_eq!(template.tint, hsla(look.color(id::COLOR_CARD)));
    assert_eq!(template.edge, hsla(look.color(id::COLOR_GLASS_EDGE)));
    assert_eq!(template.wash, hsla(look.color(id::COLOR_OVERLAY_HOVER)));
    assert_eq!(template.focus, hsla(look.color(id::COLOR_ACCENT)));
    assert_eq!((template.padding, template.padding_small, template.gap), (px(12.), px(8.), px(4.)));
    // Concentric with the canvas: 18 less 16, never under radius-sm (6).
    assert_eq!((template.radius, template.radius_small), (px(6.), px(6.)));
}
```

- [ ] **Step 2: Run it to see it fail**

Run: `cargo test -p dry --bin dry -- template`
Expected: FAIL (compile error: `Template` not found; or, with stubs, wrong values).

- [ ] **Step 3: Implement `template.rs`** as the Interfaces block says, moving the card's code (its hover state, wash spring, arrival spring, `RISE`) into `plate`, `answer` and `arrive`. Then rewrite `Card::draw` as: `Template::current(cx)`, `answer(plate(id, &t), id, &t, t.radius, window, cx)`, the title (semibold, `primary_text`) and the words (small, `secondary_text`), all through `arrive(…, id)`.

- [ ] **Step 4: Run all tests and both clippys**

Run: `cargo test --workspace && cargo clippy --workspace --all-targets && cargo clippy -p dry --target wasm32-unknown-unknown`
Expected: all pass (app 33 with the new test, core 26); no warnings.

- [ ] **Step 5: Commit** (only with the owner's go-ahead, passed on by the controller)

```bash
git add crates/app/src/components/template.rs crates/app/src/components/mod.rs crates/app/src/components/card/mod.rs
git commit -m "app: the component template: plate, answer and arrive, shared; the card is built on it"
```

### Task 2: The button on the template

**Files:**
- Modify: `crates/app/src/components/button/mod.rs` (draw our own button; it no longer draws the library's)

**Interfaces:**
- Consumes: Task 1's `Template`, `plate`, `answer`, `arrive`.

- [ ] **Step 1: Implement `Button::draw`**: `answer(plate(id, &t), id, &t, t.radius, window, cx)`, then:
  - padding `padding_small` top and bottom, `padding` left and right;
  - the label in medium weight, `primary_text`;
  - `cursor_pointer`;
  - pressed: `.active(|style| style.opacity(PRESSED))`, with `const PRESSED: f32 = 0.7` and a comment: it answers on the press itself, not the release;
  - the keyboard: a `FocusHandle` kept as element state (`window.use_keyed_state("{id}-focus", cx, |_, cx| cx.focus_handle().tab_stop(true))`), `.track_focus(…)` and `.focus_visible(|style| style.border_color(t.focus))`;
  - all through `arrive(…, id)`.
  A click still does nothing (the module doc says so already).

- [ ] **Step 2: Run all tests and both clippys** (Task 1's command). Expected: all pass, no warnings.

- [ ] **Step 3: Commit** (owner's go-ahead): `app: the button is a plate that answers the pointer and the press, and keeps its keyboard focus`.

### Task 3: The input and the tag on the template

**Files:**
- Modify: `crates/app/src/components/input/mod.rs`
- Modify: `crates/app/src/components/tag/mod.rs`

**Interfaces:**
- Consumes: Task 1's `Template`, `plate`, `arrive`. Neither uses `answer`: a field shows focus instead, and a label does nothing under the pointer.

- [ ] **Step 1: Implement `Input::draw`:** a `plate(id, &t)` 360 px wide, padding `padding_small`, holding `gpui_component::input::Input::new(&state).appearance(false)` (the plate is its surface). Over the plate's rim, a focus ring: an absolute `inset_0` layer, `radius` corners, a 1 px `t.focus` border, whose opacity springs on ANSWER to whether the input is focused (`state.read(cx).focus_handle(cx).is_focused(window)`), element id `"{id}-focus"`. All through `arrive(…, id)`. The kept `InputState` is unchanged.

- [ ] **Step 2: Implement `Tag::draw`:** a `plate(id, &t)` with `radius_small` corners, padding `padding_small` left and right and `gap` top and bottom, holding the text in the small size, `primary_text`; through `arrive(…, id)`. It ignores its id today; it now uses it for the plate.

- [ ] **Step 3: Run all tests and both clippys.** Expected: all pass, no warnings.

- [ ] **Step 4: Commit** (owner's go-ahead): `app: the input and the tag are plates; the input shows its focus on a spring`.

### Task 4: The library on the template, as tall as the canvas leaves

**Files:**
- Modify: `crates/app/src/view.rs` (add `content_height`; the content region uses the same measures)
- Modify: `crates/app/src/components/library/mod.rs`

**Interfaces:**
- Consumes: Task 1's `Template`, `plate`, `answer`, `arrive`; view.rs's `HEADER`.
- Produces, in `view.rs`:
  ```rust
  /// How tall the content region is in a window `viewport` tall: the
  /// canvas (the window less a margin above and below), less the header
  /// and the content's bottom inset. Never below zero.
  pub fn content_height(viewport: Pixels, look: &Look) -> Pixels;
  ```

- [ ] **Step 1: Write the failing test** in `view.rs` (a `#[cfg(test)] mod tests`):

```rust
#[test]
fn the_content_is_as_tall_as_the_canvas_leaves() {
    let look = dry_core::Look::new(vec![dry_core::Theme::default_theme()]);
    // 860 less 12 above and below, less the 44 header, less 16 at the bottom.
    assert_eq!(content_height(px(860.), &look), px(776.));
    // A window shorter than all that: nothing, not a negative height.
    assert_eq!(content_height(px(50.), &look), px(0.));
}
```

- [ ] **Step 2: Run it to see it fail**

Run: `cargo test -p dry --bin dry -- content_is_as_tall`
Expected: FAIL (`content_height` not found).

- [ ] **Step 3: Implement `content_height`**, and in `Library::draw` replace `viewport height - px(88.)` with `view::content_height(window.viewport_size().height, look)`.

- [ ] **Step 4: Restyle the shelf** (`Shelf::render`), reading `Template::current(cx)` and the look:
  - each name row: `answer(row, "{id}-row-{index}", &t, t.radius_small, window, cx)`, `radius_small` corners, padding `padding_small` across and `gap` down; the picked row's fill is `color-accent-muted`; a name with a sample in `primary_text`, one without in `secondary_text`; the instant `.hover(…)` goes;
  - the pane beside the list is a `plate("{id}-pane", &t)` that fills the rest, holding the name, the about line (`secondary_text`) and the sample;
  - the whole shelf through `arrive(…, id)`.
  The samples themselves are the library's own components and keep the library's look: not restyled. The shelf needs the page id: `Shelf::new(id: &str)` keeps it as a `String`.

- [ ] **Step 5: Run all tests and both clippys.** Expected: all pass (app 34, core 26), no warnings.

- [ ] **Step 6: Commit** (owner's go-ahead): `app: the library on the template, as tall as the canvas leaves`.

### Task 5: See it drawn (controller)

- [ ] **Step 1:** `trunk build`; start the preview `web-dist` (port 8095 only); place one of each (`dry.call('place_component', …)` for card, button, input, tag, library) in Cat dark and Cat light. Screenshot each; hover a card, a button and a library row; Tab to the button; click into the input. Expected: tints on glass, no glass on glass, the wash on hover, the accent rim on focus, no console errors.
- [ ] **Step 2:** Show the owner the screenshots; the owner walks through and commits.
