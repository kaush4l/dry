# dry, from the ground up: the skeleton

Written 2026-12-06 from a design conversation with the owner, approved the
same day. Branch `dev/restart`. The old app is in
`Dev/dry-archive/dry-2026-12-06` (and in git at commit `263b193`).

## Why

The owner thought this app up before they knew Orca (an agent workspace on
their Mac). Orca already does most of what dry was meant to do; there is no
feature dry must have that Orca lacks. dry is built anyway because building
it is how the owner learns software design: "combining and learning all of
the principles to build an application", "a software design principle
oriented approach".

The old code went wrong in one way: it was written to reach an end goal. A
few hundred lines at a time that work in theory, but the owner could not
follow them. This start is not because the old app failed; it is a chance
to learn, building each part as a solution from a principle.

The owner's rule for this run: **no code the owner does not understand.**
Claude writes the code; owner and Claude go through it together at every
step.

Why Rust and GPUI (owner): the apps seen so far, Orca and Rex included,
sit on a large Electron or platform UI and are not one code base; they
reach other devices through glue. dry uses Rust for speed, and GPUI to
draw its own UI from components, in one code base.

## Goals

- A skeleton of the application that starts with one simple command, so
  thin that the owner knows every part of it. Every feature is then added
  to it step by step.
- Every change made through the cycle below, small enough to read in a few
  minutes, and checked by running it.
- A core tied to nothing: state and rules that touch no disk, network or
  screen, so the core never depends on how or where the app is shown.
- Each change names the design principle it follows, as it comes up.

## Non-goals

- Running in a browser. The browser is just another UI. WebAssembly is a
  compile target for a different context, to be specified later (owner,
  2026-12-06). On 2026-12-07 the owner brought it in: the build for it
  is checked, and running there is designed (see "The browser: the app
  runs there, its state in an OPFS file").
- Matching Orca's features, or the old dry's, now. Orca is the reference
  for what "good" looks like: before a part is built, look at how Orca does
  it, choose our way, and write down why.
- Workspaces, worktrees, automations, pairing, mobile, themes, scenes.
  Each comes later, as its own cycles.
- Speed. A slower cycle the owner understands beats a fast one they don't.

## Anti-goals (it fails even if it works)

- Code the owner cannot explain.
- Large drops written toward an end goal.
- "Done" without output from a real run.
- Another start from scratch later because this one drifted.

## Constraints

- Rust. The owner writes Java; explain Rust in Java terms where it helps
  (a trait is roughly an interface, an enum with data roughly a sealed
  interface with records, `Result` roughly an exception returned as a
  value).
- The core and the shell are separate parts from the moment the core
  exists (cycle 3; cycles 1 and 2 are the window alone). The core is its own
  crate, so the compiler refuses a GPUI import in it. It holds state and
  rules only; the outside world (files, model, clock, screen) reaches it
  through small adapters the shell gives it.
- No dependency without a one-line reason the owner agrees to. The first
  two, agreed by the owner's choice of GPUI and its component library:
  GPUI as `gpui-pre` 0.3.12 with `gpui-pre-platform` 0.3.12, and
  `gpui-component` 0.10.0, which is built on exactly that GPUI (the same
  pins the old app used). Both are in the local cargo registry.
- The old app is a reference to read, not code to copy: "how did we do
  this before, and why is the new way better?"
- Work stays on `dev/restart` until the owner says otherwise. The owner
  commits, unless they ask Claude to.

## Approaches considered

1. **A new folder beside the old app in this repo.** Keeps the old app
   running for comparison; costs two apps in one repo for a while.
2. **A new repo.** Breaks the one-project rule; `Dev/dry-archive` already
   holds five earlier starts.
3. **Clear this repo and start at its root.** Chosen by the owner. The
   uncommitted work was committed first (`263b193`), the old app moved to
   `Dev/dry-archive/dry-2026-12-06` (with its `state/` and `target/`), and
   the cleared root committed (`3379326`). Only `.git`, `.claude` and
   `.gitignore` remain.

## Decided

### The cycle (one per change)

1. **Agree**: one sentence on what changes and why, naming the principle.
2. **Write**: Claude writes the smallest change that does it (one function
   or one file).
3. **Walk through it in run order**: what runs first, what it calls, what
   comes back, shown with real output.
4. **The owner questions or changes it.** It is not finished until it
   makes sense to them.
5. **Check**: one command shows it works.
6. **The owner commits.**

### The skeleton starts as a hello world (owner)

`cargo run` opens a GPUI window showing one component from the component
library. Its check is the command and a screenshot of the window.

### The skeleton's flow, grown one cycle at a time from the hello world

```
cargo run
  → the window opens
  → read settings: where state lives, which model
  → load state
  → the window shows a message box (a component)
you type a message
  → build the prompt from state
  → send it to the model (a scripted fake first, a real one later)
  → read the answer: one tool call, or done
  → run the call (two tools only: reply, and one that writes a note)
  → record the step: what went in, what came out, what changed
  → back to "build the prompt", until done
  → show the reply in the window, save the state
```

- The UI is the GPUI window from the first cycle.
- The core stays tied to nothing: the window is a shell around it, and the
  core never imports GPUI.
- The model is a scripted fake first, so every run gives the same output
  and the flow can be followed with no network.
- One tool call per step, or done. The owner chose this on 2026-12-06.
- A record of every step is part of the core from the start, not a
  debugging extra: it is how the owner sees each step and how anyone can
  check the code.

### Tokens: one vocabulary, ours, in the Astryx style (owner, 2026-12-06)

Every token and every component follows one standard, borrowing the
ideas (not the code) of Meta's Astryx design system: each token is
declared once and everything else only reflects it; names describe a
role, not a colour (`color-<property>-<role>`); one token holds a value
per variation (light and dark for now); a theme only overrides values.

- The vocabulary is ours: the default theme, `themes/default/theme.toml`,
  lists every token the app supports (owner). The core crate's build
  script reads it and writes it out as plain Rust data, with no GPUI in
  it, so every token is known before the app runs.
- The app copies our values into gpui-component's `Theme`, so the
  library's components follow them. Our own components read only our
  tokens.
- The picked variation is one global value; switching it repaints every
  window, and every component reads the new values while drawing.
- First the mechanism, then the abstraction: cycle 2 switches the
  library's own theme with a button; cycle 3 brings our tokens and
  themes.

Considered and set aside: using the library's 136 names as they are (the
vocabulary would stay the library's), our own components without the
library (rebuilds what the library was chosen for), and one Rust enum
variant per token (owner: the default theme file is the list, not code).

### Themes: folders, variations, and the user's own changes (owner, 2026-12-06)

The old app wrote one token's name 7 times in its theme code and repeated
every default in every theme file. Here a token is written once, and a
file holds only what it changes.

- **A theme is a folder** holding one `theme.toml` or `theme.md`. The app lists
  the themes it ships first (`themes/`: the default, then the others),
  then every folder in `state/themes/`, and Settings shows them to pick
  from. A theme the
  user writes is a theme like any other: dropped into the same place, it
  may set every value or only a few.
- **Three layers**, each changing only some values of the one below:
  1. the default theme, `themes/default/theme.toml`: every token declared
     once, with what it is for and a value for each variation. Read and
     checked when the app is built; a mistake in it stops the build;
  2. the picked theme's file: only the values it sets;
  3. the user's own changes, in a file of their own
     (`user/overrides.toml`), per theme and variation. Never written into
     a theme folder, so a theme updated by its author keeps the user's
     changes.

  Resolving the three for the picked variation gives the tokens the app
  draws with.
- **Reset** deletes the user's entry; the value below shows again.
  Settings can show the user's value beside the one it replaces, because
  the layer below is always known.
- **Variations, not modes.** A token holds one value per variation, and a
  theme names its variations. Light and dark are the only variations for
  now, because the component library and macOS know only those two; more
  come where a platform supports them. The toggle picks the variation;
  following the OS comes later.
- **Listing is generic, never one method per token** (owner). One
  method, `read_tokens`, walks the vocabulary and gives each token's
  name, purpose and value per variation, and whether the theme or the
  default set it. Nothing in the code is written per token.
- **A theme takes only what the app supports** (owner). Any other theme
  is read leniently: a value for a token the app does not have, a value
  that is not a colour, or a variation the app does not have is skipped,
  and the app still runs. Skipped is never silent: each one is kept as a
  note, and the Tokens page shows the notes.
- **Two readers, TOML the default, Markdown the second** (owner). A
  theme folder holds `theme.toml` or `theme.md`. YAML was set aside:
  both common Rust YAML crates are deprecated, and an unquoted `#` colour
  is a comment in YAML. Built 2026-12-07 (owner: the default theme is
  TOML, the second theme Markdown). The shipped themes are Markdown, so
  the build reads both formats. A folder holding both reads the TOML
  one and notes the other. Both formats are first-class (owner): neither
  is special in the code, and each shows the same things.
- **Reading and checking are separate steps.** A reader only knows its
  format: it turns text into entries (line, variation, token name, value
  as written). One shared check then turns entries into a layer, so both
  formats are checked by the same code and give the same errors.
- **No silent typos.** The check reports every problem, not only the
  first: a name that is not a token, a value that is not a colour, a
  variation that does not exist. In the default theme each one stops the
  build; in any other theme each one becomes a note. Lines in the notes
  come with the Markdown reader, and a Markdown line that follows none of
  the allowed shapes is noted the same way.

The default theme alone has `[about]`, which names every token and says
what it is for; each variation then gives every token a value:

```toml
# themes/default/theme.toml (shortened)
name = "Default"

[about]
color-accent = "Primary buttons and the focus ring"

[light]
color-accent = "#0A84FF"

[dark]
color-accent = "#0A84FF"
```

Any other theme, in both formats:

```toml
# themes/ocean/theme.toml
name = "Ocean"

[light]
color-accent = "#0A84FF"

[dark]
color-accent = "#409CFF"
```

```markdown
# Ocean

## light
- color-accent: #0A84FF

## dark
- color-accent: #409CFF
```

The Markdown standard allows exactly five kinds of line: `# <name>` (the
theme's name, once, first), `## <variation>` (starts a variation),
`- <token>: <value>` (one value), `<!-- ... -->` on one line (a comment;
a default the theme does not set is written as one, as TOML writes it
after `#`), and blank lines. One value per line,
because a theme usually sets only a few values, and a line per value is
easy to read, write, and compare.

```toml
# user/overrides.toml: the user's changes, by theme folder, then variation
[ocean.dark]
color-accent = "#FF9F0A"
```

### Expected later: an agent writes themes (owner, 2026-12-06)

The theme methods will become the tools an agent calls (over MCP): create
a theme, set values in a theme, and write the user's overrides on top.
Not built yet; the methods are shaped for it now.

- One core, two callers: Settings and the agent call the same methods,
  and neither touches theme files directly; the shell saves them.
- An agent sets only tokens the default theme lists. A new token is
  still a change to the default theme and a rebuild.
- A theme object already holds only the values it sets, so saving it
  writes a file with only those, and the rest still come from the
  default.
- Writing is strict where reading is lenient (Claude's call): reading a
  hand-written file skips and notes what it cannot use, but a `set` from
  an agent with an unknown token or a bad colour is refused, with the
  reason, so the agent can correct itself.

Built (2026-12-07, owner: core stays free of files; set takes a batch):

- Core: `Theme::new(name)`, `theme.set_values(&[Change])` and
  `theme.to_file(file_name)`. A `Change` is `{ variation, token, value }`, all
  text, so a tool's JSON maps onto it field for field. A batch is checked
  whole first: one bad change and nothing changes, every problem comes
  back, one line each.
- A written file lists every token in every variation: a value the theme
  sets is a line, one it does not is a comment holding the default.
- (Replaced, owner 2026-12-07: `create_theme` and `set_values` become one
  `save_theme`, and a share gives the whole folder; see "A theme travels
  as its folder".)
  Tools (`app/src/tools.rs`, 2026-12-07, owner: the MCP standard now, so
  no rewrite later): `create_theme { name, format? }` (format `md` by
  default, or `toml`), `set_values { theme, values: [{ variation, token,
  value }] }` and `share_theme { theme, format? }` (the whole file as
  text, to copy or send on; left out, the format it is kept in). Each is
  written once, as a function inside `tool!` (owner: a self-describing
  method in one place): its name is the tool's name, its `///` doc the
  description, its parameters after `root` the arguments with their own
  docs. The macro writes the arguments struct (serde reads it, `schemars`
  describes it) and registers the tool in one list with `inventory`, as
  GPUI's actions register; nothing else names a tool.
  `tools::list()` gives MCP's `tools/list` shape (`name`, `description`,
  `inputSchema`); `tools::call(root, name, arguments)` is `tools/call`:
  JSON in, text out or a refusal. An MCP server later only carries these
  two over its wire. `dry --tools` prints the list.
- A theme is named, never given a folder: the name gives it
  (`"Deep Ocean"` → `deep-ocean`, letters a-z and digits, `-` between),
  so no argument names a path. The default's name is refused: it is
  built in. `set_values` reads the file, applies the batch and writes
  once (new file, then moved over the old); a file with anything the app
  cannot read is refused by `set_values` and `share_theme`, so nothing in
  it is lost. Unknown arguments are refused before a tool runs.
- The terminal theme was remade at every start by two tool calls, as a
  check. Removed (owner, 2026-12-07): the themes are built in now (below),
  and a test makes every shipped one again with the tools, in files and
  in a database, and checks it reads and shares back the same.
- Not yet: sharing the built-in default, and sharing to someone else
  (the tool returns the text; where it goes is the caller's).

### Preferences, and calls that change what is shown (owner, 2026-12-07)

- Defaults are the values; preferences sit on top: which theme and which
  variation the app shows. They are kept in `state/preferences.md` (or
  `preferences.toml`; both formats are first-class; named `start` at first,
  renamed by the owner), one `look` section with
  `theme` and `variation`, by name. The file sets only what differs; what
  it leaves out stays built in (Default, light), and written preferences
  show the built-in values as comments. No file: everything as built in.
- One step reads everything shown, `state::load` (`state.rs`): the values
  first (the built-in theme, then every theme made), then the preferences
  on top (`Look::with_preferences`). It needs no window and writes nothing. What
  it cannot use is a note, printed to stderr; the app still opens.
- `Look::with_preferences` is the one check of the preferences' names: a
  theme or variation the app lacks is a note and changes nothing.
  Preferences hold names only, so the check lives in one place.
- What is shown changes through the file (owner chose this over
  memory-only): a call writes `state/preferences.md`, then `reload(cx)` runs
  `load` again, swaps the look every view reads from (`set_global`), and
  copies it into the library's theme, which redraws every window. GPUI
  rebuilds elements on every redraw, so the swap is all a change needs.
  The app's start is the same `reload`, so there is one path.
- The call is the tool `set_preferences { theme?, variation?, font? }`: only what
  is given changes; it refuses what reading them would skip (the same
  `with_preferences` check) and then writes nothing; given neither, it says
  what is shown. A preferences file with anything the app cannot
  read is refused, as a theme is. A plain function on `state/`, so a button and
  an MCP client call the same method; no window is needed to call it.
- Every tool's `root` is the state folder; themes are in `root/themes`.
- Formats are picked by the file name's extension (`.toml`, `.md`), so
  one format serves every kind of file; formats name no kind of file.
- A change made outside the app (a hand edit, a `--call`) shows on a
  refresh, not by itself: no file watcher (owner, 2026-12-07; section
  below).
- Not yet: a button that calls it, and the app writing anything into
  state as it starts (parked: a written copy of the defaults would freeze
  them; the middle path, defaults as comments, already exists). Since
  2026-12-07 the start writes nothing.

### State files are Markdown (owner, 2026-12-07)

- What the app keeps in `state/` is meant to be read by a person as it
  is, so a state file the app makes is Markdown (`page.md`,
  `preferences.md`), read by the Markdown format's parser. A file
  already kept as TOML stays TOML; both are still read.

### The main page: a blank slate (owner, 2026-12-07)

- The window shows one page, in the body colour, and on it only what
  `state/page.md` places. No file: nothing but the body colour. The
  test list of components (left, click to place) is removed; the looks
  of the app start from here.
- The body colour of the default theme's dark variation is pitch black,
  `#000000` (owner, 2026-12-07; it was `#0B0B0C`).
- The page changes through the file, as preferences do: the tool
  `place_component { component, id?, data? }` writes `state/page.md`;
  `reload(cx)` reads it (at start, and after a call made by the app). So
  a model, the terminal and, later, a click change the page by the same
  call.
- `state/page.md`: one section per component, in order; the section's
  header is the component, the other lines are its data, and a
  component may come as often as the page needs it:

  ```markdown
  ## card
  - title: Main page
  - text: Words.

  ## card
  - text: A card with no title.
  ```

  An id is how a tool and the app tell one apart: `card-1`, `card-2`, by
  order among that component, or one a section writes with `- id: name`
  (a written id is skipped when the others are counted). A page written
  back has an `id` line only where reading would not give the same id. An
  id written twice keeps the first. The older form still reads: a section
  with a `component` line, its header the id. A header that is not a
  component the app has is a note when the page loads.
- `place_component` refuses a component the app lacks, data it does not
  take (or lacks what it needs), and an id that is not letters a-z,
  digits and dashes; a refused call writes nothing. Without an id it
  takes the next free `{component}-{n}`; with an id already placed it
  changes that one in place.
- What the page names but cannot show (an unknown component, data it
  does not take) is a note at load, like any other, and is left out.
- `dry --call <tool> [json]` runs any tool from the terminal on `state/`
  and exits 0 (done), 1 (refused) or 2 (not a call). `dry --tools` lists
  the tools.
- Not yet: removing or clearing components (delete `state/page.md` by
  hand), seeing a `--call` made while the app runs (it shows at the next
  start), and a button that does something when clicked.

### Components: one interface, described as tools are (owner, 2026-12-07)

- A component is one folder in `crates/app/src/components/`, named after
  it (`tag/` is the component `tag`; the name comes from the folder, by
  `module_path!()`). Adding one is a folder and one `mod` line in
  `components/mod.rs`; nothing else names a component.
- Its data is a struct: each field with its `///` doc, read by serde,
  described by schemars, the same way a tool's arguments are. So a
  component is described as MCP describes a tool: a name (the folder), a
  description (the struct's doc) and a JSON Schema of its data. A model
  reads components and tools alike.
- The interface every component implements, `Component` (Java: an
  interface): `draw(self, id, kept, window, cx)` (a `sample()` for the
  test list's clicks went with that list). `component!(Type)`, written last in
  its file, adds it to the index (inventory, as tools are).
- The index answers `all()`, `find(name)`, and per component `describe`,
  `check` (data it takes, or why not) and `draw`.
- The tools over it, in the tool standard: `list_components` (every
  component, described) and `place_component` (checks the data with the
  component's own struct before writing). Drawing has no tool: it is the
  window's job.
- What a component keeps between frames (an input's text, cursor and
  selection) is kept in the view by id (`Kept`), made the first time and
  dropped when the id leaves the page; a reload keeps what was typed. It
  is not saved to a file.
- Data is text for now (the page file keeps text). Typed data (numbers,
  on/off, a size from a set) comes when the page keeps types.
- Not yet: components defined while the app runs. Rust compiles ahead of
  time, so a new Rust component needs a build; a component made at run
  time is data (`state/components/<name>/`, parts in the five-region
  frame), drawn by one Rust component that reads it, made by a tool
  `define_component`. The next cycle.

### Components: the direction (owner, 2026-12-07)

Studied first: shadcn/ui (open code, compound parts, a registry),
Meta's Astryx (one folder per component, strict naming, layout slots,
patterns and templates) and Google's A2UI (a catalog of components the
agent fills by id). The owner finds A2UI "overtly complicated for
something very small": a request to the app is only an **anchor** (the
component's name, e.g. a choice card) and its **data** (e.g. the
options). Layout lives in the component, never in the request; a model
never sends a UI tree (the 11-22 rule holds).

- Layers: foundations (tokens), elements (GPUI and the library, wrapped
  thinly), components (ours), blocks (compositions), pages.
- A component is a folder: its code (`component.rs`, props, variants
  and slots with `///` docs) and what it is for, with keywords a model
  or a search can match. It describes and registers itself, as a tool
  does; the registry is the catalog. Names are one namespace; a name
  already taken is refused.
- **Layout is one frame with five regions** (owner, 2026-12-07):
  header (a row: title at the start, actions at the end), start and end
  (a column each), content (a column taking the free width), footer (a
  row, actions at the end). Any region may be empty. A component only
  puts elements into regions; direction and alignment are fixed per
  region; spacing comes only from the component's size (sm, md, lg)
  through tokens; a region may hold another component, which brings its
  own frame. Data may change only declared options (e.g. an avatar on
  the `start` or `end` side), never regions or spacing. A second
  standard layout (a grid) comes only if one is needed, never a one-off.
- How components sit on a page is a separate standard, later.
- First, the foundations: spacing, size and radius tokens, which the
  frame needs.

### One way for each job (owner, 2026-12-07)

From a search for logic written twice (owner picked fixes 1, 3 and 4):

- **A kept file is a `Document`** (core, `document.rs`): `from_file(file_name,
  text)`, `to_file(file_name)`, `notes()`, and `Default` for "none kept
  yet". Theme, preferences and page implement it. So `state.rs` reads,
  refuses and writes any of them with one generic function each:
  `read` (the first file of a stem; a second is noted), `read_or_new`,
  `changeable` (refuses a file with notes, so nothing in it is lost) and
  `write` (the text first, then the folder, then a new file moved over the
  old). Tools no longer repeat these steps.
- **Describing for MCP is its own module** (app, `describe.rs`):
  `Description`, `schema`, `describe` and `read_json`. Tools and components
  both use it; neither reaches into the other.
- **A variation's name is checked in one place**, `dry_core::variation(name)`;
  the theme and the look both call it.
- Not taken then: fix 2 (two ways from text to object). Built next, as
  the section below.

### Documents are trees; a store is where they are kept (owner, 2026-12-07)

- A document is kept as a tree (JSON's shape, `serde_json::Value`, keys
  in order). The `Document` trait maps the tree onto itself and back:
  `from_tree`, `to_tree`, `defaults` (every value it could set, at its
  built-in value) and `notes`. `from_file`/`to_file` are built on these
  for every document.
- A format turns text into a tree and back (`format::from_text`,
  `format::to_text`), by the file name's extension; Markdown and TOML
  ship. Writing a file shows each default the document leaves unset as a
  comment.
- A struct with serde derives is a document in one line each way:
  `read_struct` (Java: Jackson's `treeToValue`) notes every key the
  struct does not take. Preferences use it; theme and page read their
  trees by hand, as their keys are names chosen by people (variations,
  component ids).
- **A store** (app, `store/`) is a source and a destination of trees by
  name (`preferences`, `page`, `themes/<folder>/theme`): `read`, `write`,
  `remove`, `names` (Java: an interface with two classes).
  - `Files`: a folder of Markdown or TOML files, as before. A file keeps
    its format when written again.
  - `Sqlite`: one table, `documents (name, tree)`, the tree as JSON text;
    a write replaces the row. Defaults are not kept in it.
- `state::open` picks the store: `state/state.db` when it exists, else
  the files in `state/`. Everything after (load, tools, reload) takes a
  `&dyn Store` and does not know which.
- `dry --copy-to sqlite` copies every document from the files into the
  database (which then wins); `dry --copy-to files` copies back.
- Not yet: other stores (a server, the browser's storage), and keeping
  both in step (the database simply wins while it exists).
- **State is the user's, so its medium is theirs (owner, 2026-12-07).**
  Everything runs on the user's device; the app does not choose one file
  kind, size or shape for them. One generic reader and writer takes a
  shape (a `Document`), and each medium's implementation reads the
  medium, wraps what it holds into that shape's tree, and gives back the
  object; a write goes back to the same medium it was read from. Media
  are layers: a user who wants a database, or encryption, adds that
  layer, and the app's code above `Store` does not change. Today:
  `Files` (Markdown, TOML), `Sqlite`; designed: `Saved` and the OPFS
  file for the browser. An encrypting layer is a `Store` that wraps
  another, as `Saved` does.
- Open, from that direction: the file formats hold only a name and
  sections of text, so a deeper shape (lists inside a field, records
  inside records, long text) is refused by `Files` though `Sqlite` keeps
  it. The formats are to grow until a file can hold any shape a
  document has; when, and how (TOML's arrays and tables, Markdown's
  further lines), is decided when the first document needs it.

### The app's font (owner, 2026-12-07)

- The app draws in Amarante (SIL Open Font License). It is not on a Mac
  by default, so the app carries it: `fonts/amarante/` holds the file and
  its licence, built into the binary (`include_bytes!`) and given to GPUI
  at start (`fonts::load`).
- The preference `font` (in `look`, beside `theme` and `variation`)
  overrides it with any font installed on the machine, by family name.
  `Look::with_preferences` checks the name against the installed
  families plus Amarante; an unknown name is a note and changes nothing.
  `set_preferences { font? }` refuses it and writes nothing.
- The whole window draws in the font: the look sets the library theme's
  `font_family`, and the root view draws in it.

### Themes the app ships, and a refresh (owner, 2026-12-07)

- The app ships five themes: the default, then Abyss, Bolt, Cat and
  Terminal, carried over from the first app (their colours mapped onto
  today's tokens; an accent-hover added where the old ones had none;
  fonts and sizes left out, as themes held colours only then; sizes and a
  picture came with the look, below). Each is
  a folder in `themes/`, a Markdown file setting only what it changes.
- The core's build reads every folder in `themes/`: the default becomes
  the token table, as before; each other one is checked as strictly (a
  name, known variations, known tokens, colours) and its file is
  compiled in as it is (`SHIPPED`). A mistake in any of them stops the
  build, listing every problem. A new folder there is a new built-in
  theme: no code names one.
- `Theme::built_in()` reads them: the default first, then the others in
  folder order. The themes kept in state come after. A kept theme whose
  name (compared by `plain`) is one already shown is not shown, and a
  note says so. `create_theme`, `set_values` and `share_theme` refuse a
  built-in theme's name.
- The start writes nothing into state: the terminal theme is no longer
  made there.
- **State is what survives a restart** (owner): the app reads it at
  start and on a refresh, and does not watch it. A refresh (the action
  `Refresh`, on cmd-R, ctrl-R off macOS) runs the same `reload` as the
  start: it opens the store again (the database, if there is one now),
  reads every document and the fonts installed now (about 10 ms; no
  longer kept from the first read), and redraws. A store that cannot be
  opened stops the start, and on a refresh changes nothing.
- `plain` (a name's letters a-z and digits, `-` between) moved to the
  core: one rule for how names compare and become folders and ids.
- `Store::remove` went: nothing removes a document now.

### The browser: checked (owner, 2026-12-07)

- The stack was picked so one code base builds for a native window and
  the browser (owner). GPUI's web platform draws the same views into one
  canvas (WebGPU, else WebGL2). GPUI has no terminal platform.
- Checked now, each one command (`.cargo/config.toml`):
  - `cargo check-web`: the app compiles for `wasm32-unknown-unknown`.
    Nothing runs; it shows the code is fit for the browser.
  - `cargo test-wasm`: core compiles to WebAssembly (`wasm32-wasip1`) and
    its tests run there, under `wasmtime`. Core's rules are proven to run
    as WebAssembly, not only to compile.
- To get there, the font list is left out of the browser build: `font-kit`
  is a dependency off wasm only, and `fonts::listed` has two bodies, one
  per target (`#[cfg]`). In the browser the built-in font is the only one.
### The browser: the app runs there, its state in an OPFS file (owner, 2026-12-07)

Approved by the owner 2026-12-07; built 2026-12-07 (plan
`docs/superpowers/plans/2026-12-07-browser-run.md`). Why (owner): the stack was picked so one code base
runs as a native window and in the browser. A browser build is static
files; if one works served from a plain folder, it gets hosted (later).

**What runs where.**

- The whole app runs in the browser: GPUI, the tools, SQLite and the
  themes are in the `.wasm`. No app code runs on any server.
- The build is static files: `trunk build --release` writes `dist/`
  (`index.html`, a small `.js` loader, the `.wasm`). A server only sends
  them. Opening `index.html` from disk does not work: browsers refuse the
  loader and the `.wasm` from `file://`.
- Locally, any plain file server on a free port: 8095 (8080 is the
  owner's `dx serve`). A host later needs https (WebGPU, OPFS and
  `persist()` need a secure page; localhost counts as one) and `.wasm`
  sent as `application/wasm`. No special headers: GPUI's web platform
  runs on one thread when the page cannot share memory between threads
  (checked in its source).

**What is compiled in, what is kept (owner).**

- Compiled into the `.wasm`: the default theme's tokens, the shipped
  themes, Amarante, the components, the library's list, the tools.
- Kept in the browser: what the user changed, the same documents
  `state/` keeps on the desktop: the preferences, the page, the themes
  made, and later the overrides. A few KB.

**Where it is kept (owner): an OPFS file `state.db`.**

- OPFS is the browser's private file system for the site. The file is
  the same SQLite database, the same bytes, the desktop keeps in
  `state/state.db`.
- SQLite works in memory. The file is read whole once at start, and
  written whole after each change. Both are OPFS's promise calls (Java:
  a `CompletableFuture`), on the main page: `getFile` to read;
  `createWritable`, write, `close` to save. No worker at any point: the
  instant, worker-only file handle is needed only when SQLite works on
  the file itself at every query, and here it works in memory.
- A save replaces the file only when it closes, so a half-written file
  is never seen. Saves run one at a time; a change made while one runs
  is saved after it, so the newest bytes are written last.
- At start the app asks the browser to keep its storage
  (`navigator.storage.persist()`) and does not wait for the answer.
- No state is a working app (owner): the app ships its defaults (the
  default theme, its first variation, Amarante, an empty page), and
  state is only the preferences and changes set on top of them. So
  whenever there is no state to read, the app shows the defaults; a
  state is never needed to start. This is the first visit's case, and
  the fallback whenever `state.db` cannot be used, which never stops
  the start:
  - OPFS cannot be reached (storage blocked, some private windows): the
    defaults show, nothing is kept this visit, and the console says so;
    every `dry.call` answer says it was not kept.
  - The file is there but is not a database: the defaults show, and the
    file is not written over (Claude's call): its bytes are first
    written to `state.db.unreadable`, then saving goes to a new
    `state.db`. If that copy cannot be written, nothing is saved this
    visit. Either way the console says what happened.
- A save that fails is never silent (Claude's call): `dry.call` gives a
  promise that settles once its change is in `state.db`, and fails with
  the reason when the save does. The window shows the change either way,
  and the console says it was not kept. So "done" from `dry.call` means
  kept, and a page reload after it never loses the change.
- Lost, and nothing the app can do (owner): the user clears the site's
  data; the browser evicts it (by default, the whole site at once, least
  recently used first, when the disk is short; not if kept); Safari
  deletes data a script wrote after 7 days of browsing without a visit;
  a private window ends.
- Writing needs Chrome 86, Firefox 111, Safari 26 or later (MDN's data).
- Considered and not taken:
  - an IndexedDB record: older browsers too, but not a file, so moving
    state between desktop and browser would need an export step;
  - IndexedDB as a third store, one record per document: more code, and
    no SQL in the browser;
  - SQLite working on the OPFS file itself (`sqlite-wasm-vfs`'s
    `sahpool`, which "requires a secure context and a dedicated
    worker"): GPUI draws on the main page and a store answers at once,
    so a store in a worker could only answer by message. The same file
    serves it later, if ever needed;
  - cookies, the Cache API, localStorage (owner: the data is not that
    small; localStorage holds about 5 MiB of text).

**The start in the browser, in run order.**

```
the page opens → index.html shows its background (the default body colour)
  the .js loader fetches the .wasm (the long wait, megabytes)
  the browser entry (web.rs):
    web_init                      errors and logs to the browser console
    persist()                     asked, not waited on
    read state.db from OPFS       nothing there on the first visit
    Sqlite::from_bytes            in memory, the same one table
    Saved(sqlite)                 every write passes through and is marked
  run(store)                      the same as on the desktop from here:
    gpui init → fonts::load → reload → keys → open window
    GPUI makes its own canvas (WebGPU, else WebGL2)
```

- Claude's call: the state is read before GPUI starts. It takes
  milliseconds against the `.wasm`'s download; reading it beside the GPU
  set-up is for later, if it is ever measured slow.

**The code, by file.**

- `store/sqlite.rs`: `to_bytes` and `from_bytes`, the whole database as
  bytes and back (rusqlite's `serialize` feature).
- `store/saved.rs` (new): `Saved` wraps a `Sqlite` and is a `Store`
  (Java: a decorator). Reads pass through; a write passes through and
  marks the database changed. `take_unsaved` gives the database's bytes
  once after a change, and nothing when there was none. It knows no
  browser, so desktop tests check it. The browser asks it after each
  `dry.call` (no save function kept inside it: the owner's standard
  keeps no state in closures).
- `web.rs` (new, browser only): the browser entry; reading and saving
  `state.db` in OPFS; saves one at a time; `persist()`; the page's
  `dry.call`.
- `main.rs`: the desktop entry (the flags, then `run`) and the browser
  entry share `run`, which is given how to open the store. The desktop
  opens `state/` each time, as now (a database made since shows on a
  refresh); the browser hands back the one store it opened at start.
- `state.rs`: `open` is desktop only (`Files` uses the disk).
- Browser-only dependencies: `wasm-bindgen`, `wasm-bindgen-futures`,
  `web-sys` (its OPFS and storage parts), already built inside GPUI's
  web platform. The browser test adds `wasm-bindgen-test`.
- SQLite in the browser asks the page for five things at load: the
  clock, local time, sleep, randomness and secure randomness. rusqlite
  takes `sqlite-wasm-rs` with none of them wired, so today the build
  passes but the page would fail to load (found by the builder check,
  confirmed in rusqlite's manifest: `default-features = false`).
  Proposed: `sqlite-wasm-rs`, browser only, with its `wasm-bindgen`
  feature, which wires the five to the browser; it is the crate
  rusqlite already uses, so nothing new is downloaded. The owner said
  yes (2026-12-07).
- `dry.call`s run one at a time, in the order they came: each waits for
  the one before it, runs its tool, takes the unsaved bytes, saves them,
  and only then settles. So saves never overlap, and the newest bytes
  are written last.
- `crates/app/index.html` (a few lines) and `Trunk.toml` at the root,
  writing `dist/` (already ignored by git).

**As built (2026-12-07), where it differs from the above.**

- `Sqlite::bytes(&mut self)`, not `to_bytes(&self)`: rusqlite's
  `serialize` may lend SQLite's own memory, so nothing may change the
  database while it is read. `Saved` keeps its database in a `RefCell`.
- `web/` is a folder: `web/mod.rs` (the start, `Dry`, `dry.call`) and
  `web/opfs.rs` (read and write a file whole).
- The browser build is the first to link SQLite's C code. macOS's own
  `ar` drops WebAssembly objects, so `.cargo/config.toml` names LLVM's
  `llvm-ar` for `wasm32-unknown-unknown`; it must be on PATH (on the
  owner's Mac, Homebrew's LLVM 22, linked into `~/.local/bin`).
- `tools::list` (`--tools`) is the desktop's only: the page gets one
  function, `dry.call`.
- What the app reports (the notes of a load, a refresh that fails) goes
  to the browser's console in a browser, where nothing reads stderr. A
  save logs `state.db saved: N bytes`.
- When nothing is kept this visit, a `dry.call` answer ends with "not
  kept: nothing is saved this visit (the console says why)".
- Checked live in the app's browser pane (Chrome, WebGPU): the defaults
  on a first visit; a theme picked by `dry.call` shows, and a page reload
  keeps it; two calls sent at once settle and save in order; a refused
  call rejects and saves nothing; cmd-R and ctrl-R are the app's own (the
  page does not reload). Four OPFS tests run in headless Chrome
  (`cargo test-browser`).

**Changing state in the browser.** On the desktop the tools run from the
terminal (`--call`); a browser has none. The page gets one function,
`dry.call(tool, json)`: the same `tools::call`, on the kept store, then a
reload, so the window shows the change at once. It gives a promise of the
tool's text, settled once the change is saved; a refusal, or a save that
fails, fails it with the reason. It is the way an agent in the page will
call, later.

**Refresh.** The browser build binds both cmd-R and ctrl-R (Claude's
call): which OS the visitor is on is not known when the app is compiled,
and the desktop's choice of one key is made then. GPUI stops the
browser's own action for a key the app handles, so `Refresh` reads the
kept store again. The browser's reload button restarts the app from
`state.db`: the test that state survives.

**Checks.**

1. `cargo test`: a `Sqlite` turned to bytes and back reads the same
   documents; `Saved` gives bytes once after a write and none after a
   read, and those bytes read back to the written document.
2. `cargo check-web` and `cargo test-wasm`, as before.
3. `cargo test-browser` (new): reading and saving `state.db` in OPFS,
   a missing file, and a file that is not a database (set aside, never
   written over), run in headless Chrome by `wasm-bindgen-test` (its
   runner, 0.2.130, matches the crate). It needs a ChromeDriver of
   Chrome's major version: 158.0.8127.107 (Chrome for Testing) is in
   `~/.local/bin/chromedriver` since 2026-12-07 (the 151 one kept as
   `chromedriver-151`), and drives the installed Chrome 158 headless.
   When Chrome updates past it, this check says it cannot run, and is
   not skipped silently.
4. The static build, once by hand: `trunk build --release`; serve
   `dist/` with a plain file server on 8095; open it in the app's browser
   pane; `dry.call("set_preferences", '{"theme":"Cat"}')`; reload the
   page; Cat still shows. A screenshot.

**Not in this cycle.** Hosting. Two tabs (each keeps its own copy; the
last save wins; a reload shows it). Export and import of `state.db`.
SQLite on the file in a worker. Starting the browser with the desktop's
state. The app's GPUI tests in a browser.

**Left to the builder.** Names; the exact `web-sys` features; how
`dry.call` reaches the running app (a handle to it, kept at start);
`Trunk.toml`'s details; `index.html`'s background, taken from the
default theme.

### The library page (owner, 2026-12-07)

- The component `library` lists the GPUI component library's modules by
  name (about 70), with a side pane: clicking a name shows its
  description and a sample of it.
- The names are not written by hand: the app's `build.rs` finds the
  library's source through `cargo metadata` (offline, locked) and reads
  each `pub mod` from its `lib.rs`, with the first doc paragraph as the
  description. A new library version brings its new names.
- Rust has no reflection that can draw a module by name, so each sample
  is one entry in `components/library/samples.rs` (a name and a draw
  function). A name without a sample is listed, muted, with "No sample
  yet". A test checks every sample names a module the library has.
- Each component sizes itself (an input is 360 px wide); the page only
  puts them in a row each.
- Not yet: samples for every module (27 of 70 so far), and a page for
  our own components alike.

### The look: a window frame, cards, and glass over a canvas (owner, 2026-12-07)

**Why.** The window should feel like Apple's current design (Liquid Glass,
as shipped in iOS and macOS 27): content sits on translucent glass cards
that float over a picture, and the picture moves under them as they
scroll. The owner wants the look built from the foundations up, so every
later part (the frame, a dashboard, resizing) stands on tokens, not
one-off numbers.

**Agreed so far (owner):**
- The window is the five-region frame (above): the header is the title
  bar (the window buttons drawn by each platform: macOS draws its own,
  Windows gets min/max/close, the web and Linux none); the start region
  is a collapsible side holding navigation links; content between;
  a footer; the end region stays empty for now.
- Each link opens one composite component in the content region.
- A **card** is the smallest frame: a surface (like an HTML `div`) its
  children draw on. A **dashboard** is a component made of cards, each
  card holding a different component. Cards can hold several elements,
  and later be resized by hand.
- Themes can change lengths, as they change colours.
- Order: 1. the foundations (this section); 2. the window frame; 3. the
  card as a container (cards in cards); 4. the dashboard grid; 5.
  resizing (and moving) by hand.
- The glass is frosted (owner picked this over a plain tint and over the
  system's own window blur).

**What Apple does now, and what we take.** iOS/macOS 27 added one
system slider from clear to tinted (solid), after a year of complaints
that clear glass made text hard to read; macOS 27 made corner radii
consistent, inner corners inside outer ones. Glass is a layer that
floats over content; bars and sidebars are heavier glass than the cards;
glass is never stacked on glass. We take: frosted translucent cards, one
value for how clear the glass is, consistent (concentric) corners, and
no glass on glass. Press feedback and spring motion come with step 5.

**What GPUI can and cannot draw (read in gpui-pre 0.3.12).** Colours with
alpha, `BoxShadow` (blur, spread), rounded corners, and pictures
(`img`, `ObjectFit::Cover`) work on every target, the web included.
GPUI cannot blur what is behind one element: only a whole window can
blur the desktop behind it, on macOS and Windows, and on the web that
call does nothing. GPUI clips children to rectangles, never to rounded
corners. But `Window::paint_image(bounds, image_bounds, corner_radii, …)`
draws only the part of a picture inside `bounds`, rounded at `bounds`'
corners, so a card can draw its own piece of a picture that covers the
whole window.

**How the glass is made (frosted, faked honestly).**
- The **canvas** is the bottom layer of the window: the body colour,
  then the picture, cover-fitted to the whole window. It does not move;
  the content region scrolls over it.
- When a picture is loaded, a **frosted copy** is made once: scaled down
  to 640 px wide (or kept, if smaller), then blurred (`image`'s
  `fast_blur`). Both the picture and the frosted copy become GPUI
  `RenderImage`s (BGRA, as GPUI wants), kept as app state (a GPUI
  global, as the look is), not in statics or closures. They are made
  again only when the picture changes (another theme or variation); the
  old ones are dropped from GPUI's sprite atlas (`Window::drop_image`).
- A **glass surface** paints, in order: its shadow (`color-shadow`);
  its base, which is the frosted copy cover-fitted to the whole window and drawn
  only inside the surface's bounds, rounded (or, with no picture, the
  body colour), so it is always opaque and aligned with the canvas
  wherever the surface is; the tint (`color-glass`), whose alpha is
  how clear the glass looks; a 1 px rim (`color-glass-edge`), the light
  catching the edge; then its children. Because both layers are
  cover-fitted to the same window rectangle, the piece under a card
  stays aligned while the card scrolls and the window resizes.
- **The known limit:** the glass shows the canvas, never other
  components behind it (GPUI has nothing to read what is behind an
  element). Cards in a grid do not overlap, so this shows only when
  something scrolls under the frame's glass (step 2).
- **Glass is never stacked:** a card inside a card (step 3) draws no
  glass, only an outline.
- **Corners are concentric:** a surface inside another has the outer
  radius minus the outer inset, and never less than `radius-sm`.

**The new tokens.** In the default theme, declared once with what each
is for, as every token is. Every token keeps the one shape the theme
standard already has (one value per variation, `[light]` and `[dark]`),
so the theme files, `read_tokens` and the `set_values` tool
(`{variation, token, value}`) do not change shape. **A token's kind is
its default value** (the object says what it is; no table of kinds in
code): a colour (`"#RRGGBB"` or `"#RRGGBBAA"`), a size (a number), or a
picture (a name, or `none`). A value of another kind in another theme
is skipped with a note, as a non-colour is today.
- Colours: `color-glass` (the tint; its alpha is how clear the glass
  is, so a theme sets clear or frosted per variation) and
  `color-glass-edge`.
- **Sizes**, in px unless said; the default theme gives each the same
  value in both variations, and a theme sets only those it changes:

  | Token | Default | For |
  |---|---|---|
  | `space-inset-sm`, `-md`, `-lg` | 8, 12, 16 | padding inside a surface |
  | `space-gap-sm`, `-md`, `-lg` | 4, 8, 12 | space between children |
  | `radius-sm`, `-md`, `-lg` | 6, 12, 18 | corners |
  | `glass-blur` | 2.5 | how soft the glass is: the blur, in hundredths of the picture's width |

  A component's size (sm, md, lg) picks its inset, gap and radius. The
  bridge gives the library `radius` ← `radius-sm` and `radius_lg` ←
  `radius-md`, so the library's own controls follow; their internal
  padding stays the library's.
- **A picture**, one per variation (a day picture and a night picture):
  `picture-background`, the name of a picture the app ships, or `none`. The
  default theme's is `none`. Like colours, a value of the wrong kind,
  or a picture the app does not ship, is skipped with a note in a kept
  theme, and stops the build in a shipped one.

**Pictures the app ships.** (Replaced, owner 2026-12-07: pictures live in
their theme's folder; see "A theme travels as its folder".) A root folder `pictures/`, like `fonts/`:
each file (`.jpg` or `.png`) is one picture, named by its file name
without the extension. The app compiles them in, so they are there on
every target, the web included. A new file there is a new picture; no
code names one. The core's build reads the folder once: it checks every
picture (a `.jpg`, `.jpeg` or `.png`, at most 1 MB, named like a token),
checks that every shipped theme names only pictures that exist, and
compiles each picture's bytes in (`PICTURES`, beside `SHIPPED`), so names
and bytes come from one table. The core never decodes them; the app does.

**A dependency (owner, 2026-12-07):** `image` 0.25.10 becomes a direct
dependency of the app. Reason: making the frosted copy at run time
(scale, `fast_blur`, `RenderImage::new` takes its `Frame`). It is the
same `image` GPUI already pulls in, so nothing new is downloaded.

**The card.** The `card` component becomes a glass surface (it drew the
library's `GroupBox` before, which cannot draw the frosted piece). It
gains an optional `size` (`sm`, `md`, `lg`; `md` when left out), which
picks its inset, gap and radius.

**Not in this step:** the frame (step 2) and its heavier glass; a user
slider for how clear the glass is (later, in preferences; it will scale
the tint's alpha between the theme's and solid); press feedback and
springs (step 5); a kept theme's own picture (below).

**Calls Claude made here (the owner can overturn any):**
- **Kept themes name only shipped pictures for now.** A store keeps
  documents (text trees), not bytes, and the browser has no way yet to
  bring a file in; a picture of the user's own needs bytes in the store
  and, on the web, an upload. That is its own step, later.
- **The first pictures are original abstract images Claude makes** (soft
  shapes with crisp edges, so the frost is visible; a smooth gradient
  would look the same blurred). The owner adds photos of their own to
  `pictures/` any time. A picture over 1 MB stops the build, to keep the
  web download small.
- **A shipped theme shows the glass:** Cat gets a picture and a frosted
  tint in both variations, so the look can be seen without writing a
  theme. The default theme stays `none`, so its look does not change
  except for cards.
- **The content region scrolls** over the fixed canvas (today it is a
  column that does not scroll).
- **Blur in hundredths of the picture's width**, not in pixels, so the
  softness is the same for any picture size and any window size.
- **Decoding and blurring happen in `reload`**, on the main thread, at
  start and when the picture changes; measured in the plan (a 2560 px
  JPEG in the browser is the slow case). Moving it off the main thread
  is only done if it is measured to be too slow.

### The layout: a background, one work canvas, the template (owner, 2026-12-07)

**Why.** The app is one card floating over a world it does not draw.
Today the world is a picture; later it is a live camera feed, a moving
wallpaper, or a wider view (a panorama, a headset's own surroundings).
What we design is the card, the **work canvas**; inside it the regular
template holds. This is the visionOS window: glass over an environment
that is not the app's.

**Three layers, back to front (agreed):**
1. **Background:** the world. Not designed by us: a source of frames, a
   sharp one to show and a frosted one for glass. A picture is the first
   and only kind now. (It was called the canvas above; renamed:
   `background.rs`, `picture-background`.)
2. **Work canvas:** the app card, our one designed surface and the only
   glass. `space-margin` in from the window's edges, so the background
   shows all round it; `radius-lg` corners; one shadow; the frosted piece,
   the `color-glass` tint, the `color-glass-edge` rim. The window's
   buttons sit in its header.
3. **The template inside:** the five-region frame above, unchanged. Now:
   a header (44 px, room for the window's buttons) and the content,
   scrolling inside the canvas over its still frost. Start, footer and
   end come with step 2.

**Approaches considered:**
1. **One glass (the work canvas), tints inside.** Picked by the owner.
2. Glass on the canvas and on every card (this section's first plan).
   Our frost shows the background, never the canvas, so a frosted card
   inside a frosted canvas reads as a hole through it; and the frost is
   painted N times a frame, which a live background would pay for.
   Dropped.
3. A clear canvas with glass cards only: the app card is just an
   outline (the loose-cards layout). Dropped.

**The template every component follows.** The owner's words: "mostly
just CSS around it". The card is the first and the reference
(`components/card/mod.rs`):
- **A tint, not glass:** `color-card` over the canvas's glass, a 1 px rim
  in `color-glass-edge`; no blur and no shadow of its own.
- **Concentric corners:** `glass::card_radius`, which is `radius-lg` less
  `space-inset-lg`, never under `radius-sm`.
- **Spacing from tokens:** padding `space-inset-md`, gap `space-gap-sm`.
- **Type:** a title in semibold `color-text-primary`; words in the small
  size, `color-text-secondary`.
- **Motion, every movement a spring** (`motion.rs`, named by Apple's two
  numbers: response in seconds, damping ratio). It arrives: rises 8 px
  into place and fades in (`ARRIVE`, 0.4 s, no overshoot). It answers
  the pointer: a `color-overlay-hover` wash springs in and out
  (`ANSWER`, 0.2 s). GPUI keeps a spring's speed by element id, so a
  movement turns round mid-way without a jump, and skips springs when
  the system asks for reduced motion.
- **Hover is the element's own state** (`window.use_keyed_state`), not
  `Kept`, which holds what the page's component keeps.

**New tokens:** `color-card` (default light `#FFFFFF66`, dark
`#FFFFFF12`; Cat `#FFFAF366`, `#FFE9D012`) and `space-margin` (12).

**What this replaces above:** a glass surface per card becomes glass on
the work canvas only; "the card becomes a glass surface" becomes "the
card is a tint"; "no glass on glass" now holds for every card; the
known limit (glass shows only the background) never shows, since
nothing is under the canvas but the background; the content scrolls
inside the canvas, not over the background. The card's `size` (sm, md,
lg) is not built yet.

**Known limits:**
- The window's buttons are placed when the window opens: a theme that
  changes `space-margin` moves them at the next start.
- A live background needs a frosted frame every tick. Today's frost
  (640 px wide, about 110 ms in the browser) is too slow for that;
  measure a smaller frost and a blur on the GPU when the camera comes.
- On a headset the device draws the world, and most give an app no
  camera pixels: glass there is the device's own material, or a tint.

**Next:** the owner judges the card's look and feel. Then a subagent
gives `button`, `input`, `tag` and `library` the same template, one
component at a time, the card as the reference. Then step 2, the
frame's regions.

**Calls Claude made here (the owner can overturn any):** the margin
(12) and header (44); the rise (8 px); the springs (0.4 s and 0.2 s,
no overshoot); the card's corners by the concentric rule (6 px with
today's tokens); the card's padding (md) and gap (sm); the
`color-card` values.

### A theme travels as its folder (owner, 2026-12-07)

The owner, in the walk-through: a theme is its folder, and the folder
holds everything about it: its values for light and dark, and its
pictures for both. Sharing a theme shares the whole folder. Making a
theme and changing one is one tool, and bringing in a shared theme is
that same tool.

Decided (owner):

- **Pictures live with their theme.** `themes/cat/` holds `theme.md`,
  `pebbles-light.jpg` and `pebbles-dark.jpg`. The root `pictures/` goes.
  A picture value names a picture in the theme's own folder, or `none`.
- **One tool makes or changes a theme.** Given a name, values and
  pictures: when the folder is absent it is made and they are written;
  when it is present, the values given override, and the rest stay. It
  replaces `create_theme` and `set_values`. An import is this tool,
  called with what a share gave.
- **A share gives the whole folder.**
- **The folder travels as one JSON value (option A):**
  `{ "name", "format"?, "values": [{ "variation", "token", "value" }],
  "pictures": { "<file name>": "<the file's bytes in base64>" } }`.
  A share returns exactly this, and the tool takes exactly this, so a
  share fed back in makes the same theme. It works on every target and
  through the tool interface, which is JSON. A model passes pictures
  through; it does not write them.

Calls Claude made here (the owner can overturn any):

- **The tool is `save_theme`**, since it both makes and changes;
  `share_theme` keeps its name. Tools: six become five.
- **A share holds only the values the theme sets.** What it leaves out
  stays out, so the theme made from it falls back to the default theme
  exactly as the shared one does. (The text share wrote defaults as
  comments; JSON has no comments.)
- **Shipped themes can be shared** (their pictures are compiled in).
  Saving under a shipped theme's name is still refused: share Cat, save
  it as "My Cat".
- **All or nothing**, as `set_values` was: one bad value or picture and
  nothing is kept, with every problem listed, one line each.
- **A folder holds only the pictures its values name.** A picture no
  value names is refused on save; one no longer named after a save is
  removed. So a theme has at most one picture per picture token per
  variation: two today.
- **The picture rules stay, now per theme:** `.jpg`, `.jpeg` or `.png`,
  at most 1 MB, named like a token, and at most 32 characters, so a
  picture's name is a small fixed value (no heap, nothing leaked). A
  shipped theme breaking one stops the build; a save breaking one is
  refused.
- **Stores keep bytes too:** files beside `theme.md` in a folder, a
  second table of blobs in a database, and in the browser the same
  database, inside its one OPFS file.
- **base64 comes from the `base64` crate, 0.22.1:** it is already in
  `Cargo.lock` through GPUI's own dependencies, so nothing new is
  downloaded; its line says why.
- **The values file's format** (`md` or `toml`) rides along as the
  optional `format`; left out, `md`. It is set when the theme is made.
- **A kept theme keeps its name** when saved under another spelling of
  it ("ocean" over "Ocean"): the name is part of "the rest stays", and the
  preferences find the shown theme by it.
- **A picture must be one the app can draw:** a `.jpg` or `.png` it can
  read, at most 8192 px on each side (the largest texture side GPU back
  ends promise by default, the browser's included). A save checks the
  header; the decode is bounded the same way, so a picture placed by hand
  is a note, never a stall.
- **Built** (2026-12-07, plan `2026-12-07-theme-folder.md`, commits
  6ee98d5..090ab3e). Known limit: the desktop's `--call` takes its JSON
  as one argument, and macOS caps arguments near 1 MB, so a desktop call
  carries about 750 KB of pictures at most; the browser and the tests
  have no such cap.

What it replaces: the root `pictures/` ("Pictures the app ships", in the
look's section), the tools `create_theme` and `set_values` (the themes'
"Built" list), and the call "Kept themes name only shipped pictures for
now".

Not in this step: a browser button that picks a file and builds the
JSON (the tool takes it; how a person makes it is later), and fonts in a
theme's folder.

### The page's layout: the frame's five regions (2026-12-07)

The owner, after the trials: "Now for the main page. Since there is a
background card, I want to arrange the layout ... let's start with the
real UI." Asked what the page is for, the owner said "Just dive in", so
every call here is Claude's (the owner can overturn any).

- **One frame, the one components use** ("Components: the direction"),
  not a second standard: the page is laid out in five regions. Header
  and footer are rows; start, content and end are columns side by side
  between them.
- **Each component on the page names its region**: `- region: start` in
  `state/page.md`; left out, `content`. A region the app lacks is a note,
  and that component is left out, like anything else the page names but
  cannot show.
- **`place_component` takes `region`.** Left out, a component already on
  the page stays where it is, and a new one goes in content. A region the
  app lacks is refused, and nothing is written.
- **An empty region takes no room**, so a page that places everything in
  content looks as it does today.
- **Sizes:** the header stays 44 px; its start holds the window's
  buttons, so what is placed there sits at its end. The footer is a row
  of the same height, its components at the end too. Start and end are
  columns 240 px wide; content takes the rest. Each column scrolls on its
  own; header and footer stay put.
- **Spacing from tokens, as content has today:** `space-inset-lg` in from
  the canvas's edges, `space-gap-lg` between columns and between
  components.
- Calls: 240 px and the 44 px footer are constants beside the header's
  44, not tokens, since they shape the layout, not a theme's look; header
  and footer items sit at the end; a region the app lacks leaves its
  component out rather than moving it.
- Not yet: a width a person drags, a column that collapses, a title in
  the header's start.
- Built (2026-12-07): `Region` in core's `page.rs`; the view draws each
  region; `place_component` takes `region`. A component in a region the
  app lacks is noted as `[id] middle: not a region (header, start,
  content, end, footer)`, and the tool refuses with the same words. The
  library's height is the columns' height, less the footer's row when
  there is one. Checked in the browser on 8095: one component in each
  region, the same after a reload.

## Open (decided together, in the cycles)

The control loop is open by the owner's word; these are settled one cycle
at a time, not in advance:

- How the model writes "one call, or done" (a text format the core reads,
  or the model server's own tool calls).
- What the prompt's sections are and what fills each (the 12-01 sketch,
  System / Tools / Context / History / Task / Response, is a starting
  point only).
- What happens when an answer cannot be read.
- The format of the state folder and of the step record.
- Whether the core is a plain state machine (an input goes in, "send this
  prompt" comes out, the answer goes in) or async code. Claude's
  recommendation: the state machine, so the core needs no executor of its
  own and GPUI's stays in the shell; the old app's `Runner` worked this
  way.
- Settled in cycle 1: the hello world shows the library's primary
  `Button`.

## Calls Claude made (the owner can overturn any)

- **The core is a separate crate**, so "the core imports no GPUI" is
  enforced by the compiler, not by care.
- **Cycle 1's proof** is the command and a screenshot of the window,
  captured by Claude and shown in the walk-through. The owner also runs it
  and looks for themselves.
- **The default theme is read by a build script** (`crates/core/build.rs`),
  which writes `TOKENS`, `VARIATIONS` and one `id::COLOR_…` constant per
  token into the build's output; the core includes that file. Code that
  names a token uses its constant, so a misspelt name does not compile.
  The build script and the core share the theme file formats
  (`format/`) and colours (`colour.rs`: `Rgba`, read and written), so the
  default and every other theme are read by the same code.
- **Reading theme text is in the core** (text in, theme out, no file
  access); reading the file from disk is the shell's job.
- **One table bridges our tokens to the library's colours** (`bridge.rs`),
  one line per library colour; it is the only place outside the default
  theme where token names appear.
- **The reader interface arrives with the second reader** (cycle 4,
  built). A trait, `Format` (Java: an interface), with one implementation
  per format in `core/src/format/`: its extension, `read` (text to a
  `File`: a name, sections of `key, value` pairs, problems) and `write`
  (a `File` back to text). `for_file(file_name)` picks the format by the
  name's extension (2026-12-07; it matched whole file names before), so the
  theme code, the build and the app never name one; a new format is a new
  file and one entry in the list. One `check` then serves every format
  and `set_values` alike.
  Markdown problems carry their line number; a token or colour problem
  is found by `[variation] token`, in either format.
- **The window shows the main page** (owner, 2026-12-07; empty at first,
  now the components to try, above):
  the Tokens page was a stand-in for checking the theme system and is
  removed, with `look::pick`, its only user (it moved two numbers in
  memory; `set_preferences` and `reload` replace it, through the file). The main page is painted
  with the body colour token, so the theme in use still shows.
  `Theme::read_tokens` and `Row` stay in the core, used now only by a
  core test, until a page lists tokens again.
- **The app's state is `state/`, in the folder it starts from** (the repo
  root under `cargo run`; git ignores it), owner 2026-12-07. Themes the
  app makes go in `state/themes/`. The repo's `themes/default/` is only
  the build's input: the default is baked in. `user/` moves under
  `state/` when overrides are built.
- **Modules are named for what they hold** (owner, 2026-12-07). The core's
  for a thing it knows: `theme`, `look` (every theme plus the pick: what
  colour a token is now), `preferences` (the pick as written, names
  only), `page` (what the page shows, as written), `colour`, `format/`,
  `document` (what every kept document is: a tree and back).
  The app's for a job: `state` (every read and write of state, and
  `load`), `store/` (where documents are kept: files or a database),
  `fonts` (the font the app carries, and the installed ones), `bridge`
  (our look to GPUI and the library), `view` (draws the page),
  `components/`, `tools`, `describe` (MCP's description of a struct),
  `main` (start and the terminal). No
  two files share a name across the crates.

## Left to the builder

- Names of crates, files and types.
- The order of cycles. A starting proposal, to be changed freely:
  1. hello world: `cargo run` opens a window with one library component
     (done);
  2. light/dark: the button switches the library's theme, and the whole
     window follows (done);
  3. tokens and themes, shown (done): the core as its own crate (imports no
     GPUI, first `cargo test`); the default theme file as the
     vocabulary, read at build; the lenient TOML reader with notes; a
     second theme (Terminal) with light and dark; the bridge into the
     library; the Tokens page with theme and variation pickers;
  4. the Markdown reader, and the reader interface both readers share
     (done);
  5. the user's overrides file, and reset for one value;
  6. port the old themes (abyss, ...) as theme files;
  7. state: load it into one value and show it;
  8. the step record, and a loop whose scripted model answers `done`;
  9. building the prompt from state;
  10. reading an answer into one call or done;
  11. the two tools, the snapshot, and saving state;
  12. a real model behind the same adapter.

  The rest of the token standard (the naming rules, contrast tests,
  component conventions) comes in cycles of its own, placed when the
  owner picks.
