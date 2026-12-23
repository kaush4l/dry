# The Look, Step 1: Sizes, Pictures and Frosted Glass Cards — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Tokens hold sizes and pictures as well as colours. The window draws a picture as a fixed canvas, content scrolls over it, and a card is a frosted glass surface whose piece of the picture stays aligned wherever the card is.

**Architecture:**
- **Core (no GPUI):** a token's kind is its default value: a colour, a size (a number), or a picture (a name, or `none`).
- **The core's build:**
  - reads `pictures/` and compiles each picture's bytes in;
  - checks every theme value by its token's kind;
  - writes one id type per kind, so `look.size(id::COLOR_ACCENT)` does not compile.
- **The app:**
  - decodes the picture once, and makes a blurred 640-px copy (`image`);
  - keeps both as a GPUI global;
  - the card paints its own rounded piece of the blurred copy with `Window::paint_image`, then the tint and the rim.

**Tech Stack:** Rust 1.100, GPUI `gpui-pre` 0.3.12, gpui-component 0.10.0, `image` 0.25.10 (new direct dependency, owner yes 2026-12-07), trunk 0.21.14, wasm-bindgen-test 0.3.80.

**Spec:** `docs/superpowers/specs/2026-12-06-skeleton-design.md`, section "The look: a window frame, cards, and glass over a canvas (owner, 2026-12-07)". Read the sections "Tokens", "Themes" and "Themes the app ships" too: this plan changes what they said about colours only.

## Global Constraints

- **Commits:** the owner commits after each task's walk-through (run order, Java terms, one-command check). Claude commits only when the owner asks, and never pushes.
- **One new dependency:** `image`, pinned `=0.25.10` in the root `[workspace.dependencies]`, `default-features = false, features = ["jpeg", "png"]`, then `image.workspace = true` in `crates/app`. Nothing else is added.
- **Zero warnings** from `cargo clippy --all-targets` and from `cargo clippy -p dry --target wasm32-unknown-unknown`.
- **Every check passes at the end of every task:** `cargo test`, `cargo test-wasm` (core under wasmtime), `cargo test-browser` (the app's browser tests).
- **The owner's standard** (`~/Downloads/Dev/leetcode-export/STANDARD.md`):
  - no state in closures, statics or thread-locals: state lives in named structs or GPUI globals. A closure may capture values passed to it, never state it changes;
  - guard clauses;
  - never kill the app, degrade visibly: a `report` line for each fallback;
  - comments say why;
  - a Java reader gets one line on any idiom that is not obvious.
- **Core stays GPUI-free and file-access-free at run time.** `include_bytes!` is compile time and is allowed.
- **Never touch the repo's `state/` in checks.** Live checks use a copy in the scratchpad.
- **Ports:** browser servers on 8095 only, never 8080 (the owner's `dx serve`). Kill only pids you started.
- **Token names:** lower-case letters, digits and dashes. Picture names follow the same rule.

## Review Focus

1. A size that is not a usable number (`"NaN"`, `"inf"`, `"-4"`), from a kept theme or `set_values`: refused with a note, and the default is drawn. Rust's `f32` parser accepts `NaN` and `inf`, so a plain `parse` lets them through. (Task 1 test.)
2. A shipped picture that passes the build but will not decode: `reload` reports it and draws the body colour; the app runs on. (Task 4 test, and its reload step.)
3. A refresh that keeps the same picture and blur: nothing is decoded again and nothing is dropped. (Task 4 test of `next`.)
4. A card scrolled half out of the content region, or a window resized: its frosted piece stays aligned with the picture and is cut at the region's edge. (Task 5 live check, screenshots.)
5. Switching between themes with different pictures many times: each old picture pair is dropped from every window's sprite atlas (`Window::drop_image`), so memory does not grow. No test can see the atlas. The final reviewer reads `reload` for it.

---

### Task 1: A token value has a kind (`Setting`)

**Files:**
- Create: `crates/core/src/setting.rs`
- Modify: `crates/core/src/lib.rs` (add `mod setting; pub use setting::Setting;`)

**Interfaces:**
- Produces, in `setting.rs` (it uses `crate::colour::Rgba`, so `build.rs` can compile it with `#[path]` as it does `colour.rs`):
  ```rust
  #[derive(Clone, Copy, Debug, PartialEq)]
  pub enum Setting { Colour(Rgba), Size(f32), Picture(Option<&'static str>) }
  impl Setting {
      /// A default theme's value: its text says its kind. `#…` is a colour,
      /// a number is a size, anything else a picture (a name, or `none`).
      pub fn read_default(text: &str, pictures: &[&'static str]) -> Result<Setting, String>;
      /// Another theme's value, read as the kind of `self` (the default's).
      pub fn read_like(self, text: &str, pictures: &[&'static str]) -> Result<Setting, String>;
      /// As theme files write it.
      pub fn to_text(self) -> String;
  }
  ```
- The refusals, exactly: `not a colour`; `not a size (a number, 0 or more)`; `not a picture this app ships (none, <names, comma-separated>)`.

- [ ] **Step 1: Write the failing tests** in `setting.rs`:

```rust
const PICTURES: &[&str] = &["pebbles-dark"];

#[test]
fn a_default_value_says_its_kind() {
    assert_eq!(Setting::read_default("#0A84FF", PICTURES), Ok(Setting::Colour(Rgba(0x0A84FFFF))));
    assert_eq!(Setting::read_default("12", PICTURES), Ok(Setting::Size(12.0)));
    assert_eq!(Setting::read_default("2.5", PICTURES), Ok(Setting::Size(2.5)));
    assert_eq!(Setting::read_default("none", PICTURES), Ok(Setting::Picture(None)));
    assert_eq!(Setting::read_default("pebbles-dark", PICTURES), Ok(Setting::Picture(Some("pebbles-dark"))));
    assert_eq!(Setting::read_default("#12", PICTURES), Err("not a colour".to_string()));
    assert_eq!(Setting::read_default("beach", PICTURES), Err("not a picture this app ships (none, pebbles-dark)".to_string()));
}

#[test]
fn a_value_is_read_as_its_defaults_kind() {
    let size = Setting::Size(12.0);
    assert_eq!(size.read_like("20", PICTURES), Ok(Setting::Size(20.0)));
    for wrong in ["#FFFFFF", "wide", "-4", "NaN", "inf"] {
        assert_eq!(size.read_like(wrong, PICTURES), Err("not a size (a number, 0 or more)".to_string()), "{wrong}");
    }
    assert_eq!(Setting::Colour(Rgba(0xFF)).read_like("12", PICTURES), Err("not a colour".to_string()));
    assert_eq!(Setting::Picture(None).read_like("12", PICTURES), Err("not a picture this app ships (none, pebbles-dark)".to_string()));
}

#[test]
fn settings_write_as_they_read() {
    for (setting, text) in [
        (Setting::Colour(Rgba(0x0A84FF26)), "#0A84FF26"),
        (Setting::Size(12.0), "12"),
        (Setting::Size(2.5), "2.5"),
        (Setting::Picture(None), "none"),
        (Setting::Picture(Some("pebbles-dark")), "pebbles-dark"),
    ] {
        assert_eq!(setting.to_text(), text);
        assert_eq!(setting.read_like(text, PICTURES), Ok(setting));
    }
}
```

- [ ] **Step 2:** `cargo test -p dry-core setting`: fails to compile (no `Setting`).
- [ ] **Step 3: Implement `Setting`.**
  - A size is a finite `f32`, 0 or more.
  - `read_default` picks the kind from the text, then reads it as `read_like` does, so both give the same refusals.
- [ ] **Step 4:** `cargo test -p dry-core setting`: 3 pass. Then `cargo test` and both clippy runs: all pass, 0 warnings.
- [ ] **Step 5: Stop for the walk-through; the owner commits.** Suggested message: `core: a token value has a kind: colour, size or picture`.

---

### Task 2: The app ships pictures (`pictures/`, `PICTURES`)

**Files:**
- Create: `pictures/pebbles-light.jpg`, `pictures/pebbles-dark.jpg`
- Modify: `crates/core/build.rs` (read `pictures/`)
- Modify: `crates/core/src/lib.rs` (`picture`, the include comment)
- Test: `crates/core/src/lib.rs` (a `#[cfg(test)] mod tests`)

**Interfaces:**
- Produces, generated into `defaults.rs`:
  - `pub const PICTURE_NAMES: &[&str]`
  - `pub const PICTURES: &[(&str, &[u8])]` (`include_bytes!` of each file's absolute path)
  - Both are sorted by name, and both are written from one loop.
- Produces in `lib.rs`: `pub fn picture(name: &str) -> Option<&'static [u8]>`.
- For Task 3: the build has the picture names as `Vec<&'static str>`. It `Box::leak`s them once, with a comment: a build script runs once and exits. So `Setting::read_default` can take `&[&'static str]`.

- [ ] **Step 1: Make the two pictures.**
  - What: original abstract images, 1920×1200 JPEG, each under 300 KB. Soft blurred shapes plus several crisp-edged circles, so the frost is visible.
    - `pebbles-light`: cream ground, terracotta and sand shapes.
    - `pebbles-dark`: dark clay ground, ember and rust shapes. These match the Cat theme.
  - How: a Python stdlib script in the scratchpad writes PNGs (`zlib` + `struct`; no PIL on this machine), then `sips -s format jpeg -s formatOptions 80 in.png --out pictures/<name>.jpg`.
  - The script stays in the scratchpad: the pictures are assets. Say how they were made in the walk-through.
  - Expected: `ls -l pictures/` shows two `.jpg` files, each under 1,000,000 bytes.
- [ ] **Step 2: Write the failing test** in `lib.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_ships_its_pictures() {
        assert_eq!(PICTURE_NAMES, ["pebbles-dark", "pebbles-light"]);
        for name in PICTURE_NAMES {
            let bytes = picture(name).unwrap();
            assert!(!bytes.is_empty() && bytes.len() <= 1_000_000, "{name}: {} bytes", bytes.len());
        }
        assert_eq!(picture("beach"), None);
    }
}
```

- [ ] **Step 3:** `cargo test -p dry-core the_app_ships`: fails to compile (no `PICTURE_NAMES`).
- [ ] **Step 4: Implement `pictures(root) -> Vec<(String, PathBuf)>` in `build.rs`, and write both constants.**
  - Rules, each a build stop that names the file:
    - a file must be `.jpg`, `.jpeg` or `.png`: `pictures/<file>: not a picture (.jpg, .jpeg or .png)`;
    - at most 1,000,000 bytes: `pictures/<file>: <n> bytes; a picture is at most 1 MB`;
    - its name (the file name without the extension) must pass `is_token_name`;
    - no two files may share a name.
  - With no `pictures/` folder there are no pictures, and no `rerun-if-changed` line for it (cargo would rebuild every time). Otherwise add `cargo::rerun-if-changed` for the folder.
  - `picture(name)` finds the name in `PICTURES`.
- [ ] **Step 5:** `cargo test -p dry-core`: all pass. Check the rules by hand:
  1. `touch pictures/notes.txt`, then `cargo build -p dry-core`. Expected: the build stops with `pictures/notes.txt: not a picture (.jpg, .jpeg or .png)`.
  2. Remove the file. Expected: the build passes.
  3. Then `cargo test`, `cargo test-wasm` and both clippy runs: all pass, 0 warnings.
- [ ] **Step 6: Stop for the walk-through; the owner commits.** Suggested message: `core: ship pictures: pictures/ is read at build, each compiled in`.

---

### Task 3: Themes hold sizes and pictures; the look gives them

**Files:**
- Modify: `crates/core/build.rs`:
  - `generate` and `check_values` read `Setting`, not `Rgba`;
  - `code` writes `Setting` defaults and one id type per kind;
  - `shipped` passes the picture names.
- Modify: `crates/core/src/lib.rs`: `Token.defaults: &'static [Setting]`; `ColourToken`, `SizeToken`, `PictureToken`.
- Modify: `crates/core/src/theme.rs`:
  - `values: Vec<Vec<Option<Setting>>>`;
  - `Value { setting: Setting, from_theme: bool }`;
  - `check` reads by kind;
  - `to_tree` and `defaults` write `Setting::to_text`.
- Modify: `crates/core/src/look.rs`: `color`, `size`, `picture`.
- Modify: `themes/default/theme.toml`: the new tokens, below.
- Modify: `themes/cat/theme.md`: its picture and glass.
- Modify: `crates/app/src/bridge.rs`: `BRIDGE: &[(Setter, ColourToken)]`; the library's `radius` and `radius_lg`.
- Modify: `crates/app/src/tools.rs`: the struct `Colour` becomes `TokenValue`. Its field docs say a colour, a size or a picture. The fields (`variation`, `token`, `value`) are unchanged, so the tool's shape is too.

**Interfaces:**
- Consumes: `Setting` (Task 1); `PICTURE_NAMES`, and the leaked names in the build (Task 2).
- Produces in `lib.rs`:
  - `pub struct ColourToken(pub TokenId);`, `pub struct SizeToken(pub TokenId);`, `pub struct PictureToken(pub TokenId);`, each `Clone, Copy, Debug, PartialEq, Eq`.
  - The build writes each `id::…` constant with its kind's type, e.g. `pub const RADIUS_MD: SizeToken = SizeToken(TokenId(n));`.
- Produces in `look.rs`:
  ```rust
  pub fn color(&self, token: ColourToken) -> Rgba;
  pub fn size(&self, token: SizeToken) -> f32;
  pub fn picture(&self, token: PictureToken) -> Option<&'static str>;
  ```
  The kind is guaranteed by the build. A mismatch is `unreachable!`, with a comment saying why it cannot happen.
- Produces in `theme.rs`: `pub fn value(&self, token: TokenId, variation: usize) -> Value`, with `Value { setting, from_theme }`.
- Default-theme rule: the first variation's value fixes a token's kind. Every other variation is read with `read_like` and stops the build on a mismatch, e.g. `[dark] radius-md = "#FFFFFF": not a size (a number, 0 or more)`.

The new tokens. `[about]` text in quotes; values given as light / dark:

| Token | About | Light | Dark |
|---|---|---|---|
| `color-glass` | "Glass tint; its alpha is how clear the glass is" | `#FFFFFF8C` | `#1C1C1E8C` |
| `color-glass-edge` | "The rim of glass, where light catches it" | `#FFFFFFB3` | `#FFFFFF1F` |
| `space-inset-sm` / `-md` / `-lg` | "Padding inside a small / medium / large surface (px)" | 8 / 12 / 16 | same |
| `space-gap-sm` / `-md` / `-lg` | "Space between children of a small / medium / large surface (px)" | 4 / 8 / 12 | same |
| `radius-sm` / `-md` / `-lg` | "Corners of a small / medium / large surface (px)" | 6 / 12 / 18 | same |
| `glass-blur` | "How soft glass is: the blur, in hundredths of the picture's width" | 2.5 | 2.5 |
| `picture-canvas` | "The picture behind everything: a picture's name, or none" | `none` | `none` |

Cat (`themes/cat/theme.md`) adds:
- light: `picture-canvas: pebbles-light`, `color-glass: #FFFAF38C`, `color-glass-edge: #FFFFFFB3`;
- dark: `picture-canvas: pebbles-dark`, `color-glass: #2A201A8C`, `color-glass-edge: #FFE9D026`.

- [ ] **Step 1: Write the failing tests.**

In `theme.rs`, adapt the existing tests:
- `.rgba` becomes `.setting`;
- `Value { rgba: …` becomes `Value { setting: Setting::Colour(…), …`;
- `id::X` becomes `id::X.0` where `value` takes a `TokenId`.

Then add:

```rust
#[test]
fn a_theme_sets_sizes_and_pictures_as_it_sets_colours() {
    let theme = Theme::from_file(
        "theme.toml",
        r##"
        name = "Test"
        [dark]
        radius-md = 20
        glass-blur = "soft"
        picture-canvas = "beach"
        "##,
    )
    .unwrap();
    assert_eq!(theme.value(id::RADIUS_MD.0, dark()), Value { setting: Setting::Size(20.0), from_theme: true });
    assert_eq!(
        theme.notes,
        [
            "[dark] glass-blur = \"soft\": not a size (a number, 0 or more)",
            "[dark] picture-canvas = \"beach\": not a picture this app ships (none, pebbles-dark, pebbles-light)",
        ]
    );
}

#[test]
fn cat_shows_its_pictures() {
    let cat = Theme::built_in().into_iter().find(|theme| theme.name == "Cat").unwrap();
    let light = VARIATIONS.iter().position(|&v| v == "light").unwrap();
    assert_eq!(cat.value(id::PICTURE_CANVAS.0, light).setting, Setting::Picture(Some("pebbles-light")));
    assert_eq!(cat.value(id::PICTURE_CANVAS.0, dark()).setting, Setting::Picture(Some("pebbles-dark")));
}
```

In `look.rs`:

```rust
#[test]
fn a_look_gives_sizes_and_pictures() {
    let cat = Theme::built_in().into_iter().find(|theme| theme.name == "Cat").unwrap();
    let (look, _) = Look::new(vec![Theme::default_theme(), cat])
        .with_preferences(&preferring(Some("Cat"), Some("dark"), None), &fonts());
    assert_eq!(look.size(id::RADIUS_MD), 12.0);
    assert_eq!(look.picture(id::PICTURE_CANVAS), Some("pebbles-dark"));
    let (plain, _) = two_themes().with_preferences(&Preferences::default(), &fonts());
    assert_eq!(plain.picture(id::PICTURE_CANVAS), None);
}
```

In `tools.rs`, a test in the style of `the_tools_refuse_what_they_cannot_do`:

```rust
#[test]
fn set_values_takes_sizes_and_pictures() {
    // a temp Files store; create_theme "Ocean", format "toml"
    assert_eq!(
        call("set_values", json!({ "theme": "Ocean", "values": [
            { "variation": "dark", "token": "radius-md", "value": "20" },
            { "variation": "dark", "token": "picture-canvas", "value": "pebbles-dark" },
        ] })),
        Ok("Ocean: 2 values set".to_string())
    );
    assert_eq!(
        call("set_values", json!({ "theme": "Ocean", "values": [
            { "variation": "dark", "token": "radius-md", "value": "wide" },
        ] })),
        Err("[dark] radius-md = \"wide\": not a size (a number, 0 or more)".to_string())
    );
}
```

- [ ] **Step 2:** `cargo test`: fails to compile (no `SizeToken`, no `Setting` in `Value`, no `id::RADIUS_MD`).
- [ ] **Step 3: Implement the build, theme, look, bridge and tools changes**, with the default-theme and Cat values above.
  - The bridge:
    - `theme.radius = px(look.size(id::RADIUS_SM))`;
    - `theme.radius_lg = px(look.size(id::RADIUS_MD))`;
    - one line of comment: the library's controls follow our corners, while their padding stays the library's.
  - In `tools.rs`, the `create_theme` doc says "sets no value yet", not "no colour".
  - The comment heading `themes/default/theme.toml` lists the three kinds and how each is written.
- [ ] **Step 4:**
  - `cargo test`, `cargo test-wasm`, `cargo test-browser` and both clippy runs: all pass, 0 warnings.
  - Check the kind rule by hand: set `radius-md = "#FFFFFF"` in `[dark]` of the default theme, then `cargo build -p dry-core`. Expected: the build stops with `[dark] radius-md = "#FFFFFF": not a size (a number, 0 or more)`. Restore the file.
- [ ] **Step 5: Stop for the walk-through; the owner commits.** Suggested message: `core: sizes and pictures are tokens; Cat shows a picture`.

---

### Task 4: The canvas: a picture and its frosted copy

**Files:**
- Modify: root `Cargo.toml` (`image`, per Global Constraints), `crates/app/Cargo.toml` (`image.workspace = true`)
- Create: `crates/app/src/canvas.rs`
- Modify: `crates/app/src/main.rs` (`mod canvas;`; `reload` makes, keeps or clears the canvas)
- Modify: `crates/app/src/view.rs` (the picture layer under scrolling content)

**Interfaces:**
- Consumes: `look.picture(id::PICTURE_CANVAS)`, `look.size(id::GLASS_BLUR)` (Task 3); `dry_core::picture(name)` (Task 2).
- Produces in `canvas.rs`:
  ```rust
  /// The picture behind everything, and its frosted copy, ready to draw.
  pub struct Canvas {
      pub picture: &'static str,
      pub blur: f32,
      /// The picture's size: both layers are cover-fitted with it, so they line up.
      pub size: gpui::Size<gpui::DevicePixels>,
      pub sharp: Arc<RenderImage>,
      pub frosted: Arc<RenderImage>,
  }
  pub struct CurrentCanvas(pub Option<Canvas>);   // impl Global
  pub enum Next { Keep, Clear, Make(&'static str, f32) }

  impl Canvas {
      /// Decode `bytes`; the frosted copy is at most 640 px wide, blurred by
      /// `blur` hundredths of its width (`DynamicImage::fast_blur`). Both in BGRA.
      pub fn make(picture: &'static str, bytes: &[u8], blur: f32) -> Result<Canvas, String>;
      /// Where the picture lies: cover-fitted to the whole window (origin 0, 0),
      /// with `ObjectFit::Cover.get_bounds` and `self.size`.
      pub fn bounds(&self, viewport: gpui::Size<Pixels>) -> Bounds<Pixels>;
  }
  /// What `reload` does with the canvas, given the current one and what the look wants.
  pub fn next(current: Option<&Canvas>, wanted: Option<(&'static str, f32)>) -> Next;
  ```
- `reload` (in `main.rs`):
  1. `wanted` comes from the look.
  2. `Keep` changes nothing.
  3. `Make` builds a new canvas. On `Err`, it reports `picture <name>: <why>` and sets `None`.
  4. `Make` or `Clear` drops the old canvas's `sharp` and `frosted` with `window.drop_image(...)` in every window (`cx.windows()`, then `update`).
  5. It sets `CurrentCanvas`.

- [ ] **Step 1: Write the failing tests** in `canvas.rs`, desktop only (`#[cfg(all(test, not(target_family = "wasm")))]`):
  - Each test makes its pictures with `image` (`RgbaImage` encoded to PNG bytes).
  - A helper `pixel(image: &RenderImage, x, y) -> [u8; 4]` reads `as_bytes(0)` at `(y * width + x) * 4`.

```rust
#[test]
fn a_picture_gives_a_sharp_and_a_frosted_copy() {
    // 64×32: the left half black, the right half white.
    let canvas = Canvas::make("test", &half_black_png(64, 32), 10.0).unwrap();
    assert_eq!(canvas.size, size(DevicePixels(64), DevicePixels(32)));
    assert_eq!(canvas.frosted.size(0), size(DevicePixels(64), DevicePixels(32)));
    // At the edge the frosted copy is grey: the blur crossed it.
    let [b, ..] = pixel(&canvas.frosted, 32, 16);
    assert!(b > 0 && b < 255, "{b}");
}

#[test]
fn a_wide_picture_is_frosted_at_640_px() {
    let canvas = Canvas::make("wide", &half_black_png(1280, 20), 2.5).unwrap();
    assert_eq!(canvas.frosted.size(0), size(DevicePixels(640), DevicePixels(10)));
}

#[test]
fn pixels_are_kept_blue_green_red_alpha_as_gpui_draws_them() {
    let canvas = Canvas::make("red", &one_colour_png(1, 1, [255, 0, 0, 255]), 2.5).unwrap();
    assert_eq!(pixel(&canvas.sharp, 0, 0), [0, 0, 255, 255]);
}

#[test]
fn bytes_that_are_not_a_picture_are_refused() {
    let problem = Canvas::make("broken", b"not a picture", 2.5).unwrap_err();
    assert!(problem.starts_with("broken: cannot be read"), "{problem}");
}

#[test]
fn every_shipped_picture_can_be_read() {
    for &(name, bytes) in dry_core::PICTURES {
        Canvas::make(name, bytes, 2.5).unwrap();
    }
}

#[test]
fn the_canvas_is_made_again_only_when_its_picture_or_blur_changes() {
    let made = Canvas::make("a", &half_black_png(8, 8), 2.5).unwrap();
    assert!(matches!(next(None, None), Next::Keep));
    assert!(matches!(next(Some(&made), Some(("a", 2.5))), Next::Keep));
    // A float is compared with a guard: literal float patterns are not
    // something to lean on.
    assert!(matches!(next(Some(&made), Some(("a", 3.0))), Next::Make("a", blur) if blur == 3.0));
    assert!(matches!(next(Some(&made), Some(("b", 2.5))), Next::Make("b", blur) if blur == 2.5));
    assert!(matches!(next(Some(&made), None), Next::Clear));
    assert!(matches!(next(None, Some(("a", 2.5))), Next::Make("a", blur) if blur == 2.5));
}
```

Plus one browser test (`#[cfg(all(test, target_family = "wasm"))]`, `wasm_bindgen_test`):

```rust
#[wasm_bindgen_test]
fn every_shipped_picture_is_made_in_the_browser() {
    // js_sys through wasm_bindgen_futures' re-export, as the app already does.
    use wasm_bindgen_futures::js_sys::Date;
    for &(name, bytes) in dry_core::PICTURES {
        let start = Date::now();
        Canvas::make(name, bytes, 2.5).unwrap();
        // The slow case the spec asks to measure: decoding and blurring in wasm.
        wasm_bindgen_test::console_log!("{name}: made in {} ms", Date::now() - start);
    }
}
```

- [ ] **Step 2:** `cargo test -p dry canvas`: fails to compile (no module).
- [ ] **Step 3: Add `image`, and implement `canvas.rs`.**
  - Decode with `image::load_from_memory`, then `into_rgba8`.
  - The frosted copy: `imageops::resize` with `FilterType::Triangle` to at most 640 px wide (aspect kept), then `fast_blur(blur / 100 × frosted width)`.
  - Swap R and B in both, as GPUI's own decoder does (`pixel.swap(0, 2)`), then `RenderImage::new(SmallVec::from_elem(Frame::new(buffer), 1))`.
- [ ] **Step 4: Wire `reload`, and draw the canvas in `view.rs`.**
  - The root is a `div().size_full().relative().bg(body)` with:
    - **The picture layer:** a `gpui::canvas` filling the root. Its paint calls `window.paint_image(bounds, canvas.bounds(window.viewport_size()), Corners::default(), sharp, 0, false)`. With no canvas there is no layer.
    - **The content:** today's column, made `.id("content").absolute().inset_0().overflow_y_scroll()`, keeping `pt(44)`, `px_6`, `gap_3`.
- [ ] **Step 5:**
  - `cargo test -p dry canvas`: 6 pass.
  - `cargo test-browser`: the new test passes. Its output shows each picture's time. Expected: under 200 ms each; write the numbers in the walk-through.
  - Then all checks and both clippy runs: all pass, 0 warnings.
- [ ] **Step 6: A live check on the desktop, with a scratch copy of state.**
  1. `cp -R state $SCRATCH/glass/`
  2. From `$SCRATCH/glass`: `target/debug/dry --call set_preferences '{"theme":"Cat","variation":"dark"}'`
  3. Run the app from `$SCRATCH/glass` and take a screenshot. Expected: the pebbles picture fills the window under the card.
  4. Close only that pid.
- [ ] **Step 7: Stop for the walk-through; the owner commits.** Suggested message: `app: the canvas: a theme's picture behind the page, and its frosted copy`.

---

### Task 5: The card is frosted glass

**Files:**
- Create: `crates/app/src/glass.rs`
- Modify: `crates/app/src/main.rs` (`mod glass;`)
- Modify: `crates/app/src/components/card/mod.rs` (a glass surface, with a `size`)
- Modify: `crates/app/src/components/mod.rs` (the card test)

**Interfaces:**
- Consumes: `CurrentCanvas`, `Canvas::bounds` (Task 4); `ColourToken`/`SizeToken` ids, `look.color`, `look.size` (Task 3).
- Produces in `glass.rs`:
  ```rust
  /// How big a component is; picks its padding, gap and corners.
  #[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, JsonSchema)]
  #[serde(rename_all = "lowercase")]
  pub enum ComponentSize { Sm, #[default] Md, Lg }
  impl ComponentSize {
      pub fn inset(self) -> SizeToken;   // SPACE_INSET_SM/MD/LG
      pub fn gap(self) -> SizeToken;     // SPACE_GAP_SM/MD/LG
      pub fn radius(self) -> SizeToken;  // RADIUS_SM/MD/LG
  }
  /// A glass surface: a column with the size's padding, gap and corners,
  /// a shadow, and the glass painted under its children.
  pub fn surface(size: ComponentSize, cx: &App) -> Div;
  ```
- Paint order:
  1. **Shadow:** the `Div`'s own `BoxShadow`: `color-shadow`, offset (0, 8), blur 24, spread 0.
  2. **Glass layer:** a first child, `gpui::canvas(...).absolute().inset_0()`. In its paint, in order:
     - the base: `window.paint_image(bounds, canvas.bounds(window.viewport_size()), radii, frosted, 0, false)`, or, with no canvas, a `paint_quad` filled with `color-background-body`;
     - the tint `color-glass`, with a 1 px border in `color-glass-edge`, one rounded `paint_quad`.
  3. **The children** come after.
  - The closure captures only values read before (an `Arc` clone, colours, the radius): no state.

- [ ] **Step 1: Write the failing tests.**

In `glass.rs`:

```rust
#[test]
fn each_size_picks_its_own_tokens() {
    assert_eq!(
        [ComponentSize::Sm, ComponentSize::Md, ComponentSize::Lg].map(|s| (s.inset(), s.gap(), s.radius())),
        [
            (id::SPACE_INSET_SM, id::SPACE_GAP_SM, id::RADIUS_SM),
            (id::SPACE_INSET_MD, id::SPACE_GAP_MD, id::RADIUS_MD),
            (id::SPACE_INSET_LG, id::SPACE_GAP_LG, id::RADIUS_LG),
        ]
    );
    assert_eq!(ComponentSize::default(), ComponentSize::Md);
}
```

In `components/mod.rs`, extend `a_card_takes_text_and_maybe_a_title`:

```rust
assert_eq!(card.check(&data(&[("text", "Big."), ("size", "lg")])), Ok(()));
assert_eq!(
    card.check(&data(&[("text", "Huge."), ("size", "xl")])),
    Err("card: unknown variant `xl`, expected one of `sm`, `md`, `lg`".to_string())
);
```

- [ ] **Step 2:** `cargo test -p dry`: fails to compile (no `glass`).
- [ ] **Step 3: Implement `glass.rs`, and the card.**
  - The card gains `/// How big it is: sm, md or lg (md when left out); it picks the padding, gap and corners.` `#[serde(default)] size: ComponentSize`.
  - `draw` becomes `glass::surface(self.size, cx)` with the title and text as children, in today's colours.
  - Remove `GroupBox`, and its comment, from the card.
- [ ] **Step 4:** `cargo test`, `cargo test-wasm`, `cargo test-browser` and both clippy runs: all pass, 0 warnings.
- [ ] **Step 5: Live checks.** For each, take a screenshot.
  1. **Desktop**, the scratch state from Task 4, Cat dark, with the one card: frosted glass, rounded, with a rim; the pebbles blur through it.
  2. **Browser**, `trunk serve` on 8095 in the browser pane:
     - Time the switch: `const t = performance.now(); await dry.call('set_preferences', JSON.stringify({ theme: 'Cat', variation: 'dark' })); performance.now() - t`. Expected: under 300 ms. Write the number in the walk-through.
     - Place 8 cards with `dry.call('place_component', …)` (sizes sm, md, lg), so the content scrolls. Then:
       - scroll halfway and take a screenshot: each card's frosted piece lines up with the picture around it, and a card cut by the top edge is cut cleanly;
       - resize the pane: still aligned;
       - set `variation: light`: the light picture and tints show.
     - Switch Cat ↔ Default five times: no console errors; Default shows glass over the body colour.
  3. Close the server and any window you started (your pids only).
- [ ] **Step 6: Stop for the walk-through; the owner commits.** Suggested message: `app: the card is frosted glass over the canvas, in three sizes`.
