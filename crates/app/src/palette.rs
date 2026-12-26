//! The command palette: one key, a few letters, and anything the app does
//! with one press. Here is what it lists, how a search orders it, where its
//! box goes and what its keys do, all as functions of what the app already
//! shows; `overlay.rs` draws it.
//!
//! ```text
//!   the pages the list leads to ─┐
//!   the object `running` ────────┤
//!   the kinds of session, the ───┤
//!   engines ─────────────────────┼─► lines ─► records ─► the object `palette`
//!   the look's variations, the ──┤                          │
//!   themes ──────────────────────┤                          ▼
//!   the open instance's and ─────┤        matching(what is typed) ─► the lines shown, best first
//!   session's buttons ───────────┤                          │
//!   the keys in force ───────────┘                          ▼
//!                                           ui/components/palette-line.md, a line each
//! ```
//!
//! Nothing is listed by hand: a page, a kind, an engine or a theme added
//! tomorrow is in the palette because it is in the app. Each line is a
//! call to one of the app's tools with everything it needs, so a press
//! does it at once. A tool that needs words typed (a theme's values, what
//! to tell an instance, a server's address) is not listed: a palette that
//! then asks for five fields is a form, and those have their pages.

pub mod overlay;

use dry_core::Record;
use dry_core::ui::keys::{self, Does, InForce};
use dry_core::ui::{Language, Word, word};
use serde_json::{Map, Value};

/// The palette's name: its object, its list in the frame (`FRAME_LISTS`),
/// and what a region `shows` for its button.
pub const PALETTE: &str = "palette";

/// The tool that opens it, as the app calls it.
pub const OPEN: &str = "open_palette";

/// One line of the palette: what it says, and the call a press makes.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Its own among the lines: `page-home`, `open-helper-1`.
    pub id: String,
    pub name: String,
    /// What kind of thing it is, in a few words.
    pub kind: String,
    /// The keys that do the same, as this machine's keyboard has them.
    pub keys: Option<String>,
    /// How a thing that runs stands: one of the words of `running`.
    pub state: Option<String>,
    /// The tool a press calls, as the app calls it.
    pub tool: String,
    /// What it is called with.
    pub with: Map<String, Value>,
}

/// What the lines are made from: what the app holds now.
pub struct Sources<'a> {
    /// Every page a person is shown the way to: its name, and its title
    /// with the pages above it (`Settings / Keys`), in the page list's order.
    pub pages: &'a [(String, String)],
    /// The object `running`, in its order.
    pub running: &'a [Record],
    /// The ids, of those, that are instances; the rest are sessions.
    pub instances: &'a [String],
    /// The object `session-kinds`: each kind, in each mode it runs in here.
    pub kinds: &'a [Record],
    /// The object `engines`; none where no instance may be started.
    pub engines: &'a [Record],
    /// The shown theme's variations, and every theme, by name.
    pub variations: &'a [String],
    pub themes: &'a [String],
    /// The open instance's panel and the open session's, when one is open.
    pub instance: Option<&'a Record>,
    pub session: Option<&'a Record>,
    /// The keys in force, and whether `cmd` is the Command key here.
    pub keys: &'a [InForce],
    pub mac: bool,
    /// What the lines speak.
    pub language: &'static Language,
}

/// Every page a person is shown the way to, as the palette lists them: its
/// name, and its title after those of the pages above it (`Settings /
/// Keys`). In the page list's order (`pages::in_order`): the dashboard,
/// home, the others, settings last, each page before the ones under it.
pub fn pages(ui: &dry_core::ui::Ui) -> Vec<(String, String)> {
    let titled = |name: &str| ui.way(name).iter().map(|page| page.title()).collect::<Vec<String>>().join(" / ");
    crate::pages::in_order(ui).into_iter().map(|page| (page.name.to_string(), titled(&page.name))).collect()
}

/// A name with a capital first: `dark` is Dark.
fn titled(name: &str) -> String {
    let mut letters = name.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

/// What a tool is called with, from names and words.
fn with(given: &[(&str, &str)]) -> Map<String, Value> {
    given.iter().map(|(name, words)| (name.to_string(), Value::from(*words))).collect()
}

/// One thing a line tells a tool: the line's own name among the lines,
/// its words, the tool, and what it is called with.
type Told = (&'static str, Word, &'static str, &'static [(&'static str, &'static str)]);

/// What the workspace's panes can be told with one press, as the palette
/// lists it: a line's own name, its words, the tool and what it is called
/// with. Each is there whether or not a chord is bound to it, and a chord
/// that makes the same call shows on its line (`with_keys`).
const WORKSPACE: [Told; 11] = [
    ("split-right", word::PALETTE_SPLIT_RIGHT, "split_pane", &[("way", "right")]),
    ("split-down", word::PALETTE_SPLIT_DOWN, "split_pane", &[("way", "down")]),
    ("close-tab", word::PALETTE_CLOSE_TAB, "close_tab", &[]),
    ("next-tab", word::PALETTE_NEXT_TAB, "show_tab", &[("to", "next")]),
    ("previous-tab", word::PALETTE_PREVIOUS_TAB, "show_tab", &[("to", "previous")]),
    ("next-pane", word::PALETTE_NEXT_PANE, "focus_pane", &[("to", "next")]),
    ("previous-pane", word::PALETTE_PREVIOUS_PANE, "focus_pane", &[("to", "previous")]),
    ("move-tab", word::PALETTE_MOVE_TAB, "move_tab", &[("to", "next")]),
    ("grow", word::PALETTE_GROW, "resize_pane", &[("by", "5")]),
    ("shrink", word::PALETTE_SHRINK, "resize_pane", &[("by", "-5")]),
    ("only", word::PALETTE_ONLY, "only_this_pane", &[]),
];

/// Every line, in the order the palette shows them while nothing is typed.
pub fn lines(from: &Sources) -> Vec<Line> {
    let language = from.language;
    let line = |id: String, name: String, kind: Word, tool: &str, given: &[(&str, &str)]| Line { id, name, kind: language.say(kind).to_string(), keys: None, state: None, tool: tool.to_string(), with: with(given) };
    let mut lines: Vec<Line> = Vec::new();
    for (name, title) in from.pages {
        lines.push(line(format!("page-{}", name.replace('/', "-")), title.clone(), word::PALETTE_PAGE, "set_preferences", &[("page", name)]));
    }
    for one in from.running {
        let kind = match () {
            _ if &*one.words("what") == crate::running::TASK => word::PALETTE_TASK,
            _ if from.instances.contains(&one.id) => word::PALETTE_INSTANCE,
            _ => word::PALETTE_SESSION,
        };
        let mut opens = line(format!("open-{}", one.id), one.words("name").to_string(), kind, "open_running", &[("id", &one.id)]);
        opens.state = one.some("state").map(|state| state.to_string());
        lines.push(opens);
    }
    lines.push(line("next-waiting".to_string(), language.say(word::PALETTE_NEXT_WAITING).to_string(), word::PALETTE_GO, "open_next_waiting", &[]));
    for (id, name, tool, given) in WORKSPACE {
        lines.push(line(format!("workspace-{id}"), language.say(name).to_string(), word::PALETTE_WORKSPACE, tool, given));
    }
    for kind in from.kinds {
        lines.push(line(format!("start-{}", kind.id), language.fill(word::PALETTE_NEW, &[("name", &kind.words("name"))]), word::PALETTE_START_SESSION, "start_session", &[("kind", &kind.words("kind")), ("mode", &kind.words("mode"))]));
    }
    for engine in from.engines {
        // (Pressed, it is refused with what is wrong.)
        let kind = if engine.words("about").starts_with(language.say(word::HOME_ENGINE_UNREAD)) { word::PALETTE_ENGINE_UNREAD } else { word::PALETTE_START_INSTANCE };
        lines.push(line(format!("start-engine-{}", engine.id), language.fill(word::PALETTE_NEW, &[("name", &engine.words("name"))]), kind, "start_instance", &[("engine", &engine.id), ("open", crate::pages::HOME)]));
    }
    // Each pinned page can be put back as the app ships it.
    for (name, title) in from.pages.iter().filter(|(name, _)| crate::pages::pinned(name)) {
        lines.push(line(format!("reset-{name}"), language.fill(word::PALETTE_RESET, &[("title", title)]), word::PALETTE_PAGE, "reset_page", &[("page", name)]));
    }
    // What the open instance's panel and the open session's line offer
    // now: each button there is, by the words it has while it can be used.
    for (panel, kind, buttons) in [
        (from.instance, word::PALETTE_OPEN_INSTANCE, &[("stop", "stop_instance"), ("retry", "retry_instance"), ("shorten", "shorten_instance"), ("terminal", "open_in_terminal")][..]),
        (from.session, word::PALETTE_OPEN_SESSION, &[("stop", "stop_session")][..]),
    ] {
        let Some(panel) = panel else { continue };
        for (button, tool) in buttons {
            if let Some(words) = panel.some(button) {
                lines.push(line(format!("{tool}-{}", panel.id), format!("{words}: {}", panel.words("name")), kind, tool, &[("id", &panel.id)]));
            }
        }
    }
    for name in from.variations {
        lines.push(line(format!("variation-{name}"), crate::frame::said(name, language).map_or_else(|| titled(name), String::from), word::PALETTE_VARIATION, "set_preferences", &[("variation", name)]));
    }
    for name in from.themes {
        lines.push(line(format!("theme-{}", dry_core::plain(name)), name.clone(), word::PALETTE_THEME, "set_preferences", &[("theme", name)]));
    }
    with_keys(lines, from.keys, from.pages, from.mac, language)
}

/// What a binding does, in the words a line that makes the same call has. None for a call no line makes.
pub fn told(does: &Does, pages: &[(String, String)], language: &Language) -> Option<String> {
    let given: Vec<(&str, &str)> = does.with.iter().map(|(name, words)| (name.as_str(), words.as_str())).collect();
    let tool = keys::as_called(&does.tool);
    if let Some((_, name, ..)) = WORKSPACE.iter().find(|(_, _, told, with)| *told == tool && *with == given) {
        return Some(language.say(*name).to_string());
    }
    match (&*tool, given.as_slice()) {
        ("open_palette", []) => Some(language.say(word::KEYS_PALETTE).to_string()),
        ("open_next_waiting", []) => Some(language.say(word::PALETTE_NEXT_WAITING).to_string()),
        ("set_preferences", [("page", page)]) => {
            let title = pages.iter().find(|(name, _)| name == page).map(|(_, title)| title.as_str());
            title.map(|title| language.fill(word::KEYS_OPENS, &[("name", title)]))
        }
        ("start_session", [("kind", name)]) | ("start_instance", [("engine", name), ..]) => Some(language.fill(word::PALETTE_NEW, &[("name", name)])),
        _ => None,
    }
}

/// `lines` with the keys in force on them. A binding that makes a line's
/// call gives that line its keys: the same tool, called with the same, or
/// with some of what the line gives (a chord that starts a shell is the
/// line that starts one where sessions run here). A binding that is no line's becomes a line
/// of its own, after the rest, so every key in force is found here.
fn with_keys(mut lines: Vec<Line>, bound: &[InForce], pages: &[(String, String)], mac: bool, language: &Language) -> Vec<Line> {
    for binding in bound {
        let call = binding.does.call();
        let given: Map<String, Value> = call.with.iter().map(|(name, given)| (name.to_string(), words(given))).collect();
        let shown = binding.chord.pressed(mac).shown();
        // A session started with no mode named is in the mode sessions have here.
        let mut given_here = given.clone();
        if &*call.tool == "start_session" {
            given_here.entry("mode").or_insert_with(|| Value::from(crate::sessions::shown::named(crate::host::MODE)));
        }
        let same = |line: &Line| line.tool == *call.tool && (line.with == given || (!given.is_empty() && given_here.iter().all(|(name, words)| line.with.get(name) == Some(words))));
        // The first line that makes the call; when that one has keys
        // already (two chords for one call), this chord is a line of its own.
        match lines.iter_mut().find(|line| same(line)).filter(|line| line.keys.is_none()) {
            Some(line) => line.keys = Some(shown),
            None => lines.push(Line {
                id: format!("key-{}", binding.chord.written()),
                name: told(&binding.does, pages, language).unwrap_or_else(|| titled(&crate::keys::does(&binding.does).replace('-', " "))),
                kind: language.say(word::PALETTE_KEY).to_string(),
                keys: Some(shown),
                state: None,
                tool: call.tool.to_string(),
                with: given,
            }),
        }
    }
    lines
}

/// What a binding gives a tool, as JSON: words.
fn words(given: &dry_core::ui::Given) -> Value {
    match given {
        dry_core::ui::Given::Words(words) | dry_core::ui::Given::Typed(words) => Value::from(&**words),
        dry_core::ui::Given::Lines(lines) => lines.iter().map(|(name, given)| (name.to_string(), words(given))).collect::<Map<String, Value>>().into(),
    }
}

/// The object `palette`: a record for each line.
pub fn records(lines: &[Line]) -> Vec<Record> {
    let record = |line: &Line| {
        let given = if line.with.is_empty() { String::new() } else { Value::Object(line.with.clone()).to_string() };
        let values = [("name", line.name.clone()), ("kind", line.kind.clone()), ("keys", line.keys.clone().unwrap_or_default()), ("state", line.state.clone().unwrap_or_default()), ("tool", line.tool.clone()), ("with", given)];
        Record { id: line.id.clone(), values: values.into_iter().filter(|(_, words)| !words.is_empty()).map(|(name, words)| (name.to_string(), words)).collect() }
    };
    lines.iter().map(record).collect()
}

/// The call a press on the line `record` makes: its tool, with what the
/// record says it is called with.
pub fn call(record: &Record) -> dry_core::ui::Call {
    let given: Map<String, Value> = serde_json::from_str(&record.words("with")).unwrap_or_default();
    let with = given.iter().map(|(name, words)| (name.as_str().into(), dry_core::ui::Given::Words(words.as_str().unwrap_or_default().into()))).collect();
    dry_core::ui::Call { tool: record.words("tool"), with }
}

/// A line as a program reads it (`open_palette` called with no window):
/// its name, its kind, its keys, and the call.
pub fn said(record: &Record) -> String {
    let keys = record.some("keys").map(|keys| format!(" [{keys}]")).unwrap_or_default();
    let with = record.some("with").map(|with| format!(" {with}")).unwrap_or_default();
    format!("{} ({}){keys}: {}{with}", record.words("name"), record.words("kind"), record.words("tool"))
}

/// The words of `text`, in lower case: at each run of letters and digits.
fn words_of(text: &str) -> Vec<String> {
    text.to_lowercase().split(|letter: char| !letter.is_alphanumeric()).filter(|word| !word.is_empty()).map(str::to_string).collect()
}

/// The lines of `records` that match `query`, by their place in
/// `records`, best first. Letters match whatever their case. Every typed
/// word must occur in the line: in its name, or in its kind (so `theme`
/// finds every theme). First come the lines whose name starts with what
/// was typed, then those where each typed word starts a word of the name,
/// then those where each occurs somewhere in the name, then those the
/// kind made match. Within each, the order the palette had: a tie never
/// reorders. With nothing typed, every line, as it was.
pub fn matching(query: &str, records: &[Record]) -> Vec<usize> {
    let typed: Vec<String> = query.to_lowercase().split_whitespace().map(str::to_string).collect();
    if typed.is_empty() {
        return (0..records.len()).collect();
    }
    let whole = typed.join(" ");
    let rank = |record: &Record| -> Option<u8> {
        let name = record.words("name").to_lowercase();
        let kind = record.words("kind").to_lowercase();
        if !typed.iter().all(|word| name.contains(word.as_str()) || kind.contains(word.as_str())) {
            return None;
        }
        let starts = words_of(&name);
        Some(if name.starts_with(&whole) {
            0
        } else if typed.iter().all(|word| starts.iter().any(|start| start.starts_with(word.as_str()))) {
            1
        } else if typed.iter().all(|word| name.contains(word.as_str())) {
            2
        } else {
            3
        })
    };
    let mut ranked: Vec<(u8, usize)> = records.iter().enumerate().filter_map(|(at, record)| Some((rank(record)?, at))).collect();
    // (`sort_by_key` keeps equal ones in the order they were in.)
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.into_iter().map(|(_, at)| at).collect()
}

/// What a key does while the palette is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The line the keys are on becomes the one above, or below.
    Up,
    Down,
    /// The line the keys are on is run.
    Run,
    /// The palette closes, and nothing is run.
    Close,
}

/// What the key named `key` does in the open palette, with `shift` held
/// or not; `None` for one that is typed into its box or is someone else's.
/// Tab moves as the arrows do, so the keyboard never leaves the palette
/// for the page under it.
pub fn key(key: &str, shift: bool) -> Option<Step> {
    match (key, shift) {
        ("up", false) | ("tab", true) => Some(Step::Up),
        ("down", false) | ("tab", false) => Some(Step::Down),
        ("enter", false) => Some(Step::Run),
        ("escape", false) => Some(Step::Close),
        _ => None,
    }
}

/// The line the keys are on after `moved`, of `shown` lines, when they
/// were on `picked`: one up or down, and round to the other end.
pub fn moved(picked: usize, shown: usize, moved: Step) -> usize {
    match (moved, shown) {
        (_, 0) => 0,
        (Step::Up, shown) => (picked.min(shown - 1) + shown - 1) % shown,
        (Step::Down, shown) => (picked.min(shown - 1) + 1) % shown,
        _ => picked.min(shown - 1),
    }
}

/// Where the palette's box goes in a window, in px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    /// The most it is high: its list scrolls inside that.
    pub most_height: f32,
}

/// The widest the palette's box is, and the most it is high, in px.
const WIDEST: f32 = 640.;
const HIGHEST: f32 = 480.;

/// The furthest down from the window's top the box starts, in px.
const LOWEST_TOP: f32 = 96.;

/// Where the box goes in a window `across` by `down`, whose work canvas
/// is `margin` in from its edges: centred across, an eighth of the way
/// down but never under `LOWEST_TOP`, as wide as `WIDEST` and never wider
/// than the canvas, and no higher than what is left above the canvas's
/// foot. So in every window it lies inside the canvas, wholly.
pub fn place(across: f32, down: f32, margin: f32) -> Place {
    let width = WIDEST.min(across - margin * 2.).max(0.);
    let top = (down / 8.).min(LOWEST_TOP).max(margin).min((down - margin).max(0.));
    Place { left: (across - width) / 2., top, width, most_height: HIGHEST.min(down - top - margin).max(0.) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dry_core::ui::keys;

    fn record(id: &str, values: &[(&str, &str)]) -> Record {
        Record { id: id.to_string(), values: values.iter().map(|(name, words)| (name.to_string(), words.to_string())).collect() }
    }

    fn bound(lines: &str) -> Vec<InForce> {
        let read = keys::read("keys.md", &format!("Keys.\n## keys\n{lines}")).unwrap();
        keys::layered(&[("the app's own", &read)])
    }

    /// What a small app holds: two pages, an instance that asks and a
    /// session, a kind in two modes, an engine, two variations, two themes.
    fn sample(keys: &[InForce]) -> Vec<Line> {
        let pages = [("home".to_string(), "Home".to_string()), ("settings/keys".to_string(), "Settings / Keys".to_string())];
        let running = [record("helper-1", &[("name", "helper 1"), ("state", "needs-you")]), record("shell-2", &[("name", "shell 2"), ("state", "working")])];
        let kinds = [record("shell", &[("name", "shell"), ("kind", "shell"), ("mode", "native")]), record("shell-embedded", &[("name", "shell in a Linux machine"), ("kind", "shell"), ("mode", "embedded")])];
        let engines = [record("helper", &[("name", "helper")])];
        let instance = record("helper-1", &[("name", "helper 1"), ("stop", "Stop"), ("shorten", "Shorten the run")]);
        let session = record("shell-2", &[("name", "shell 2"), ("stop", "Stop")]);
        lines(&Sources {
            pages: &pages,
            running: &running,
            instances: &["helper-1".to_string()],
            kinds: &kinds,
            engines: &engines,
            variations: &["light".to_string(), "dark".to_string()],
            themes: &["Default".to_string(), "Deep Ocean".to_string()],
            instance: Some(&instance),
            session: Some(&session),
            keys,
            mac: true,
            language: &dry_core::ui::LANGUAGES[0],
        })
    }

    fn said(lines: &[Line]) -> Vec<String> {
        records(lines).iter().map(super::said).collect()
    }

    #[test]
    fn the_lines_are_built_from_the_pages_what_runs_the_kinds_the_engines_and_the_look() {
        assert_eq!(
            said(&sample(&[])),
            [
                r#"Home (page): set_preferences {"page":"home"}"#,
                r#"Settings / Keys (page): set_preferences {"page":"settings/keys"}"#,
                r#"helper 1 (instance): open_running {"id":"helper-1"}"#,
                r#"shell 2 (session): open_running {"id":"shell-2"}"#,
                "Next that needs you (go): open_next_waiting",
                r#"Split right (workspace): split_pane {"way":"right"}"#,
                r#"Split down (workspace): split_pane {"way":"down"}"#,
                "Close tab (workspace): close_tab",
                r#"Next tab (workspace): show_tab {"to":"next"}"#,
                r#"Previous tab (workspace): show_tab {"to":"previous"}"#,
                r#"Next pane (workspace): focus_pane {"to":"next"}"#,
                r#"Previous pane (workspace): focus_pane {"to":"previous"}"#,
                r#"Move tab to the next pane (workspace): move_tab {"to":"next"}"#,
                r#"Give this pane more room (workspace): resize_pane {"by":"5"}"#,
                r#"Give this pane less room (workspace): resize_pane {"by":"-5"}"#,
                "Only this pane (workspace): only_this_pane",
                r#"New shell (start a session): start_session {"kind":"shell","mode":"native"}"#,
                r#"New shell in a Linux machine (start a session): start_session {"kind":"shell","mode":"embedded"}"#,
                r#"New helper (start an instance): start_instance {"engine":"helper","open":"home"}"#,
                r#"Put Home back as shipped (page): reset_page {"page":"home"}"#,
                r#"Stop: helper 1 (the open instance): stop_instance {"id":"helper-1"}"#,
                r#"Shorten the run: helper 1 (the open instance): shorten_instance {"id":"helper-1"}"#,
                r#"Stop: shell 2 (the open session): stop_session {"id":"shell-2"}"#,
                r#"Light (variation): set_preferences {"variation":"light"}"#,
                r#"Dark (variation): set_preferences {"variation":"dark"}"#,
                r#"Default (theme): set_preferences {"theme":"Default"}"#,
                r#"Deep Ocean (theme): set_preferences {"theme":"Deep Ocean"}"#,
            ]
        );
        // What runs has its state mark; nothing else has one.
        let states: Vec<(String, Option<String>)> = sample(&[]).into_iter().filter(|line| line.state.is_some()).map(|line| (line.id, line.state)).collect();
        assert_eq!(states, [("open-helper-1".to_string(), Some("needs-you".to_string())), ("open-shell-2".to_string(), Some("working".to_string()))]);
        // Every line has an id of its own.
        let mut ids: Vec<String> = sample(&[]).into_iter().map(|line| line.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), sample(&[]).len());
    }

    #[test]
    fn nothing_open_and_nothing_to_start_lists_no_line_for_them() {
        let none = lines(&Sources { pages: &[], running: &[], instances: &[], kinds: &[], engines: &[], variations: &[], themes: &[], instance: None, session: None, keys: &[], mac: true, language: &dry_core::ui::LANGUAGES[0] });
        // What goes to the next thing that needs the person, and what the
        // workspace's panes can be told: those are always there.
        assert_eq!(said(&none)[0], "Next that needs you (go): open_next_waiting");
        assert_eq!(none.len(), 1 + WORKSPACE.len());
        assert!(none[1..].iter().all(|line| line.kind == "workspace"), "{:?}", said(&none));
        // A panel whose buttons are blank offers nothing.
        let idle = record("helper-1", &[("name", "helper 1"), ("stop", ""), ("retry", " ")]);
        let quiet = lines(&Sources { pages: &[], running: &[], instances: &[], kinds: &[], engines: &[], variations: &[], themes: &[], instance: Some(&idle), session: None, keys: &[], mac: true, language: &dry_core::ui::LANGUAGES[0] });
        assert_eq!(quiet.len(), none.len());
    }

    #[test]
    fn a_binding_gives_its_line_its_keys_and_one_that_is_no_lines_is_a_line_of_its_own() {
        let keys = bound("- cmd-k: open-palette\n- cmd-1: set-preferences\n  - page: home\n- cmd-shift-s: start-session\n  - kind: shell\n- cmd-j: open-next-waiting\n- cmd-9: set-preferences\n  - page: gallery\n");
        let lines = sample(&keys);
        let keyed: Vec<(&str, &str)> = lines.iter().filter_map(|line| Some((line.id.as_str(), line.keys.as_deref()?))).collect();
        assert_eq!(
            keyed,
            [
                ("page-home", "cmd-1"),
                ("next-waiting", "cmd-j"),
                // Called with some of what the line gives: the first line that starts a shell.
                ("start-shell", "cmd-shift-s"),
                // No line makes these calls, so each is one, after the rest.
                ("key-cmd-k", "cmd-k"),
                ("key-cmd-9", "cmd-9"),
            ]
        );
        let own: Vec<String> = said(&lines).into_iter().filter(|line| line.contains("(key)")).collect();
        assert_eq!(own, ["Open the palette (key) [cmd-k]: open_palette", r#"Set preferences page: gallery (key) [cmd-9]: set_preferences {"page":"gallery"}"#]);
        // Off a Mac the same keys read with ctrl.
        let pages = [("home".to_string(), "Home".to_string())];
        let elsewhere = super::lines(&Sources { pages: &pages, running: &[], instances: &[], kinds: &[], engines: &[], variations: &[], themes: &[], instance: None, session: None, keys: &keys, mac: false, language: &dry_core::ui::LANGUAGES[0] });
        assert_eq!(elsewhere[0].keys.as_deref(), Some("ctrl-1"));
        // Two chords for one call: the line has the first, and the second is
        // a line of its own, never the next line that only starts the same.
        let twice = sample(&bound("- cmd-j: start-session\n  - kind: shell\n- cmd-shift-s: start-session\n  - kind: shell\n"));
        let keyed: Vec<(&str, &str)> = twice.iter().filter_map(|line| Some((line.id.as_str(), line.keys.as_deref()?))).collect();
        assert_eq!(keyed, [("start-shell", "cmd-j"), ("key-cmd-shift-s", "cmd-shift-s")]);
        // A binding with nothing given is only the line that gives nothing too.
        let bare = sample(&bound("- cmd-e: set-preferences\n"));
        assert_eq!(bare.iter().filter(|line| line.keys.is_some()).map(|line| line.id.as_str()).collect::<Vec<_>>(), ["key-cmd-e"]);
    }

    #[test]
    fn a_record_gives_back_the_call_its_line_makes() {
        let lines = sample(&[]);
        let records = records(&lines);
        let start = records.iter().find(|record| record.id == "start-shell-embedded").unwrap();
        let made = call(start);
        assert_eq!(&*made.tool, "start_session");
        assert_eq!(&*made.with, [("kind".into(), dry_core::ui::Given::Words("shell".into())), ("mode".into(), dry_core::ui::Given::Words("embedded".into()))]);
        let next = call(records.iter().find(|record| record.id == "next-waiting").unwrap());
        assert_eq!((&*next.tool, next.with.len()), ("open_next_waiting", 0));
    }

    /// The palette of the app as it ships, on a new state: every page the
    /// list leads to, every kind and engine there is to start, every
    /// variation and theme, and every key in force, each on a line.
    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn the_shipped_palette_lists_the_pages_the_kinds_the_engines_the_look_and_every_key() {
        let store = crate::store::Database::in_memory();
        let loaded = crate::state::load(&store, &[]);
        let lines = loaded.data.records(PALETTE);
        let named = |kind: &str| lines.iter().filter(|line| *line.words("kind") == *kind).map(|line| line.words("name").to_string()).collect::<Vec<String>>();
        // In the page list's order, then a line for each pinned page that puts it back as shipped.
        assert_eq!(
            named("page"),
            ["Dashboard", "Home", "Chat", "Super agent", "Agents", "Models", "Instance", "Server", "Workspace", "Settings", "Settings / Every part", "Settings / Keys", "Settings / Pairing", "Settings / Permissions", "Settings / State", "Put Dashboard back as shipped", "Put Home back as shipped", "Put Settings back as shipped"]
        );
        assert!(!lines.iter().any(|line| line.words("name").contains("Gallery")), "the gallery is opened by its name alone");
        assert_eq!(named("start an instance"), ["New helper", "New builder", "New designer", "New coder"]);
        let kinds: Vec<String> = loaded.data.records("session-kinds").iter().map(|kind| format!("New {}", kind.words("name"))).collect();
        assert!(!kinds.is_empty() && named("start a session") == kinds, "{kinds:?}");
        assert_eq!(named("variation"), ["Light", "Dark"]);
        assert_eq!(named("theme"), loaded.look.themes.iter().map(|theme| theme.name.clone()).collect::<Vec<String>>());
        // Nothing runs and nothing is open: no line for either.
        assert!(named("instance").is_empty() && named("session").is_empty() && named("the open instance").is_empty() && named("the open session").is_empty());
        // Every key in force is on one line, as this machine's keyboard has it.
        let keyed: Vec<(String, String)> = lines.iter().filter_map(|line| Some((line.words("name").to_string(), line.some("keys")?.to_string()))).collect();
        assert_eq!(keyed.len(), loaded.keys.len(), "{keyed:?}");
        let held = if crate::keys::on_a_mac() { "cmd" } else { "ctrl" };
        for (name, key) in [("Dashboard", "1"), ("Chat", "2"), ("Super agent", "3"), ("Agents", "4"), ("Models", "5"), ("Settings", "7"), ("Next that needs you", "j"), ("Open the palette", "k"), ("New shell", "shift-s"), ("New helper", "shift-e")] {
            assert!(keyed.contains(&(name.to_string(), format!("{held}-{key}"))), "{name}: {keyed:?}");
        }
        // The lines the frame lays out are the records, a line each from the component.
        let current = overlay::CurrentPalette::of(&loaded.ui, &loaded.data);
        assert_eq!(current.lines.len(), lines.len());
        for (record, made) in current.records.iter().zip(current.lines.iter()) {
            let [node] = made.as_slice() else { panic!("{}: {made:?}", record.id) };
            let dry_core::ui::Element::ActionLine { name, about, keys, state, picked: None, call: None } = &node.element else { panic!("{node:?}") };
            assert_eq!((&**name, about.as_deref(), keys.as_deref(), state.as_deref()), (&*record.words("name"), record.some("kind").as_deref(), record.some("keys").as_deref(), record.some("state").as_deref()));
        }
    }

    /// Every line of the palette, pressed: on a state with an instance and
    /// a session, each line's call is one its tool takes, and does what the
    /// line says. (What Enter and a press on a line do: `overlay.rs` makes
    /// exactly this call.)
    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn every_line_calls_its_tool_with_its_arguments() {
        use crate::store::Store as _;
        use crate::{state, tools};
        use serde_json::json;

        let prepared = || {
            let store = crate::store::Database::in_memory();
            store.write_bytes("models/local.md", b"Here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1\n- model: small\n").unwrap();
            tools::call(&store, "start_instance", json!({})).unwrap();
            tools::call(&store, "say_to_instance", json!({ "id": "helper-1", "words": "Hi" })).unwrap();
            tools::call(&store, "start_session", json!({ "kind": "shell" })).unwrap();
            tools::call(&store, "set_preferences", json!({ "page": "home", "instance": "helper-1" })).unwrap();
            store
        };
        let press = |store: &crate::store::Database, id: &str| {
            let loaded = state::load(store, &[]);
            let line = loaded.data.records(PALETTE).iter().find(|line| line.id == id).unwrap_or_else(|| panic!("no line {id}")).clone();
            let made = call(&line);
            let given: serde_json::Value = made.with.iter().map(|(name, given)| (name.to_string(), super::words(given))).collect();
            tools::call(store, &made.tool, given)
        };
        let shows = |store: &crate::store::Database| {
            let preferences: dry_core::Preferences = state::read_or_new(store, state::PREFERENCES);
            (preferences.view.page.unwrap_or_default(), preferences.look.variation.unwrap_or_default(), preferences.look.theme.unwrap_or_default())
        };
        let ids: Vec<String> = state::load(&prepared(), &[]).data.records(PALETTE).iter().map(|line| line.id.clone()).collect();
        // What runs is listed, to open, and what the open ones can be told.
        for needed in ["open-helper-1", "open-shell-1", "stop_instance-helper-1", "stop_session-shell-1"] {
            assert!(ids.iter().any(|id| id == needed), "{needed}: {ids:?}");
        }
        for id in &ids {
            let store = prepared();
            let said = press(&store, id);
            match id.as_str() {
                // The instance is asking its model: nothing needs the person.
                "next-waiting" => assert_eq!(said, Err("Nothing needs you now.".to_string())),
                // With no window there is none to open it in: it says what it lists.
                "key-cmd-k" => assert!(said.unwrap().lines().count() >= ids.len()),
                // The workspace has one pane with one tab, the session's:
                // it can be split, and its tab closed. With no other tab
                // and no other pane, the rest say so in a sentence.
                "workspace-split-right" | "workspace-split-down" | "workspace-close-tab" => assert!(said.is_ok(), "{id}: {said:?}"),
                id if id.starts_with("workspace-") => assert!(said.as_ref().is_err_and(|why| why.ends_with('.')), "{id}: {said:?}"),
                _ => assert!(said.is_ok(), "{id}: {said:?}"),
            }
        }
        // And each does what its line says.
        let store = prepared();
        press(&store, "page-server").unwrap();
        assert_eq!(shows(&store).0, "server");
        press(&store, "page-settings-keys").unwrap();
        assert_eq!(shows(&store).0, "settings/keys");
        press(&store, "variation-dark").unwrap();
        press(&store, "theme-cat").unwrap();
        assert_eq!(shows(&store), ("settings/keys".to_string(), "dark".to_string(), "Cat".to_string()));
        press(&store, "open-helper-1").unwrap();
        assert_eq!(shows(&store).0, "workspace");
        // The workspace's own lines change its panes: the session and the
        // instance are tabs of one pane, and a split puts them side by side.
        let panes = |store: &crate::store::Database| crate::workspace::said(&crate::workspace::act::layout(store, &crate::instances::kept::Kept::new(store)));
        assert_eq!(panes(&store), "*session:shell-1 [instance:helper-1]");
        press(&store, "workspace-split-right").unwrap();
        assert_eq!(panes(&store), "row(50 [instance:helper-1] | 50 *[session:shell-1])");
        press(&store, "workspace-next-pane").unwrap();
        press(&store, "workspace-grow").unwrap();
        assert_eq!(panes(&store), "row(55 *[instance:helper-1] | 45 [session:shell-1])");
        press(&store, "workspace-only").unwrap();
        assert_eq!(panes(&store), "*[instance:helper-1] session:shell-1");
        press(&store, "start-engine-builder").unwrap();
        let preferences: dry_core::Preferences = state::read_or_new(&store, state::PREFERENCES);
        assert_eq!((preferences.view.page.as_deref(), preferences.view.instance.as_deref()), (Some("home"), Some("builder-2")), "a new instance is opened on the home page");
        assert_eq!(preferences.view.engine.as_deref(), Some("builder"), "which then shows its engine");
        // It waits for its first words, so there is nothing of it to stop: no such line.
        assert!(!state::load(&store, &[]).data.records(PALETTE).iter().any(|line| line.id == "stop_instance-builder-2"));
        press(&store, "start-shell").unwrap();
        assert_eq!(state::load(&store, &[]).data.records("sessions").len(), 2);
    }

    /// The gallery shows the palette's button, its line's element in its
    /// looks, and the component with the palette's own records in it.
    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn the_gallery_shows_the_palette_its_line_and_its_component() {
        use dry_core::ui::{Element, Node};
        let loaded = crate::state::load(&crate::store::Database::in_memory(), &[]);
        let gallery = loaded.ui.page("gallery").unwrap().fill(&loaded.data);
        fn inside<'a>(nodes: &'a [Node], found: &mut Vec<&'a Node>) {
            for node in nodes {
                found.push(node);
                if let Element::Card { holds, .. } = &node.element {
                    inside(holds, found);
                }
            }
        }
        let mut all = Vec::new();
        inside(&gallery.nodes, &mut all);
        assert_eq!(all.iter().filter(|node| matches!(node.element, Element::Palette { .. })).count(), 1);
        let lines: Vec<&&Node> = all.iter().filter(|node| matches!(node.element, Element::ActionLine { .. })).collect();
        // Its own four, then one for each record of the palette, from the component.
        let from_the_component = lines.iter().filter(|node| node.id.contains("/page-home/") || node.id.contains("/theme-") || node.id.contains("/start-")).count();
        assert!(from_the_component >= 3, "{from_the_component}");
        assert_eq!(lines.len(), 4 + loaded.data.records(PALETTE).len());
        assert!(lines.iter().any(|node| matches!(&node.element, Element::ActionLine { picked: Some(_), state: Some(state), .. } if &**state == "needs-you")));
    }

    fn names(records: &[Record], query: &str) -> Vec<String> {
        matching(query, records).into_iter().map(|at| records[at].words("name").to_string()).collect()
    }

    fn named(names: &[(&str, &str)]) -> Vec<Record> {
        names.iter().enumerate().map(|(at, (name, kind))| record(&format!("line-{at}"), &[("name", name), ("kind", kind)])).collect()
    }

    #[test]
    fn a_search_puts_names_that_start_with_the_text_first_then_word_starts_then_anywhere() {
        let lines = named(&[("Dashboard", "page"), ("New shell", "start a session"), ("shell 2", "session"), ("Marshell", "theme"), ("Settings", "page"), ("New shell in a Linux machine", "start a session")]);
        // Starts with it; then a word starts with it, in the order they were; then anywhere.
        assert_eq!(names(&lines, "she"), ["shell 2", "New shell", "New shell in a Linux machine", "Marshell"]);
        assert_eq!(names(&lines, "s"), ["shell 2", "Settings", "New shell", "New shell in a Linux machine", "Dashboard", "Marshell"]);
        // Whatever the case, of what is typed and of the name.
        assert_eq!(names(&lines, "DASH"), ["Dashboard"]);
        assert_eq!(names(&lines, "new SHELL"), ["New shell", "New shell in a Linux machine"]);
        // Nothing typed, or only spaces: every line, as it was.
        assert_eq!(matching("", &lines), [0, 1, 2, 3, 4, 5]);
        assert_eq!(matching("   ", &lines), [0, 1, 2, 3, 4, 5]);
        assert!(matching("zebra", &lines).is_empty());
    }

    #[test]
    fn every_typed_word_must_occur_in_the_line() {
        let lines = named(&[("New shell", "start a session"), ("New shell in a Linux machine", "start a session"), ("New helper", "start an instance"), ("shell 2", "session")]);
        assert_eq!(names(&lines, "new"), ["New shell", "New shell in a Linux machine", "New helper"]);
        // In any order, each a word's start.
        assert_eq!(names(&lines, "linux shell"), ["New shell in a Linux machine"]);
        assert_eq!(names(&lines, "shell new"), ["New shell", "New shell in a Linux machine"]);
        // One word that occurs nowhere leaves the line out.
        assert_eq!(names(&lines, "new zebra"), Vec::<String>::new());
        // A word of the kind counts, after the lines whose name has it.
        assert_eq!(names(&lines, "session"), ["New shell", "New shell in a Linux machine", "shell 2"]);
        assert_eq!(names(&lines, "instance"), ["New helper"]);
        assert_eq!(names(&named(&[("Sessions", "page"), ("shell 2", "session")]), "session"), ["Sessions", "shell 2"]);
    }

    #[test]
    fn a_tie_keeps_the_order_the_palette_had() {
        let lines = named(&[("Cat", "theme"), ("Corporate", "theme"), ("Cosmic", "theme"), ("claude 2", "session"), ("Abyss", "theme")]);
        assert_eq!(names(&lines, "c"), ["Cat", "Corporate", "Cosmic", "claude 2"]);
        assert_eq!(names(&lines, "co"), ["Corporate", "Cosmic"]);
        assert_eq!(names(&lines, "theme"), ["Cat", "Corporate", "Cosmic", "Abyss"]);
    }

    #[test]
    fn up_and_down_move_round_enter_runs_and_escape_closes() {
        assert_eq!((key("up", false), key("down", false), key("enter", false), key("escape", false)), (Some(Step::Up), Some(Step::Down), Some(Step::Run), Some(Step::Close)));
        assert_eq!((key("tab", false), key("tab", true)), (Some(Step::Down), Some(Step::Up)));
        // A letter is typed, and Enter with shift is nobody's here.
        assert_eq!((key("k", false), key("enter", true), key("space", false)), (None, None, None));
        assert_eq!((moved(0, 3, Step::Down), moved(2, 3, Step::Down), moved(0, 3, Step::Up), moved(1, 3, Step::Up)), (1, 0, 2, 0));
        // No line to be on, and a place past the last after the list shrank.
        assert_eq!((moved(0, 0, Step::Down), moved(7, 3, Step::Down), moved(7, 3, Step::Up), moved(7, 3, Step::Run)), (0, 0, 1, 2));
    }

    /// At every size the check draws, and with every margin a theme has,
    /// the box lies inside the work canvas, centred, and has room for a line.
    #[test]
    fn the_box_is_centred_near_the_top_and_inside_the_canvas_at_every_size() {
        let sizes = [(1280., 860.), (1024., 860.), (768., 860.), (600., 860.), (375., 860.), (1280., 420.), (375., 420.), (1280., 300.), (375., 300.)];
        for (across, down) in sizes {
            for margin in [0., 12., 24.] {
                let Place { left, top, width, most_height } = place(across, down, margin);
                assert!(left >= margin && left + width <= across - margin, "{across} by {down}, {margin}: across");
                assert!((left * 2. + width - across).abs() < 0.01, "{across} by {down}: centred");
                assert!(top >= margin && top + most_height <= down - margin + 0.01, "{across} by {down}, {margin}: down");
                assert!(top <= down / 4., "{across} by {down}: near the top");
                assert!(most_height >= 200., "{across} by {down}: room for the box and a few lines");
            }
        }
        // A wide window: as wide as it gets, and no wider.
        assert_eq!(place(1280., 860., 12.), Place { left: 320., top: 96., width: 640., most_height: 480. });
        // A phone: the canvas's width, and what is left of its height.
        assert_eq!(place(375., 300., 12.), Place { left: 12., top: 37.5, width: 351., most_height: 250.5 });
        // A window too small for any of it: nothing, not a negative size.
        assert_eq!(place(10., 10., 12.), Place { left: 5., top: 0., width: 0., most_height: 0. });
    }
}
