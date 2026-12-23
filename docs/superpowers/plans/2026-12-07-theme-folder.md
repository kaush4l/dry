# A Theme Travels as Its Folder Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A theme is its folder: its values and its pictures live together, one `save_theme` tool makes or changes one, and `share_theme` gives the whole folder as one JSON value that `save_theme` takes back.

**Architecture:** The core stops knowing a global list of pictures: a picture value is a checked name (`PictureName`, a small fixed value), and each theme says which pictures its values name. The build compiles each shipped theme's pictures in from its own folder. Stores learn to keep bytes beside documents. The tools read and write a theme's folder as one JSON value with base64 pictures. The app takes the shown picture's bytes from the shown theme's folder: compiled in for a shipped theme, from the store for a kept one.

**Tech Stack:** Rust; the `dry-core` build script; `rusqlite` (a second table); `base64` 0.22.1 (already in `Cargo.lock`); GPUI `gpui-pre` 0.3.12, for the background only.

**Spec:** `docs/superpowers/specs/2026-12-06-skeleton-design.md`, section "A theme travels as its folder (owner, 2026-12-07)". It replaces "Pictures the app ships", the tools `create_theme` and `set_values`, and the call "Kept themes name only shipped pictures for now".

## Global Constraints

- The JSON a share gives and `save_theme` takes, exactly: `{ "name", "format"?, "values": [{ "variation", "token", "value" }], "pictures": { "<file name>": "<the file's bytes in base64>" } }`. No other key. When saving, `values` and `pictures` may be left out.
- Tools, in name order, five: `list_components`, `place_component`, `save_theme`, `set_preferences`, `share_theme`.
- Picture rules, from one source (`setting.rs`), for the build and for a save: `.jpg`, `.jpeg` or `.png`; the name before the extension is lower-case letters, digits and dashes, starting with a letter, at most 32; at most 1 MB (`1_000_000` bytes).
- A folder holds only the pictures its values name. The default theme names no picture: it is every theme's fallback, and a picture is only ever looked up in the shown theme's own folder. The build stops if the default names one.
- A share holds only the values the theme sets. Shipped themes can be shared; saving under a shipped theme's name is refused.
- All or nothing on save: every problem is collected, one line each, joined by `\n`, and nothing is written. Writes then go in this order: the pictures given, then the values file, then removals. A failure part-way never leaves a values file naming a picture that is gone.
- `base64 = "0.22.1"` in the root `[workspace.dependencies]`, with a comment saying it is already in `Cargo.lock` through GPUI's own dependencies. `cargo build --offline` must succeed, and `git diff Cargo.lock` adds only that edge.
- The owner's standard (`~/Downloads/Dev/leetcode-export/STANDARD.md`): no state in closures or statics; guard clauses; never kill the app (no `unwrap`/`expect` on a path the running app takes; the build script may stop); comments say why; tests now.
- Both targets clean: `cargo clippy --workspace --all-targets` and `cargo clippy -p dry --target wasm32-unknown-unknown`, zero warnings; `trunk build` succeeds. Do not run `cargo fmt`.
- Never touch `state/` or `docs/wick-*`. The desktop's `--call` acts on the real `state/`: never run it. Browser checks run on port 8095 only.
- Commits: the owner commits, or says Claude may. Never push.
- Comments and docs read like the existing files: plain words, short sentences, the why.

## Review Focus

1. **A picture file name that tries to leave the folder** (`../x.jpg`, `a/b.png`, `.hidden.jpg`): refused on save by the name rule, before any path is built. Pinned in Task 1 (`a_picture_name_is_a_small_checked_value`) and in Task 3's refusal list.
2. **A kept theme edited by hand to name a picture its folder lacks:** the app starts, the page shows no picture, and a note says why. Pinned in Task 4 (`the_shown_picture_comes_from_its_theme_folder`).
3. **Saving the theme on screen with new bytes under the same picture name:** the next reload shows the new picture. Pinned in Task 4 (`next` remakes when only the bytes differ).
4. **A save that fails part-way:** the theme kept before is still whole: its values file, and every picture it names. Pinned in Task 3 (`a_save_that_fails_part_way_leaves_the_old_theme_whole`).
5. **A share from a database fed into files (no `format`):** it is kept as `theme.md` and reads back the same. Pinned in Task 3's round trip.

---

### Task 1: The core: picture names, pictures per theme

**Files:**
- Modify: `crates/core/src/setting.rs` (`PictureName`; `Setting::Picture(Option<PictureName>)`; `read_default`/`read_like` lose the `pictures` parameter)
- Modify: `crates/core/src/theme.rs` (`check` reads without a picture list; `Theme::pictures`; `built_in` reads `Shipped`)
- Modify: `crates/core/src/look.rs` (`picture` returns `Option<PictureName>`)
- Modify: `crates/core/src/lib.rs` (`Shipped`; `shipped_pictures`; drop `picture`, `PICTURE_NAMES`, `PICTURES`; re-export `PictureName`, `MOST_PICTURE_BYTES`)
- Modify: `crates/core/build.rs` (module doc; pictures per theme folder; `SHIPPED` as `&[Shipped]`; the root `PICTURES` and the leak go)
- Move: `pictures/pebbles-dark.jpg`, `pictures/pebbles-light.jpg` → `themes/cat/` (`git mv`); the root `pictures/` goes
- Modify: `themes/default/theme.toml` (line 11's comment: a picture is a file in the theme's own folder)
- Modify: `crates/app/src/background.rs` (just enough to compile: the name is a `PictureName`; the bytes come from `dry_core::shipped_pictures(&look.current().name)`. Task 4 replaces this.)

**Interfaces:**
- Produces (in `dry_core`):
  - `#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub struct PictureName`, holding at most 32 bytes inline (no heap, `Copy`); `PictureName::new(text: &str) -> Result<PictureName, String>`; `PictureName::from_file(file_name: &str) -> Result<PictureName, String>`; `PictureName::as_str(&self) -> &str`; `impl Display`.
  - `pub const MOST_PICTURE_BYTES: u64 = 1_000_000;`
  - `Setting::Picture(Option<PictureName>)`; `Setting::read_default(text: &str) -> Result<Setting, String>`; `Setting::read_like(self, text: &str) -> Result<Setting, String>`.
  - `Theme::pictures(&self) -> Vec<PictureName>`: every picture its own values name, in both variations, each once, in name order.
  - `pub struct Shipped { pub name: &'static str, pub file_name: &'static str, pub text: &'static str, pub pictures: &'static [(&'static str, &'static [u8])] }` (each picture: its file name, its bytes); `pub const SHIPPED: &[Shipped]` (generated).
  - `pub fn shipped_pictures(theme: &str) -> &'static [(&'static str, &'static [u8])]`: the pictures of the shipped theme whose name is `theme` (compared with `plain`); empty for the default theme and for any other name.
  - `Look::picture(&self, token: PictureToken) -> Option<PictureName>`.
- Exact copy: `PictureName::new` refuses with `not a picture's name (lower-case letters, digits and dashes, at most 32)`; `from_file` refuses with `{file}: not a picture (.jpg, .jpeg or .png)` or `{file}: not a picture's name (lower-case letters, digits and dashes, at most 32)`; `read_like` on a picture refuses with `not a picture's name (lower-case letters, digits and dashes, at most 32), or none`.

- [ ] **Step 1: Write the failing tests**

In `setting.rs` tests (the `PICTURES` constant goes, and the argument with it):

```rust
#[test]
fn a_picture_name_is_a_small_checked_value() {
    let name = PictureName::new("pebbles-light").unwrap();
    assert_eq!(name.as_str(), "pebbles-light");
    assert!(PictureName::new(&"a".repeat(32)).is_ok());
    let refused = Err("not a picture's name (lower-case letters, digits and dashes, at most 32)".to_string());
    for wrong in [&"a".repeat(33), "", "Beach", "1st", "sea_side", "../x", "a/b", ".hidden"] {
        assert_eq!(PictureName::new(wrong), refused, "{wrong:?}");
    }
    assert_eq!(PictureName::from_file("pebbles-light.jpg"), Ok(name));
    assert_eq!(PictureName::from_file("notes.txt"), Err("notes.txt: not a picture (.jpg, .jpeg or .png)".to_string()));
    assert_eq!(
        PictureName::from_file("../x.jpg"),
        Err("../x.jpg: not a picture's name (lower-case letters, digits and dashes, at most 32)".to_string())
    );
}
```

In the existing tests: `Setting::read_default("pebbles-dark")` is `Ok(Setting::Picture(Some(PictureName::new("pebbles-dark").unwrap())))`; `read_default("beach")` is now `Ok(Picture(Some(beach)))`; `read_default("Beach")` and `Setting::Picture(None).read_like("12")` are `Err("not a picture's name (lower-case letters, digits and dashes, at most 32), or none")`.

In `theme.rs` tests:

```rust
#[test]
fn a_theme_names_its_own_pictures() {
    let themes = Theme::built_in();
    let names = |theme: &Theme| theme.pictures().iter().map(|name| name.to_string()).collect::<Vec<_>>();
    let cat = themes.iter().find(|theme| theme.name == "Cat").unwrap();
    assert_eq!(names(cat), ["pebbles-dark", "pebbles-light"]);
    assert!(names(&themes[0]).is_empty());
}
```

Update `a_theme_sets_sizes_and_pictures_as_it_sets_colours` (line ~370) to expect the new refusal, for `"Beach"`.

In `lib.rs`, replace `the_app_ships_its_pictures`:

```rust
#[test]
fn each_shipped_theme_carries_exactly_the_pictures_it_names() {
    for theme in Theme::built_in() {
        let mut carried: Vec<String> = shipped_pictures(&theme.name)
            .iter()
            .map(|&(file, bytes)| {
                assert!(!bytes.is_empty() && bytes.len() as u64 <= MOST_PICTURE_BYTES, "{file}");
                PictureName::from_file(file).unwrap().to_string()
            })
            .collect();
        carried.sort();
        let named: Vec<String> = theme.pictures().iter().map(|name| name.to_string()).collect();
        assert_eq!(carried, named, "{}", theme.name);
    }
    let files: Vec<&str> = shipped_pictures("cat").iter().map(|&(file, _)| file).collect();
    assert_eq!(files, ["pebbles-dark.jpg", "pebbles-light.jpg"]);
    assert!(shipped_pictures("Nowhere").is_empty());
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p dry-core 2>&1 | tail -20`
Expected: does not compile (`PictureName`, `shipped_pictures`, `MOST_PICTURE_BYTES` not found).

- [ ] **Step 3: Implement**

- `setting.rs`: `PictureName` as in Interfaces; `from_file` splits on the last `.`, checks the extension, then calls `new` on the stem. `read_like` for a picture: `none`, or `PictureName::new`.
- `theme.rs`: `check` calls `read_like(value)`; `Theme::pictures` as in Interfaces; `built_in` reads `shipped.file_name` and `shipped.text`.
- `build.rs`: the module doc says pictures live in their theme's folder. Each theme folder is read for pictures: every file in it except `theme.*` and hidden files must pass `PictureName::from_file` and `MOST_PICTURE_BYTES`, one file per name, and its names must be exactly the ones the theme's checked values name. Each problem names the file as `themes/<folder>/<file>`, and the build stops listing them all, as it does today. The default folder holds no picture and its values name none. `SHIPPED` is written as `&[Shipped]`, each with its `include_bytes!` pictures in file name order. `setting_code` never sees `Picture(Some(_))`, since the default names none.
- `lib.rs`: `Shipped` (documented), `shipped_pictures`, `pub use setting::{PictureName, MOST_PICTURE_BYTES}`.
- `git mv pictures/pebbles-dark.jpg pictures/pebbles-light.jpg themes/cat/`.
- `background.rs`: the compile fix only, as in Files.

- [ ] **Step 4: Run the tests, then the build's own stops**

Run: `cargo test -p dry-core 2>&1 | tail -5 && cargo test -p dry 2>&1 | tail -5`
Expected: both `test result: ok`.

Then each stop, one at a time, each undone:
- `cp themes/cat/pebbles-dark.jpg themes/cat/stray.jpg; cargo build -p dry-core 2>&1 | grep stray; rm themes/cat/stray.jpg`
  Expected: a line naming `themes/cat/stray.jpg` (no value names it).
- `sed -i '' 's/picture-background: pebbles-light/picture-background: beach/' themes/cat/theme.md; cargo build -p dry-core 2>&1 | grep beach; git checkout themes/cat/theme.md`
  Expected: a line naming `beach` (not in the folder).

- [ ] **Step 5: Clippy both targets**

Run: `cargo clippy --workspace --all-targets 2>&1 | tail -3 && cargo clippy -p dry --target wasm32-unknown-unknown 2>&1 | tail -3`
Expected: `Finished`, no `warning`.

- [ ] **Step 6: Commit (when the owner allows)**

```bash
git add crates/core crates/app/src/background.rs themes pictures
git commit -m "core: a theme's pictures live in its own folder, named by a small checked value"
```

---

### Task 2: Stores keep bytes

**Files:**
- Modify: `crates/app/src/store/mod.rs` (four methods on `Store`; a shared test)
- Modify: `crates/app/src/store/files.rs`, `crates/app/src/store/sqlite.rs`, `crates/app/src/store/saved.rs`
- Modify: `crates/app/src/state.rs` (`copy` carries each theme's pictures)

**Interfaces:**
- Consumes: `dry_core::readable` (is a file name a document's), `PictureName::from_file` (Task 1).
- Produces, on `trait Store`:
  - `fn read_bytes(&self, name: &str) -> Result<Option<Vec<u8>>, String>;` (`name` is a path with its extension, e.g. `themes/cat/pebbles-dark.jpg`; `Ok(None)` when none is kept)
  - `fn write_bytes(&self, name: &str, bytes: &[u8]) -> Result<(), String>;` (made, or replaced whole)
  - `fn remove_bytes(&self, name: &str) -> Result<(), String>;` (`Ok` when none is kept)
  - `fn files(&self, folder: &str) -> Vec<String>;` (the file name of every file of bytes in `folder`, in name order; never a document, a folder or a hidden file)
- Files: `write_bytes` writes `<file>.next` and then renames it, as `write` does. `files` skips the names `readable` accepts.
- Sqlite: a second table, made beside the first: `CREATE TABLE IF NOT EXISTS files (name TEXT PRIMARY KEY, bytes BLOB NOT NULL) STRICT`.
- Saved: each method passes to its database; `write_bytes` and `remove_bytes` then `mark_unsaved`.
- `state::copy` also copies, for each theme folder, every file `files` lists that passes `PictureName::from_file`; its count counts those files too.

- [ ] **Step 1: Write the failing tests**

In `store/mod.rs`:

```rust
#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;

    #[test]
    fn both_stores_keep_bytes_beside_documents() {
        let root = std::env::temp_dir().join(format!("dry-bytes-{}", std::process::id()));
        let files = Files::new(&root);
        let database = Sqlite::in_memory();
        for store in [&files as &dyn Store, &database] {
            store.write("themes/cat/theme", None, &serde_json::json!({ "name": "Cat" }), &Value::Null).unwrap();
            assert_eq!(store.read_bytes("themes/cat/sea.jpg"), Ok(None));
            store.write_bytes("themes/cat/sea.jpg", b"one").unwrap();
            store.write_bytes("themes/cat/sea.jpg", b"two").unwrap();
            assert_eq!(store.read_bytes("themes/cat/sea.jpg"), Ok(Some(b"two".to_vec())));
            assert_eq!(store.files("themes/cat"), ["sea.jpg"]);
            store.remove_bytes("themes/cat/sea.jpg").unwrap();
            store.remove_bytes("themes/cat/sea.jpg").unwrap();
            assert_eq!(store.read_bytes("themes/cat/sea.jpg"), Ok(None));
            assert!(store.files("themes/cat").is_empty());
        }
        std::fs::remove_dir_all(&root).unwrap();
    }
}
```

In `sqlite.rs`: `a_database_as_bytes_keeps_its_files` (write bytes, `bytes()`, `from_bytes`, read them back the same). In `saved.rs`: `a_written_file_marks_the_database_unsaved`, beside `a_write_gives_its_bytes_once`, once with `write_bytes` and once with `remove_bytes`. In `state.rs`: `fill` also writes `themes/<folder>/sea.jpg`, and `a_database_keeps_what_files_keep_and_both_copy_into_the_other` asserts that each copy holds the same bytes.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p dry store 2>&1 | tail -10`
Expected: does not compile (no method `write_bytes` on `Store`).

- [ ] **Step 3: Implement the four methods in each store, and the copy**

As in Interfaces.

- [ ] **Step 4: Run the tests**

Run: `cargo test -p dry 2>&1 | tail -5`
Expected: `test result: ok`.

- [ ] **Step 5: Clippy both targets** (as in Task 1 Step 5)

- [ ] **Step 6: Commit (when the owner allows)**

```bash
git add crates/app/src/store crates/app/src/state.rs
git commit -m "app: stores keep bytes beside documents, and a copy carries them"
```

---

### Task 3: The tools: `save_theme` and `share_theme`

**Files:**
- Modify: `Cargo.toml` (root: `base64 = "0.22.1"`, with its why), `crates/app/Cargo.toml` (`base64.workspace = true`)
- Modify: `crates/app/src/tools.rs` (`save_theme`; `share_theme` returns JSON; `create_theme` and `set_values` go; `TokenValue` is also `Serialize`; `set_preferences`' docs say `save_theme`)

**Interfaces:**
- Consumes: Task 1 (`PictureName`, `MOST_PICTURE_BYTES`, `Theme::pictures`, `shipped_pictures`, `SHIPPED`); Task 2 (`read_bytes`, `write_bytes`, `remove_bytes`, `files`).
- `save_theme(store, name: String, format: Option<String>, values: Option<Vec<TokenValue>>, pictures: Option<BTreeMap<String, String>>)`, in this order:
  1. `folder_for(&name)?`. Its refusal for a shipped name becomes `{name}: a theme the app ships; save it under another name`.
  2. A given `format` is checked with `readable`, as `create_theme` did.
  3. The kept theme if there is one (through `changeable`, so one with anything unreadable is refused, as today), else `Theme::new(&name)`. A given `format` other than the kept one is refused: `{name}: kept as {kept}; a theme's format is set when it is made`. The name given becomes the theme's name.
  4. Every problem is collected: the values (`set_values`' own lines); each picture (`PictureName::from_file`; base64: `{file}: not base64 ({error})`; size: `{file}: {bytes} bytes; a picture is at most 1 MB`); each picture given that no value names: `{file}: no value in the theme names this picture`; each named picture neither given nor in the folder: `{picture}: named by a value, but not in the theme's folder`.
  5. Any problem: refuse with them all, joined by `\n`; nothing is written.
  6. Write: each picture given; the values file (`state::write`, with `format`); then remove every picture file in the folder that no value names, and every file holding a given picture's name under another extension.
  7. `Ok("{name}: made")` or `Ok("{name}: saved")`.
- `share_theme(store, theme: String) -> Result<String, String>`: a shipped theme by its name (`format`: its file's extension, and none for the default theme; pictures: `shipped_pictures`), else a kept one (`format`: the kept one, left out when the store keeps none; pictures: the folder's files that the theme names). The JSON of Global Constraints, from a `#[derive(Serialize)]` struct whose `format` is skipped when `None`, pretty-printed (`serde_json::to_string_pretty`). Base64 is `base64::engine::general_purpose::STANDARD`.

- [ ] **Step 1: Write the failing tests**

Replace `every_shipped_theme_made_again_by_the_tools_reads_back_the_same` with:

```rust
/// Every theme the app ships, shared and saved again under another name,
/// in files and in a database, reads back the same values and pictures,
/// and shares the same again. A database's share, saved into files, is
/// kept as theme.md.
#[test]
fn every_shipped_theme_shared_and_saved_again_reads_back_the_same() {
    let root = std::env::temp_dir().join(format!("dry-again-{}", std::process::id()));
    let files = Files::new(&root);
    let database = Sqlite::in_memory();
    let without_format = |mut share: Value| {
        share.as_object_mut().expect("a share is an object").remove("format");
        share
    };
    for shipped in Theme::built_in() {
        let mut share: Value = serde_json::from_str(&call(&files, "share_theme", json!({ "theme": shipped.name })).unwrap()).unwrap();
        let name = format!("{} again", shipped.name);
        share["name"] = json!(name);
        for store in [&files as &dyn Store, &database] {
            assert_eq!(call(store, "save_theme", share.clone()).unwrap(), format!("{name}: made"));
            let folder = folder_for(&name).unwrap();
            let (made, _) = state::read_theme(store, &folder).unwrap();
            assert_eq!((made.name.as_str(), made.notes.len()), (name.as_str(), 0));
            assert_eq!(values_of(&made), values_of(&shipped), "{name}");
            for &(file, bytes) in dry_core::shipped_pictures(&shipped.name) {
                assert_eq!(store.read_bytes(&format!("themes/{folder}/{file}")).unwrap().as_deref(), Some(bytes), "{name}: {file}");
            }
            let again: Value = serde_json::from_str(&call(store, "share_theme", json!({ "theme": name })).unwrap()).unwrap();
            assert_eq!(without_format(again), without_format(share.clone()), "{name}");
        }
    }
    let mut moved: Value = serde_json::from_str(&call(&database, "share_theme", json!({ "theme": "Cat again" })).unwrap()).unwrap();
    assert!(moved.get("format").is_none());
    moved["name"] = json!("Cat moved");
    call(&files, "save_theme", moved).unwrap();
    assert!(root.join("themes/cat-moved/theme.md").is_file());
    std::fs::remove_dir_all(&root).unwrap();
}
```

(`values_of`, a theme's tree without its name, becomes a test helper.)

Add:

```rust
#[test]
fn save_theme_makes_then_changes_and_keeps_only_named_pictures() {
    let root = std::env::temp_dir().join(format!("dry-save-{}", std::process::id()));
    let store = Files::new(&root);
    let save = |arguments: Value| call(&store, "save_theme", arguments);
    let sea = base64::engine::general_purpose::STANDARD.encode(b"sea bytes");
    let accent = json!({ "variation": "dark", "token": "color-accent", "value": "#112233" });
    let picture = |value: &str| json!({ "variation": "dark", "token": "picture-background", "value": value });

    assert_eq!(save(json!({ "name": "Ocean", "format": "toml", "values": [accent] })), Ok("Ocean: made".to_string()));
    assert_eq!(save(json!({ "name": "Ocean", "values": [picture("sea")], "pictures": { "sea.png": sea } })), Ok("Ocean: saved".to_string()));
    assert_eq!(store.files("themes/ocean"), ["sea.png"]);
    save(json!({ "name": "Ocean", "pictures": { "sea.jpg": sea } })).unwrap();
    assert_eq!(store.files("themes/ocean"), ["sea.jpg"]);
    save(json!({ "name": "Ocean", "values": [picture("none")] })).unwrap();
    assert!(store.files("themes/ocean").is_empty());
    let (ocean, format) = state::read_theme(&store, "ocean").unwrap();
    assert_eq!(format.as_deref(), Some("toml"));
    assert_eq!(ocean.value(dry_core::id::COLOR_ACCENT.0, 1).setting.to_text(), "#112233");
    std::fs::remove_dir_all(&root).unwrap();
}
```

And `a_save_that_fails_part_way_leaves_the_old_theme_whole`: a test-only `Store` that wraps `Files` and refuses `write` (documents) but passes everything else. Save `Ocean`, naming picture `sea` with its bytes, through plain `Files`; then, through the wrapper, save `Ocean` naming a new picture `reef` with its bytes. Asserts: the save is refused; `Ocean`'s values file still names `sea`; `sea.png` is still there.

In `the_tools_refuse_what_they_cannot_do`, the `create_theme`/`set_values` calls become `save_theme` ones, and these join it, each with its exact line: a name of `"!!!"`; `"Default"` (`Default: a theme the app ships; save it under another name`); format `"yaml"`; the unknown field `folder` (`save_theme: unknown field `folder`, expected one of `name`, `format`, `values`, `pictures``); `color-glow`; `Twice` (two values files); a format change on `Ocean`; pictures `"../x.jpg"`, `"Sea.PNG"` and `"notes.txt"`; `"sea.jpg"` with `"!!"` as its base64; `"sea.jpg"` of 1_000_001 bytes; `"sea.jpg"` that no value names; a value naming `reef`, with no `reef` file; `share_theme` of `"Nowhere"`. After them, no `themes/yaml` (or other refused) folder exists. The tool list test expects the five names of Global Constraints.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p dry tools 2>&1 | tail -10`
Expected: failures, `save_theme: no tool by that name`.

- [ ] **Step 3: Add `base64`; write `save_theme` and the new `share_theme`; remove `create_theme` and `set_values`**

As in Interfaces.

- [ ] **Step 4: Run the tests**

Run: `cargo test -p dry 2>&1 | tail -5 && git diff --stat Cargo.lock`
Expected: `test result: ok`; `Cargo.lock` changes by a line or two (the `"base64 0.22.1"` edge under `dry`).

- [ ] **Step 5: Clippy both targets** (as in Task 1 Step 5)

- [ ] **Step 6: Commit (when the owner allows)**

```bash
git add Cargo.toml Cargo.lock crates/app/Cargo.toml crates/app/src/tools.rs
git commit -m "app: one save_theme makes or changes a theme; a share gives the whole folder"
```

---

### Task 4: The app: the shown picture from its theme's folder

**Files:**
- Modify: `crates/app/src/state.rs` (`Picture`; `picture`; `Loaded.background`)
- Modify: `crates/app/src/background.rs` (made from a `Picture`; remembers a hash of its bytes)
- Modify: `crates/app/src/main.rs` (`reload` passes `loaded.background` to `background::apply`)

**Interfaces:**
- Consumes: Task 1 (`SHIPPED`, `shipped_pictures`, `PictureName`, `Look::picture`), Task 2 (`files`, `read_bytes`).
- Produces:
  - `pub struct Picture { pub theme: String, pub name: PictureName, pub bytes: Cow<'static, [u8]> }`, in `state.rs`.
  - `pub fn picture(store: &dyn Store, theme: &str, name: PictureName) -> Result<Picture, String>`: for a theme the app ships, from `shipped_pictures` (borrowed); for one it does not, from the store: the file in `themes/<plain(theme)>` whose name is `name`. Missing: `{theme}: {name}: not in the theme's folder`.
  - `Loaded.background: Option<Picture>`: the picture the look shows now (`id::PICTURE_BACKGROUND`). One that cannot be read is a note, and `None`.
  - `background::apply(cx: &mut App, wanted: Option<Picture>)`; `Background::make(picture: &Picture, blur: f32) -> Result<Background, String>`. A `Background` remembers the picture's name, a `u64` hash of its bytes (`std::hash::DefaultHasher`: for this run only, never kept) and its blur. `next` keeps the background only when the hash and the blur are both the same.

- [ ] **Step 1: Write the failing tests**

In `state.rs`:

```rust
#[test]
fn the_shown_picture_comes_from_its_theme_folder() {
    let root = std::env::temp_dir().join(format!("dry-picture-{}", std::process::id()));
    let store = Files::new(&root);
    let mut cat: Value = serde_json::from_str(&tools::call(&store, "share_theme", json!({ "theme": "Cat" })).unwrap()).unwrap();
    cat["name"] = json!("My Cat");
    tools::call(&store, "save_theme", cat).unwrap();
    tools::call(&store, "set_preferences", json!({ "theme": "My Cat", "variation": "dark" })).unwrap();
    let shipped = dry_core::shipped_pictures("Cat").iter().find(|(file, _)| *file == "pebbles-dark.jpg").unwrap().1;

    let shown = load(&store, &[]).background.unwrap();
    assert_eq!((shown.theme.as_str(), shown.name.as_str(), &*shown.bytes), ("My Cat", "pebbles-dark", shipped));

    store.remove_bytes("themes/my-cat/pebbles-dark.jpg").unwrap();
    let loaded = load(&store, &[]);
    assert!(loaded.background.is_none());
    assert!(loaded.notes.contains(&"My Cat: pebbles-dark: not in the theme's folder".to_string()), "{:?}", loaded.notes);
    std::fs::remove_dir_all(&root).unwrap();
}
```

In `background.rs`, beside the existing `next` tests: a background made from a picture is kept for the same bytes and blur; remade for the same name with other bytes; remade for another blur; cleared for none.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p dry picture 2>&1 | tail -10`
Expected: does not compile (no field `background` on `Loaded`).

- [ ] **Step 3: Implement** as in Interfaces. `reload` passes `loaded.background` to `apply`; Task 1's compile fix goes.

- [ ] **Step 4: Run every test, clippy both targets, and build for the browser**

Run: `cargo test --workspace 2>&1 | grep 'test result' && cargo clippy --workspace --all-targets 2>&1 | tail -2 && cargo clippy -p dry --target wasm32-unknown-unknown 2>&1 | tail -2 && trunk build 2>&1 | tail -2`
Expected: every `test result: ok`; no `warning`; trunk says `success`.

- [ ] **Step 5: See it in the browser (controller, port 8095)**

Serve `dist/` on 8095. In the page's console: share `Cat` with `dry.call`, set its name to `My Cat`, `save_theme` it, then `set_preferences` to `My Cat`, dark. Expected: the dark pebbles behind the canvas; after the page reloads, still there (kept in OPFS). A screenshot for the owner.

- [ ] **Step 6: Commit (when the owner allows)**

```bash
git add crates/app/src/state.rs crates/app/src/background.rs crates/app/src/main.rs
git commit -m "app: the background comes from the shown theme's own folder"
```
