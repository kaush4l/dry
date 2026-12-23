# Skeleton, cycle 1: hello world — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `cargo run` opens one window that shows one component from gpui-component.

**Architecture:** A Cargo workspace at the repo root with one crate, `crates/app` (package and binary `dry`). Its `main` starts the GPUI application, sets up gpui-component, and opens one window whose only view draws one button. No core crate yet: that is cycle 2.

**Tech Stack:** Rust 1.100 (edition 2024), gpui-pre 0.3.12, gpui-pre-platform 0.3.12, gpui-component 0.10.0.

**Spec:** `docs/superpowers/specs/2026-12-06-skeleton-design.md`

## Global Constraints

- Pins, exactly: `gpui-pre =0.3.12`, `gpui-pre-platform =0.3.12` (features `font-kit`, `runtime_shaders`), `gpui-component =0.10.0`.
- No dependency without a one-line reason next to it in `Cargo.toml`.
- No feature beyond the goal: no theme, no menu, no state, no model.
- The old app (`../dry-archive/dry-2026-12-06`) is reference only; nothing is copied in whole.
- Work stays on `dev/restart`; the owner commits.

## Review Focus

- Closing the window must end the process; `cargo run` returns to the prompt.
- The first build downloads and compiles GPUI (minutes); later runs start in seconds. Say so in the walk-through so a slow first run is not read as a hang.
- ⌘Q does nothing yet (no menu, no key binding). Known gap; it is a later cycle's feature, not a bug in this one.

---

### Task 1: The window

**Files:**
- Create: `Cargo.toml` (workspace: members, pinned dependencies with why-comments)
- Create: `crates/app/Cargo.toml` (package `dry`, uses the workspace pins)
- Create: `crates/app/src/main.rs`

**Interfaces:**
- Consumes: `gpui_platform::application() -> Application`, `gpui_component::init(&mut App)`, `gpui_component::Root::new(view: impl Into<AnyView>, &mut Window, &mut Context<Root>) -> Root`, `gpui_component::button::{Button, ButtonVariants}`.
- Produces: `struct Hello` implementing `gpui::Render`; cycle 2 replaces its text with a value from the core crate.

- [ ] **Step 1: Write the three files.** The view is a full-size flex `div`, centred, with one child: `Button::new("hello").primary().label("Hello, dry")`. `main` opens the window with `WindowOptions::default()`, wraps the view in `Root`, quits on window close, activates the app.

- [ ] **Step 2: Check it builds**

Run: `cargo build`
Expected: `Finished` with no warnings from crate `dry`.

- [ ] **Step 3: Run it and capture the window**

Run: `cargo run`
Expected: a window opens with a primary button reading "Hello, dry". Screenshot it. Close the window; `cargo run` exits with status 0.

- [ ] **Step 4: Walk through it in run order** with the owner (cycle steps 3–4), then stop. The owner commits.
