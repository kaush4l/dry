# Skeleton, cycle 2: light/dark — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The button switches the library's theme between light and dark, and the whole window follows.

**Agree (cycle step 1):** One value holds the mode (the library's global `Theme`); the button changes that value and every view reads it while drawing, so nothing keeps a copy that can go stale. Principle: one source of truth, read on every render.

**Architecture:** Only `crates/app/src/main.rs` changes. `Hello::render` reads `cx.theme()`, paints its own surface with `theme.background`, and gives the button a click handler that calls `Theme::change` with the other mode. `Theme::change` edits the global and calls `cx.refresh_windows()` (gpui-component `theme/mod.rs:354`), so every `render` runs again.

**Tech Stack:** as cycle 1; no new dependency.

**Spec:** `docs/superpowers/specs/2026-12-06-skeleton-design.md` (Decided: Tokens)

## Global Constraints

- No new dependency, no new file.
- No tokens of our own yet (cycle 3); this cycle uses the library's theme as it is.
- No menu, no key binding, no saved choice: the app starts light every time.

## Review Focus

- The window's own background must turn dark too, not only the button: our `div` reads `theme.background`; the library's `Root` paints none.
- The label names the mode a click goes to, and it must flip after each click (it is read from the global, not stored in the view).
- Starting mode is light whatever the OS says; following the OS is a later cycle.

---

### Task 1: The toggle

**Files:**
- Modify: `crates/app/src/main.rs`

**Interfaces:**
- Consumes: `gpui_component::ActiveTheme::theme(&App) -> &Theme`, `Theme::is_dark(&self) -> bool`, `Theme::background: Hsla` (through `Deref` to `ThemeColor`), `ThemeMode::{Light, Dark}` (`Copy`), `ThemeMode::name(&self) -> &'static str`, `Theme::change(impl Into<ThemeMode>, Option<&mut Window>, &mut App)`, `Button::on_click(impl Fn(&ClickEvent, &mut Window, &mut App) + 'static)`.
- Produces: nothing new for later cycles; cycle 3 replaces `theme.background` with our own token.

- [ ] **Step 1: Change `render`.** Compute `other` = the mode that is not current. Add `.bg(theme.background)` to the `div`. The button label is `"Switch to {other.name()}"`; its `on_click` calls `Theme::change(other, Some(window), cx)`.

- [ ] **Step 2: Check it builds**

Run: `cargo build`
Expected: `Finished`, no warnings from crate `dry`.

- [ ] **Step 3: Run, click, capture**

Run: `cargo run`
Expected: light window, button "Switch to dark". Click: the whole window turns dark and the button reads "Switch to light". Click again: back to light. Screenshot both modes. Close the window; exit status 0.

- [ ] **Step 4: Walk through it in run order** with the owner, then stop. The owner commits.
