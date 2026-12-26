//! Writes the reference: every key and value a file in `ui/` may use, in one
//! Markdown document (`docs/ui/reference.md`). The build writes it from the
//! same files it checks, so it says exactly what the build takes; nobody
//! edits it by hand.
//!
//! In order: how a line reads, the root (tokens, the frame and the panes), then each
//! element, object, component and page. Each element's example is its first
//! use in the gallery, which the build has checked.

use std::fmt::Write as _;

use super::check::{Holds, Inside, Kind, Language, Ui, Value};
use super::keys::Binding;
use super::layout::Area;
use super::panes::Written;
use super::prompt::{COLOURS, Part, Shows};

/// One token of the default theme: its name, what it is for, and its value
/// in the first variation.
pub type Token = (String, String, String);

/// Everything the reference covers.
pub struct Parts<'a> {
    pub tokens: &'a [Token],
    pub areas: &'a [Area],
    /// The panes inside a page, as `ui/panes.md` sizes them.
    pub panes: &'a [Written],
    /// The keys the app ships, as `ui/keys.md` binds them.
    pub keys: &'a [Binding],
    /// The prompt the app ships, as `ui/prompt.md` lists its parts.
    pub prompt: &'a [Part],
    /// Each sign and its picture's name, from `ui/icons.md`.
    pub icons: &'a [(String, String)],
    /// Every element, object, component and page.
    pub ui: &'a Ui,
    /// The app's own words, a language each.
    pub languages: &'a [Language],
    /// The gallery page's text: where the examples come from.
    pub gallery: &'a str,
}

const GRAMMAR: &str = "\
| Written | Means |
|---|---|
| `- button: Save` | an element, its first value given on its own line |
| `- button.quiet.small: Save` | the element, its look, its size (path = name) |
| indented `- call: save-data` | the element's other values, by name |
| indented `- label: Hi` under one that holds | what it holds: elements, or its parts |
| `- project-card: projects` | on a page: a component, once for each record of an object |
| indented `- empty: ...` under it | what shows when there are none |
| indented `- order: newest first` under it | the one added last stands first; also `oldest first`, or a value: `year`, `year, highest first`. Left out, they stand as they were added |
| indented `- only: seen = no` under it | only those of which that is so; written again, all must be |
| `{count films}`, `{count films, seen = no}` | on a page, inside any words: how many there are |
| `{title}` | in a component: the record's value; left out when blank |
| `{id}` | in a component: the record's id, as words |
| `- form: projects` | on a page: fills in an object, a field for each value, and adds it |
| `- change: preferences.theme` | on a page: changes that one value at once, with no button |
| `- change: films.seen` | in a component: the same, for the record shown; the value's kind makes the control |
| `- form` | in a component: the same, for the record shown |
| indented `- field: Title` | only these fields, in this order; the name is the value's |
| indented `- button: Add` | the words on the form's button (`Save` when left out) |
| `- call: remove` | in a component, with nothing inside: the button removes the record shown |

A file never sets a colour, a size or a corner: those are the root's (tokens,
frame). A difference needs a name: a new look in the element's file, which
every page then has. Nor does it say what happens in a narrow window: the app
does that (see the frame).
";

/// The reference document.
pub fn reference(parts: &Parts) -> String {
    let mut out = String::from(
        "# The UI reference\n\n\
         Written by `crates/core/build.rs` from `themes/default/theme.toml` and the\n\
         files in `ui/`, at every build. Edit those, not this.\n\n\
         The four layers, each using only the one above it:\n\n\
         | Layer | Where | Says |\n|---|---|---|\n\
         | Root | `themes/`, `ui/layout.md` | values for the whole app: colours, sizes, type; the frame |\n\
         | Elements | `ui/elements/` | what exists, the keys it takes, its looks and sizes |\n\
         | Objects + components | `ui/objects/`, `ui/components/` | what is kept; how one record looks |\n\
         | Pages | `ui/pages/` | what goes in which region, in order |\n\n\
         ## How a line reads\n\n",
    );
    out.push_str(GRAMMAR);
    root(&mut out, parts);
    panes(&mut out, parts);
    keys(&mut out, parts);
    prompt(&mut out, parts);
    out.push_str("\n## Root: the icons (`ui/icons.md`)\n\nWhich picture each sign of the app is. Code names the sign.\n\n| Sign | Picture |\n|---|---|\n");
    for (name, picture) in parts.icons {
        let _ = writeln!(out, "| `{name}` | `{picture}` |");
    }
    words(&mut out, parts);
    elements(&mut out, parts);
    objects(&mut out, parts);
    components(&mut out, parts);
    pages(&mut out, parts);
    out
}

fn root(out: &mut String, parts: &Parts) {
    out.push_str("\n## Root: tokens\n\nIn `themes/default/theme.toml`; every theme sets only what it changes. The\napp applies them to everything at once (`bridge.rs`). Each text style is a\nname in these tokens: `font-scale-title`, `font-weight-title`. The font the\nperson picks (`set-preferences`, `font`) goes over the theme's, but for code.\n\n| Token | For | Default (light) |\n|---|---|---|\n");
    for (name, about, value) in parts.tokens {
        writeln!(out, "| `{name}` | {about} | `{value}` |").unwrap();
    }
    out.push_str("\n## Root: the frame (`ui/layout.md`)\n\nOne section per region. Rows say `height`; columns say `width`, and may say\n`min`, `max` (px; left out, the width), `resizable` and `overlay` (`yes` or\n`no`: floats over the content at its edge, instead of beside it); the\ncontent may say `min`. Any region but the content may say `shows`: what of\nthe app's own it shows before what a page puts there (`pages`: the list of\npages, a click opens one; `running`: everything that runs, a line each as\n`ui/components/running-line.md` lays one out, a click opens it; `palette`:\nthe button that opens the command palette; `themes`: a\ndropdown of the themes; `variations`: the shown theme's variations, one\npicked), or `nothing`.\n\nA narrow window needs no rule of its own: the content keeps its `min`; the\nright column narrows towards its `min`, then the left; still short, the right\nfolds into the content (after it), then the left (before it). Inside, each\nelement fills the width it is given, and a row wraps what does not fit. A\nrow's `height` is its least: when what it holds wraps, it grows.\n\n| Region | Size | Min | Max | Resizable | Overlay | Shows |\n|---|---|---|---|---|---|---|\n");
    for area in parts.areas {
        let yes = |on: bool| if on { "yes" } else { "no" };
        let row = match area.region.as_str() {
            // A row is only as tall as it says; the content takes the rest.
            "header" | "footer" => format!("{} | — | — | — | —", area.size),
            "content" => format!("the rest | {} | — | — | —", area.min),
            _ => format!("{} | {} | {} | {} | {}", area.size, area.min, area.max, yes(area.resizable), yes(area.overlay)),
        };
        let shows = if area.shows.is_empty() { "—".to_string() } else { area.shows.join(", ") };
        writeln!(out, "| `{}` | {row} | {shows} |", area.region).unwrap();
    }
}

/// The panes inside a page: how large each opens, and its bounds.
fn panes(out: &mut String, parts: &Parts) {
    out.push_str("\n## Root: the panes (`ui/panes.md`)\n\nOne section per pane inside a page whose edge can be dragged. It says `width`\n(it stands beside another) or `height` (over or under one), in px or as a\nshare of the room (`40%`); `min` and `max`, px; `leaves`, the least px that\nstay for what is beside it; and `folds: yes` when it can be put away. Of the\npanes of one screen, the last written narrows first. A double click on the\nedge gives the size here back.\n\n| Pane | Opens | Min | Max | Leaves | Folds |\n|---|---|---|---|---|---|\n");
    for pane in parts.panes {
        let size = format!("{}{} {}", pane.size, if pane.is_share { "%" } else { "" }, if pane.is_height { "high" } else { "wide" });
        writeln!(out, "| `{}` | {size} | {} | {} | {} | {} |", pane.name, pane.min, pane.max, pane.leaves, if pane.folds { "yes" } else { "no" }).unwrap();
    }
}

/// The keys the app ships: each chord, the tool it calls, and what with.
fn keys(out: &mut String, parts: &Parts) {
    out.push_str("\n## Root: the keys (`ui/keys.md`)\n\nA line binds a chord to one of the app's tools, written as a button's\n`call:` is. `cmd` is the Command key on a Mac and reads as `ctrl` anywhere\nelse. A theme's `keys.md` is read over these, then the person's\n`state/keys.md`: the last that binds a chord wins, and `nothing` takes one\naway. While a terminal has the keyboard, only a chord written with `cmd`,\non a Mac, reaches the app; the rest is its program's.\n\n| Chord | Calls | With |\n|---|---|---|\n");
    for binding in parts.keys {
        let (tool, with) = match &binding.does {
            Some(does) => (does.tool.as_str(), does.with.iter().map(|(name, words)| format!("{name}: {words}")).collect::<Vec<_>>().join(", ")),
            None => (super::keys::NOTHING, String::new()),
        };
        writeln!(out, "| `{}` | `{tool}` | {} |", binding.chord.written(), if with.is_empty() { "—" } else { &with }).unwrap();
    }
}

/// The prompt the app ships: each part and its colour.
fn prompt(out: &mut String, parts: &Parts) {
    out.push_str("\n## Root: the prompt (`ui/prompt.md`)\n\nWhat the shell in the app's own Linux machine writes before each command: its\nparts, in order (`folder`, `branch`, `exit-code`, `time`, `text: words`). The\nperson's `state/prompt.md`, written the same way, is used in its place. On a\ncomputer the shell's prompt is the person's own.\n\n| Part | `color` |\n|---|---|\n");
    for part in parts.prompt {
        let shows = match &part.shows {
            Shows::Folder => "`folder`".to_string(),
            Shows::Branch => "`branch`".to_string(),
            Shows::ExitCode => "`exit-code`".to_string(),
            Shows::Time => "`time`".to_string(),
            Shows::Text(words) => format!("`text: {words}`"),
        };
        writeln!(out, "| {shows} | {} |", part.colour.map_or("—".to_string(), |number| format!("`{}`", COLOURS[number]))).unwrap();
    }
}

/// The words of the app and of its pages, and the languages they are in.
fn words(out: &mut String, parts: &Parts) {
    let Some(first) = parts.languages.first() else { return };
    let listed: Vec<String> = parts.languages.iter().map(|language| format!("{} (`ui/words/{}.md`)", language.name, language.code)).collect();
    writeln!(
        out,
        "\n## Root: the words (`ui/words/`)\n\nWhat the app and its pages say, each under a key, a file for each language:\n{}. Every file has every key, and the same `{{places}}` to\nfill in; the build checks both, so a new language is one more file. The\npreference `language` picks one.\n\nA file of `ui/` points at a word by its key in braces, `- label.heading:\n{{home.its-runs}}`: the section, a dot, the name. A key that is not there is\nrefused. Words may also be written where they show, `- label.heading: My\nruns`, as a page of a person's own does. In a component a word may have\nvalues of the record in it, `Remove {{name}}?`. The field of a form is the\nvalue its key ends in: `- field: {{model-form.address}}` asks for `address`. A\npage's title is the word `pages.` and its name, when there is one.\n\nThe person's own words are `state/words/en.md`, written the same way with\nonly the lines they change. They go over these at the next refresh; a line\nthat does not fit is left out, and said.\n\n| Key | {} |\n|---|---|",
        listed.join(", "),
        first.name
    )
    .unwrap();
    for one in &first.words {
        writeln!(out, "| `{}` | {} |", one.key, one.words).unwrap();
    }
}

fn elements(out: &mut String, parts: &Parts) {
    writeln!(out, "\n## Elements ({})\n\nEach is one file in `ui/elements/`, drawn by the library. The first value is\nthe words on the element's own line; the rest go inside it, by name. The\nfirst look and size are the ones it has when none is asked for. Its measures\nare the widths and heights it folds and grows by, so it fits a phone and a\nwide window alike: `## measures` in its file, and a theme's `components.md`\nmay change one, `- grid.tile: 160`.", parts.ui.contracts.len()).unwrap();
    for contract in &parts.ui.contracts {
        writeln!(out, "\n### {}\n\n{}\n", contract.name, contract.about).unwrap();
        if !contract.data.is_empty() {
            out.push_str("| Key | Takes |\n|---|---|\n");
            for (index, datum) in contract.data.iter().enumerate() {
                let own = if index == 0 { " (on its own line)" } else { "" };
                writeln!(out, "| `{}` | {}{own} |", datum.name, kind(datum.kind)).unwrap();
            }
            out.push('\n');
        }
        let listed = |names: &[String]| names.iter().enumerate().map(|(index, name)| if index == 0 { format!("`{name}` (default)") } else { format!("`{name}`") }).collect::<Vec<_>>().join(", ");
        let mut facts = Vec::new();
        if !contract.looks.is_empty() {
            facts.push(format!("Looks: {}", listed(&contract.looks)));
        }
        if !contract.sizes.is_empty() {
            facts.push(format!("Sizes: {}", listed(&contract.sizes)));
        }
        if !contract.measures.is_empty() {
            let measures: Vec<String> = contract.measures.iter().map(|(name, px)| format!("`{name}` {px}")).collect();
            facts.push(format!("Measures (px): {}", measures.join(", ")));
        }
        facts.push(format!("Holds: {}", holds(&contract.holds)));
        writeln!(out, "{}", facts.join(" · ")).unwrap();
        if let Some(example) = example(parts.gallery, &contract.name) {
            writeln!(out, "\n```markdown\n{example}```").unwrap();
        }
    }
}

fn objects(out: &mut String, parts: &Parts) {
    out.push_str("\n## Objects\n\nWhat is kept, one file each in `ui/objects/`, named as a page names it:\n`## data`, each value with its kind: `text`, `text, optional`, `lines, optional`\n(typed in a box of numbered lines), `folder, optional`\n(typed, or picked from the system's folders), `list` (commas between),\n`yes or no` (a switch), `number` (optional too, or `number, default 21`: what it is\nwhere nobody gives another), `date` (`2026-12-24`, optional too),\n`one of themes` (picked from another object's records, not typed), or one the\napp counts each day and nobody types: `days until due`, `days since watered`,\n`days until watered + every` (`every` a number of the record). Inside a value, `- hint: ...` is what its box says while empty.\nEvery record also has an `id`.\n\n`## source`, then `- app`, says the app fills it while it runs (`live.rs`);\n`- app: one`, that it has one record, always there.\nLeft out, records ship from `ui/data/<object>/` and are kept as they are\nadded (`save-data`).\n");
    for object in &parts.ui.objects {
        let live = if object.live { ", from the app" } else { "" };
        writeln!(out, "\n### {}{live}\n\n{}\n\n| Value | Kind | Hint |\n|---|---|---|", object.name, object.about).unwrap();
        for Value { name, kind, hint } in &object.values {
            writeln!(out, "| `{name}` | {} | {} |", kind.written(), hint.as_deref().unwrap_or("—")).unwrap();
        }
    }
}

fn components(out: &mut String, parts: &Parts) {
    out.push_str("\n## Components\n\nHow one record looks, one file each in `ui/components/`: only `## layout`,\nwith the record's values in braces. What it shows is the page's to say, so a\ncomponent works for every object that has the values it names.\n\n| Component | Is |\n|---|---|\n");
    for component in &parts.ui.components {
        writeln!(out, "| `{}` | {} |", component.name, component.about).unwrap();
    }
    // What the app draws itself from components: said here, since no
    // page's file names them.
    out.push_str(
        "\nThe workspace's panes (the element `workspace`) are drawn by the app, not by a\npage's file. Rust (`crates/app/src/workspace/`): the tree of splits and where\neach pane goes, a pane's edge and its strip's ground, the dividers and the\npointer's drag of one, which pane has the keyboard, and showing one pane alone\nwhere they do not fit. Markdown: what a pane holds, these components, each\nfilled from its object, and yours to change as any component is.\n\n| In a pane | Component | Object |\n|---|---|---|\n",
    );
    let in_a_pane = ["a tab of its strip", "a mark of the row that switches panes", "what an empty pane says", "what an empty pane offers to start", "an instance's run, a line each", "an instance's question", "an instance's panel, with the box that tells it more", "an artifact's text"];
    for ((component, object), what) in super::check::PANE_LISTS.iter().zip(in_a_pane) {
        writeln!(out, "| {what} | `{component}` | `{object}` |").unwrap();
    }
    out.push_str("\nA session's terminal in a pane is the element `terminal` itself, as large as\nthe pane; a page in a pane is that page's own file.\n");
}

fn pages(out: &mut String, parts: &Parts) {
    out.push_str("\n## Pages\n\nOne file each in `ui/pages/`: a section per region (`header`, `left`,\n`content`, `right`, `footer`), its lines in order. `dry --page <name>` opens one by its name.\n\nThree pages are pinned (`PINNED` in `crates/core/src/ui/check.rs`): they\nalways exist, keep their names, and stand in the same places of the page\nlist, the dashboard first, home second, settings last. No tool takes one\naway; what one shows is changed with `save`, and `remove` puts it\nback as shipped, as with every page the app ships but those under\n`settings/`, which stay as they are.\n\n- `dashboard`: the page the app opens on, at every start. It shows how\n  everything stands (what needs you, what runs, the Linux machines, the\n  server and its devices, the models, the engines), a tile each, and a\n  press on a tile opens the thing.\n- `home`: one engine's page, where the work with it is done. It shows the\n  engine, a box that starts a run of it with its first words, its runs\n  newest first, and the open run with its question, its message box and\n  its artifacts.\n- `settings`: every value a person may change, the look, the pet, the\n  themes and each colour and size. The pages under it show the models,\n  the keys in force and everything the app keeps.\n A page in a folder is under the page of\nthe folder's name: `settings/general.md` is under `settings.md`, which must\nbe there. Where a page is gives its `breadcrumb` and its place in the list.\n\n| Page | Regions |\n|---|---|\n");
    for page in &parts.ui.pages {
        let mut regions: Vec<&str> = Vec::new();
        for one in &page.placed {
            if !regions.contains(&one.region.as_str()) {
                regions.push(&one.region);
            }
        }
        writeln!(out, "| `{}` | {} |", page.name, regions.join(", ")).unwrap();
    }
    out.push_str("\nPages, components and objects can also be added while the app runs\n(the tool `save`), with no build: the same files, checked the same way, kept in\n`state/`.\n");
}

fn kind(kind: Kind) -> &'static str {
    match kind {
        Kind::Tool => "tool: the lines inside are what it is called with",
        Kind::Object => "an object, optional: what it fills in",
        Kind::Value => "a value of an object with one record, `preferences.theme`",
        kind => kind.written(),
    }
}

fn holds(holds: &Holds) -> String {
    match holds {
        Holds::Nothing => "nothing".to_string(),
        Holds::Elements => "any elements".to_string(),
        Holds::Parts { part, inside } => {
            let inside = match inside {
                Inside::Nothing => "its words",
                Inside::Elements => "its words, then elements inside",
                Inside::Tool => "its words, then a `call` inside",
            };
            format!("`{part}` parts: {inside}")
        }
    }
}

/// The first line in `gallery` that uses the element `name`, with what is
/// inside it, moved to the left edge.
fn example(gallery: &str, name: &str) -> Option<String> {
    let lines: Vec<&str> = gallery.lines().collect();
    let uses = |line: &str| {
        let Some(key) = line.trim_start().strip_prefix("- ") else { return false };
        let path = key.split(':').next().unwrap_or_default();
        path.split('.').next() == Some(name)
    };
    let left = lines.iter().position(|line| uses(line))?;
    let indent = |line: &str| line.len() - line.trim_start().len();
    let first = indent(lines[left]);
    let mut example = String::new();
    for line in std::iter::once(lines[left]).chain(lines[left + 1..].iter().copied().take_while(|line| !line.trim().is_empty() && indent(line) > first)) {
        writeln!(example, "{}", &line[first..]).unwrap();
    }
    Some(example)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_example_is_the_first_use_with_what_it_holds() {
        let gallery = "## content\n- card: x\n  - button.quiet: Go\n    - call: save\n  - tag: T\n- button: Later\n";
        assert_eq!(example(gallery, "button").unwrap(), "- button.quiet: Go\n  - call: save\n");
        assert_eq!(example(gallery, "card").unwrap(), "- card: x\n  - button.quiet: Go\n    - call: save\n  - tag: T\n");
        assert_eq!(example(gallery, "dialog"), None);
    }

    #[test]
    fn the_reference_lists_every_part() {
        let button = super::super::check::contract("button.md", "button", "Does one thing.\n## data\n- label: text\n- call: tool\n## looks\n- primary\n- quiet\n## sizes\n- medium\n- small\n").unwrap();
        let tokens = [("color-accent".to_string(), "Primary buttons".to_string(), "#0A84FF".to_string())];
        let areas = [Area { region: "left".into(), size: 240., min: 160., max: 400., resizable: true, overlay: false, shows: Vec::new() }];
        let ui = Ui { contracts: vec![button], ..Ui::default() };
        let keys = super::super::keys::read("keys.md", "Keys.\n## keys\n- cmd-1: set-preferences\n  - page: home\n- cmd-j: nothing\n").unwrap();
        let text = reference(&Parts { tokens: &tokens, areas: &areas, panes: &[], keys: &keys, prompt: &[Part { shows: Shows::Folder, colour: Some(6) }], icons: &[], ui: &ui, languages: &[], gallery: "- button: Go\n" });
        for expected in [
            "| `cmd-1` | `set-preferences` | page: home |",
            "| `cmd-j` | `nothing` | — |",
            "| `color-accent` | Primary buttons | `#0A84FF` |",
            "| `left` | 240 | 160 | 400 | yes | no |",
            "### button\n\nDoes one thing.\n\n| Key | Takes |\n|---|---|\n| `label` | text (on its own line) |\n| `call` | tool: the lines inside are what it is called with |",
            "Looks: `primary` (default), `quiet` · Sizes: `medium` (default), `small` · Holds: nothing",
            "```markdown\n- button: Go\n```",
        ] {
            assert!(text.contains(expected), "{expected}\nnot in\n{text}");
        }
    }
}
