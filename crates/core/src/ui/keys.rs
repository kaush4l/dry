//! Reads `ui/keys.md`: which keys do what, everywhere in the app. The build
//! runs this (build.rs) beside `check` and `layout`, and the app runs it
//! again on a theme's and on the person's own file: text in, bindings or a
//! list of problems out.
//!
//! A line binds a chord to one of the app's tools, written as a button's
//! `call:` is: the tool on the line, what it is called with inside it.
//!
//! ```markdown
//! ## keys
//! - cmd-k: open-palette
//! - cmd-1: set-preferences
//!   - page: home
//! - cmd-j: nothing
//! ```
//!
//! A chord is the keys held, then the key pressed, with dashes between:
//! `cmd`, `ctrl`, `alt`, `shift`, then a letter, a digit, `f1` to `f12`, or
//! a key's name (`KEYS`). `cmd` is the Command key on a Mac; on any other
//! machine it reads as `ctrl` (`Chord::pressed`). `nothing` in place of a
//! tool takes a chord away: a later file uses it to unbind one (`layered`).
//!
//! Three files are read, the last that names a chord winning: the one the
//! app ships, the shown theme's, the person's own. A value of a theme is
//! read the same way: built in, then the theme, then yours.
//!
//! Who gets a key (`who_gets`): the app, when the chord is bound; but while
//! a terminal has the keyboard, only a chord bound with `cmd`, on a Mac.
//! Everything else there is the program's, `ctrl` chords first of all.
//!
//! The build does not know the tools, so `read` checks the chords and
//! `check_calls` the tools, given what each takes: the app's tests run it
//! on the shipped file, and the app runs it on a file it reads.

use super::outline::{self, Line};

/// The one section the file has.
const SECTION: &str = "keys";

/// What a line says in place of a tool to bind its chord to nothing.
pub const NOTHING: &str = "nothing";

/// The keys with a name of their own, and the letter each types, which is
/// how a machine names it. A letter, a digit and `f1` to `f12` are their
/// own names.
pub const KEYS: [(&str, &str); 24] = [
    ("enter", "enter"),
    ("escape", "escape"),
    ("space", "space"),
    ("tab", "tab"),
    ("backspace", "backspace"),
    ("delete", "delete"),
    ("up", "up"),
    ("down", "down"),
    ("left", "left"),
    ("right", "right"),
    ("home", "home"),
    ("end", "end"),
    ("pageup", "pageup"),
    ("pagedown", "pagedown"),
    ("comma", ","),
    ("period", "."),
    ("slash", "/"),
    ("semicolon", ";"),
    ("minus", "-"),
    ("equals", "="),
    ("backslash", "\\"),
    ("backtick", "`"),
    ("leftbracket", "["),
    ("rightbracket", "]"),
];

/// The chords no file binds, and why: the app's own, and the ones every
/// box to type in needs.
pub const KEPT: [(&str, &str); 8] = [
    ("cmd-q", "it quits the app"),
    ("cmd-w", "it closes the window"),
    ("cmd-r", "it reads the state again"),
    ("cmd-a", "it selects everything in a box"),
    ("cmd-c", "it copies"),
    ("cmd-x", "it cuts"),
    ("cmd-v", "it pastes"),
    ("cmd-z", "it takes back what was typed"),
];

/// Keys held, and the key pressed with them, as a file writes them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chord {
    pub cmd: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// The key's name, as a file writes it: `k`, `1`, `f5`, `comma`.
    pub key: String,
}

/// A chord as a machine's keyboard says it: which keys are down, and the
/// key pressed, by the name a file gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pressed {
    /// The machine's own key: Command on a Mac, the Windows key, Super.
    pub platform: bool,
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: String,
}

/// What a chord is bound to: a tool, and what it is called with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Does {
    /// The tool as the file writes it: `set-preferences`.
    pub tool: String,
    /// What it is called with, by name, as written.
    pub with: Vec<(String, String)>,
}

/// One line of the file. `does` is `None` for `nothing`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub chord: Chord,
    pub does: Option<Does>,
    /// The line it is on.
    pub number: usize,
}

/// A binding in force, and the file it comes from: `stock`, a theme's
/// name, or `yours`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InForce {
    pub chord: Chord,
    pub does: Does,
    pub from: String,
}

/// What one of the app's tools takes, as the app says it: its name as the
/// app calls it (`set_preferences`), every argument's name, and those it
/// cannot be called without.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tool {
    pub name: String,
    pub takes: Vec<String>,
    pub needs: Vec<String>,
}

/// What has the keyboard when a key is pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    /// A terminal: what is typed goes to its program.
    Terminal,
    /// Anything else: a box to type in, a button, nothing.
    Elsewhere,
}

/// Who a key press is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gets<'a> {
    /// The app: the chord is bound, and this is what it does.
    App(&'a InForce),
    /// The program in the terminal that has the keyboard.
    Terminal,
    /// Whatever has the keyboard, as if there were no keys file.
    Nobody,
}

impl Chord {
    /// Read a chord as a file writes it, or say what is wrong with it.
    pub fn read(written: &str) -> Result<Chord, String> {
        let chord = Chord::spelled(written)?;
        match KEPT.iter().find(|(kept, _)| Chord::spelled(kept).as_ref() == Ok(&chord)) {
            Some((_, why)) => Err(format!("`{written}`: kept by the app: {why}")),
            None => Ok(chord),
        }
    }

    /// As `read`, whether or not the app keeps the chord for itself.
    fn spelled(written: &str) -> Result<Chord, String> {
        let mut chord = Chord { cmd: false, ctrl: false, alt: false, shift: false, key: String::new() };
        let mut parts: Vec<&str> = written.split('-').collect();
        let key = parts.pop().unwrap_or_default();
        for held in parts {
            let seen = match held {
                "cmd" => &mut chord.cmd,
                "ctrl" => &mut chord.ctrl,
                "alt" => &mut chord.alt,
                "shift" => &mut chord.shift,
                _ => return Err(format!("`{written}`: `{held}` is not a key to hold (cmd, ctrl, alt, shift); the key pressed comes last")),
            };
            if std::mem::replace(seen, true) {
                return Err(format!("`{written}`: `{held}` is held once"));
            }
        }
        if !is_key(key) {
            let names: Vec<&str> = KEYS.iter().map(|(name, _)| *name).collect();
            return Err(format!("`{written}`: `{key}` is not a key: a letter, a digit, f1 to f12, or one of {}", names.join(", ")));
        }
        chord.key = key.to_string();
        // A key alone is typed, in a box or a terminal: only a function
        // key does nothing there.
        match chord.cmd || chord.ctrl || chord.alt || is_function(key) {
            true => Ok(chord),
            false => Err(format!("`{written}`: hold cmd, ctrl or alt with it; a key alone is typed")),
        }
    }

    /// The chord as a file writes it, the held keys in one order, so two
    /// spellings of one chord read the same: `shift-cmd-n` is `cmd-shift-n`.
    pub fn written(&self) -> String {
        let held = [(self.cmd, "cmd-"), (self.ctrl, "ctrl-"), (self.alt, "alt-"), (self.shift, "shift-")];
        held.iter().filter(|(down, _)| *down).map(|(_, name)| *name).chain([self.key.as_str()]).collect()
    }

    /// The chord as this machine's keyboard says it. On a Mac `cmd` is the
    /// Command key; on any other machine it reads as `ctrl`.
    pub fn pressed(&self, mac: bool) -> Pressed {
        Pressed { platform: self.cmd && mac, control: self.ctrl || (self.cmd && !mac), alt: self.alt, shift: self.shift, key: self.key.clone() }
    }
}

impl Pressed {
    /// The chord as the window's toolkit writes one (`cmd-k`, `ctrl-,`):
    /// what the element `kbd` is given, so it shows the machine's own signs.
    pub fn shown(&self) -> String {
        let held = [(self.platform, "cmd-"), (self.control, "ctrl-"), (self.alt, "alt-"), (self.shift, "shift-")];
        let key = KEYS.iter().find(|(name, _)| *name == self.key).map_or(self.key.as_str(), |(_, typed)| *typed);
        held.iter().filter(|(down, _)| *down).map(|(_, name)| *name).chain([key]).collect()
    }
}

/// The name a file gives the key a machine names `typed`: `comma` for `,`,
/// and a letter, a digit or `f5` as it is. `None` for a key no file names.
pub fn key_named(typed: &str) -> Option<&str> {
    match KEYS.iter().find(|(_, known)| *known == typed) {
        Some((name, _)) => Some(name),
        None => Some(typed).filter(|typed| is_key(typed)),
    }
}

/// Whether `key` is a key a chord may end in.
fn is_key(key: &str) -> bool {
    let one = key.len() == 1 && key.chars().all(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit());
    one || is_function(key) || KEYS.iter().any(|(name, _)| *name == key)
}

/// `f1` to `f12`.
fn is_function(key: &str) -> bool {
    key.strip_prefix('f').and_then(|number| number.parse::<u8>().ok()).is_some_and(|number| (1..=12).contains(&number) && key == format!("f{number}"))
}

/// Read a keys file: its bindings, in order, or every problem in it, each
/// with its line. Refused: a chord written wrong, a chord bound twice, a
/// line with no tool, and anything that is not `- chord: tool` with
/// `- name: words` inside. Whether the tools are the app's, `check_calls`
/// says.
pub fn read(file: &str, text: &str) -> Result<Vec<Binding>, Vec<String>> {
    let outline = outline::read(text);
    let mut problems: Vec<String> = outline.problems.iter().map(|(number, problem)| format!("{file}, line {number}: {problem}")).collect();
    let mut add = |number: usize, problem: String| problems.push(format!("{file}, line {number}: {problem}"));
    if outline.about.is_empty() {
        add(1, "say what it is, in words, first".to_string());
    }
    let mut bindings: Vec<Binding> = Vec::new();
    for section in &outline.sections {
        if section.name != SECTION {
            add(section.number, format!("`## {}`: the file has one section, `## {SECTION}`", section.name));
            continue;
        }
        for line in &section.lines {
            let chord = match Chord::read(&line.key) {
                Ok(chord) => chord,
                Err(problem) => {
                    add(line.number, problem);
                    continue;
                }
            };
            if let Some(first) = bindings.iter().find(|bound| bound.chord == chord) {
                add(line.number, format!("`{}` is bound twice: line {} binds it too", chord.written(), first.number));
                continue;
            }
            match does(line) {
                Ok(does) => bindings.push(Binding { chord, does, number: line.number }),
                Err(found) => found.into_iter().for_each(|(number, problem)| add(number, problem)),
            }
        }
    }
    if problems.is_empty() { Ok(bindings) } else { Err(problems) }
}

/// What the line's chord does: the tool on it and the words inside it;
/// `None` for `nothing`. Or what is wrong, each with its line.
fn does(line: &Line) -> Result<Option<Does>, Vec<(usize, String)>> {
    let Some(tool) = line.value.as_deref() else {
        return Err(vec![(line.number, format!("`{}` needs a tool to call, or `{NOTHING}`", line.key))]);
    };
    let mut problems = Vec::new();
    if !outline::is_name(tool) {
        problems.push((line.number, format!("`{tool}`: a tool's name is lower-case words with dashes between, as a button's `call:` writes it")));
    }
    if tool == NOTHING && let Some(inner) = line.inside.first() {
        problems.push((inner.number, format!("nothing sits inside `{NOTHING}`")));
    }
    let mut with: Vec<(String, String)> = Vec::new();
    for given in &line.inside {
        if let Some(deeper) = given.inside.first() {
            problems.push((deeper.number, format!("nothing sits inside `{}`: a key gives a tool words only", given.key)));
        }
        if with.iter().any(|(name, _)| *name == given.key) {
            problems.push((given.number, format!("`{}` is given twice", given.key)));
        }
        match &given.value {
            Some(words) => with.push((given.key.clone(), words.clone())),
            None => problems.push((given.number, format!("`{}` needs a value", given.key))),
        }
    }
    match problems.is_empty() {
        true => Ok((tool != NOTHING).then(|| Does { tool: tool.to_string(), with })),
        false => Err(problems),
    }
}

/// What is wrong with the calls `bindings` make, given what each of the
/// app's `tools` takes: a tool there is none of, an argument the tool does
/// not take, and one it cannot be called without. One line each.
pub fn check_calls(file: &str, bindings: &[Binding], tools: &[Tool]) -> Vec<String> {
    let mut problems = Vec::new();
    for (binding, does) in bindings.iter().filter_map(|binding| Some((binding, binding.does.as_ref()?))) {
        let at = format!("{file}, line {}: `{}`", binding.number, binding.chord.written());
        let called = as_called(&does.tool);
        let Some(tool) = tools.iter().find(|tool| tool.name == called) else {
            problems.push(format!("{at}: {}: no tool by that name (`dry --tools` lists them)", does.tool));
            continue;
        };
        for (name, _) in does.with.iter().filter(|(name, _)| !tool.takes.contains(&as_called(name))) {
            problems.push(format!("{at}: {} takes no `{name}` ({})", does.tool, tool.takes.join(", ")));
        }
        for needed in tool.needs.iter().filter(|needed| !does.with.iter().any(|(name, _)| as_called(name) == **needed)) {
            problems.push(format!("{at}: {} needs `{needed}`", does.tool));
        }
    }
    problems
}

/// A name as the app calls it: `set_preferences` for `set-preferences`.
pub fn as_called(name: &str) -> String {
    name.replace('-', "_")
}

/// The bindings in force, from the files read, the first the app's own
/// and each later one over it: a chord a later file binds replaces the
/// earlier binding where it stood, a new chord follows the rest, and
/// `nothing` takes a chord away. Each says the file it comes from.
pub fn layered(layers: &[(&str, &[Binding])]) -> Vec<InForce> {
    let mut bound: Vec<InForce> = Vec::new();
    for (from, bindings) in layers {
        for binding in bindings.iter() {
            let at = bound.iter().position(|known| known.chord == binding.chord);
            let now = binding.does.clone().map(|does| InForce { chord: binding.chord.clone(), does, from: from.to_string() });
            match (at, now) {
                (Some(at), Some(now)) => bound[at] = now,
                (Some(at), None) => drop(bound.remove(at)),
                (None, Some(now)) => bound.push(now),
                (None, None) => {}
            }
        }
    }
    bound
}

/// Who gets the key press `pressed`, with `bound` in force, on a Mac or
/// not. A chord that is not bound is nobody's: it goes where it would with
/// no keys file, which in a terminal is the program. A bound chord is the
/// app's, except while a terminal has the keyboard: there only one bound
/// with `cmd`, on a Mac, is, so the palette and the pages are reached from
/// inside a terminal and every `ctrl` chord stays the program's. (Off a
/// Mac `cmd` reads as `ctrl`, so there a terminal keeps every chord: the
/// person presses outside it first, or uses the palette's button.)
pub fn who_gets<'a>(pressed: &Pressed, focus: Focus, mac: bool, bound: &'a [InForce]) -> Gets<'a> {
    let binding = bound.iter().find(|one| one.chord.pressed(mac) == *pressed);
    match (binding, focus) {
        (Some(binding), Focus::Elsewhere) => Gets::App(binding),
        (Some(binding), Focus::Terminal) if mac && binding.chord.cmd => Gets::App(binding),
        (_, Focus::Terminal) => Gets::Terminal,
        (None, Focus::Elsewhere) => Gets::Nobody,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(written: &str) -> Chord {
        Chord::read(written).unwrap()
    }

    fn keys(lines: &str) -> Result<Vec<Binding>, Vec<String>> {
        read("keys.md", &format!("Which keys do what.\n## keys\n{lines}"))
    }

    fn wrong(lines: &str) -> Vec<String> {
        keys(lines).unwrap_err()
    }

    #[test]
    fn a_line_binds_a_chord_to_a_tool_and_what_it_is_called_with() {
        let bound = keys("- cmd-k: open-palette\n- cmd-1: set-preferences\n  - page: home\n- cmd-shift-s: start-session\n  - kind: shell\n  - mode: native\n").unwrap();
        let said: Vec<(String, &str, usize)> = bound.iter().map(|one| (one.chord.written(), one.does.as_ref().unwrap().tool.as_str(), one.number)).collect();
        assert_eq!(said, [("cmd-k".to_string(), "open-palette", 3), ("cmd-1".to_string(), "set-preferences", 4), ("cmd-shift-s".to_string(), "start-session", 6)]);
        assert_eq!(bound[1].does.as_ref().unwrap().with, [("page".to_string(), "home".to_string())]);
        assert_eq!(bound[2].does.as_ref().unwrap().with.len(), 2);
        // `nothing` binds the chord to no tool.
        assert_eq!(keys("- cmd-j: nothing\n").unwrap()[0].does, None);
        // No line at all is a file that binds nothing.
        assert_eq!(keys(""), Ok(Vec::new()));
    }

    #[test]
    fn a_chord_is_keys_held_then_one_key() {
        assert_eq!(chord("cmd-k"), Chord { cmd: true, ctrl: false, alt: false, shift: false, key: "k".into() });
        // The held keys in any order are one chord, written one way.
        assert_eq!(chord("shift-cmd-n"), chord("cmd-shift-n"));
        assert_eq!(chord("shift-alt-ctrl-cmd-comma").written(), "cmd-ctrl-alt-shift-comma");
        // A function key needs nothing held.
        assert_eq!(chord("f5").written(), "f5");
        assert_eq!(chord("shift-f12").written(), "shift-f12");
    }

    #[test]
    fn a_chord_written_wrong_is_refused_and_says_why() {
        let refused = |written: &str| Chord::read(written).unwrap_err();
        assert_eq!(refused("cmd-kk"), "`cmd-kk`: `kk` is not a key: a letter, a digit, f1 to f12, or one of enter, escape, space, tab, backspace, delete, up, down, left, right, home, end, pageup, pagedown, comma, period, slash, semicolon, minus, equals, backslash, backtick, leftbracket, rightbracket");
        assert_eq!(refused("super-k"), "`super-k`: `super` is not a key to hold (cmd, ctrl, alt, shift); the key pressed comes last");
        assert_eq!(refused("k-cmd"), "`k-cmd`: `k` is not a key to hold (cmd, ctrl, alt, shift); the key pressed comes last");
        assert_eq!(refused("cmd-cmd-k"), "`cmd-cmd-k`: `cmd` is held once");
        assert_eq!(refused("k"), "`k`: hold cmd, ctrl or alt with it; a key alone is typed");
        assert_eq!(refused("shift-k"), "`shift-k`: hold cmd, ctrl or alt with it; a key alone is typed");
        assert_eq!(refused("f13"), "`f13`: `f13` is not a key: a letter, a digit, f1 to f12, or one of enter, escape, space, tab, backspace, delete, up, down, left, right, home, end, pageup, pagedown, comma, period, slash, semicolon, minus, equals, backslash, backtick, leftbracket, rightbracket");
        assert!(Chord::read("f01").is_err() && Chord::read("cmd-").is_err() && Chord::read("").is_err());
        // In a file the problem names its line.
        assert_eq!(wrong("- cmd-kk: open-palette\n"), [format!("keys.md, line 3: {}", refused("cmd-kk"))]);
    }

    #[test]
    fn the_apps_own_chords_and_the_ones_every_box_needs_are_not_bound() {
        assert_eq!(Chord::read("cmd-w").unwrap_err(), "`cmd-w`: kept by the app: it closes the window");
        assert_eq!(Chord::read("cmd-q").unwrap_err(), "`cmd-q`: kept by the app: it quits the app");
        assert_eq!(Chord::read("cmd-v").unwrap_err(), "`cmd-v`: kept by the app: it pastes");
        // With more held it is another chord.
        assert!(Chord::read("cmd-shift-w").is_ok() && Chord::read("ctrl-w").is_ok());
        for (kept, _) in KEPT {
            assert!(Chord::read(kept).is_err(), "{kept}");
        }
    }

    #[test]
    fn one_chord_bound_twice_in_one_file_is_refused() {
        assert_eq!(wrong("- cmd-k: open-palette\n- cmd-j: open-next-waiting\n- cmd-k: start-instance\n"), ["keys.md, line 5: `cmd-k` is bound twice: line 3 binds it too"]);
        // However its held keys are ordered.
        assert_eq!(wrong("- cmd-shift-n: start-instance\n- shift-cmd-n: nothing\n"), ["keys.md, line 4: `cmd-shift-n` is bound twice: line 3 binds it too"]);
    }

    #[test]
    fn a_line_that_is_no_binding_is_refused() {
        assert_eq!(wrong("- cmd-k\n"), ["keys.md, line 3: `cmd-k` needs a tool to call, or `nothing`"]);
        assert_eq!(wrong("- cmd-k: Open Palette\n"), ["keys.md, line 3: `Open Palette`: a tool's name is lower-case words with dashes between, as a button's `call:` writes it"]);
        assert_eq!(wrong("- cmd-1: set-preferences\n  - page\n"), ["keys.md, line 4: `page` needs a value"]);
        assert_eq!(wrong("- cmd-1: set-preferences\n  - page: home\n  - page: settings\n"), ["keys.md, line 5: `page` is given twice"]);
        assert_eq!(wrong("- cmd-1: set-preferences\n  - values: a\n    - token: b\n"), ["keys.md, line 5: nothing sits inside `values`: a key gives a tool words only"]);
        assert_eq!(wrong("- cmd-j: nothing\n  - page: home\n"), ["keys.md, line 4: nothing sits inside `nothing`"]);
        // Words first, and the one section.
        assert_eq!(read("keys.md", "## keys\n- cmd-k: open-palette\n").unwrap_err(), ["keys.md, line 1: say what it is, in words, first"]);
        assert_eq!(read("keys.md", "Keys.\n## chords\n- cmd-k: open-palette\n").unwrap_err(), ["keys.md, line 2: `## chords`: the file has one section, `## keys`"]);
        // Every mistake of a file is said at once.
        assert_eq!(wrong("- k: a\n- cmd-kk: b\n- cmd-k\n").len(), 3);
    }

    fn tools() -> Vec<Tool> {
        let tool = |name: &str, takes: &[&str], needs: &[&str]| Tool { name: name.to_string(), takes: takes.iter().map(|one| one.to_string()).collect(), needs: needs.iter().map(|one| one.to_string()).collect() };
        vec![tool("open_palette", &[], &[]), tool("set_preferences", &["page", "theme"], &[]), tool("start_session", &["kind", "folder", "mode"], &["kind"]), tool("open_running", &["id"], &["id"])]
    }

    #[test]
    fn an_unknown_tool_is_refused() {
        let bound = keys("- cmd-k: open-palette\n- cmd-j: open-the-pod-bay-doors\n").unwrap();
        assert_eq!(check_calls("keys.md", &bound, &tools()), ["keys.md, line 4: `cmd-j`: open-the-pod-bay-doors: no tool by that name (`dry --tools` lists them)"]);
    }

    #[test]
    fn a_missing_required_argument_is_refused() {
        let bound = keys("- cmd-e: start-session\n- cmd-o: open-running\n  - id: shell-1\n- cmd-u: start-session\n  - folder: ~/notes\n").unwrap();
        assert_eq!(check_calls("keys.md", &bound, &tools()), ["keys.md, line 3: `cmd-e`: start-session needs `kind`", "keys.md, line 6: `cmd-u`: start-session needs `kind`"]);
    }

    #[test]
    fn an_argument_the_tool_does_not_take_is_refused() {
        let bound = keys("- cmd-1: set-preferences\n  - pages: home\n- cmd-2: set-preferences\n  - page: home\n").unwrap();
        assert_eq!(check_calls("keys.md", &bound, &tools()), ["keys.md, line 3: `cmd-1`: set-preferences takes no `pages` (page, theme)"]);
        // A chord bound to nothing calls nothing, so there is nothing to check.
        assert!(check_calls("keys.md", &keys("- cmd-j: nothing\n").unwrap(), &[]).is_empty());
    }

    fn in_force(layers: &[(&str, &str)]) -> Vec<(String, String, String)> {
        let read: Vec<(&str, Vec<Binding>)> = layers.iter().map(|(from, lines)| (*from, keys(lines).unwrap())).collect();
        let layers: Vec<(&str, &[Binding])> = read.iter().map(|(from, bindings)| (*from, bindings.as_slice())).collect();
        layered(&layers).into_iter().map(|one| (one.chord.written(), one.does.tool, one.from)).collect()
    }

    const STOCK: &str = "- cmd-k: open-palette\n- cmd-j: open-next-waiting\n- cmd-1: set-preferences\n  - page: home\n";

    fn said(bound: &[(&str, &str, &str)]) -> Vec<(String, String, String)> {
        bound.iter().map(|(chord, tool, from)| (chord.to_string(), tool.to_string(), from.to_string())).collect()
    }

    #[test]
    fn a_persons_binding_replaces_the_stock_one_for_that_chord() {
        let bound = in_force(&[("stock", STOCK), ("yours", "- cmd-j: start-instance\n- cmd-e: open-palette\n")]);
        // Where the stock one stood; a new chord follows the rest.
        assert_eq!(bound, said(&[("cmd-k", "open-palette", "stock"), ("cmd-j", "start-instance", "yours"), ("cmd-1", "set-preferences", "stock"), ("cmd-e", "open-palette", "yours")]));
        // With no file of the person's, the stock ones are in force.
        assert_eq!(in_force(&[("stock", STOCK)]).len(), 3);
    }

    #[test]
    fn an_action_unbound_by_the_person_is_not_bound() {
        let bound = in_force(&[("stock", STOCK), ("yours", "- cmd-j: nothing\n- cmd-9: nothing\n")]);
        assert_eq!(bound, said(&[("cmd-k", "open-palette", "stock"), ("cmd-1", "set-preferences", "stock")]));
    }

    #[test]
    fn a_theme_sits_between_the_stock_keys_and_the_persons() {
        let bound = in_force(&[("stock", STOCK), ("Terminal", "- cmd-j: nothing\n- cmd-1: set-preferences\n  - page: server\n"), ("yours", "- cmd-j: open-palette\n- cmd-1: nothing\n")]);
        assert_eq!(bound, said(&[("cmd-k", "open-palette", "stock"), ("cmd-j", "open-palette", "yours")]));
        let themed = in_force(&[("stock", STOCK), ("Terminal", "- cmd-1: set-preferences\n  - page: server\n")]);
        assert_eq!(themed[2], ("cmd-1".to_string(), "set-preferences".to_string(), "Terminal".to_string()));
    }

    #[test]
    fn cmd_is_the_command_key_on_a_mac_and_ctrl_anywhere_else() {
        let pressed = |written: &str, mac: bool| chord(written).pressed(mac).shown();
        assert_eq!((pressed("cmd-k", true), pressed("cmd-k", false)), ("cmd-k".to_string(), "ctrl-k".to_string()));
        assert_eq!((pressed("cmd-shift-s", true), pressed("cmd-shift-s", false)), ("cmd-shift-s".to_string(), "ctrl-shift-s".to_string()));
        // `ctrl` is the same key on both; with `cmd` too, one key off a Mac.
        assert_eq!((pressed("ctrl-alt-k", true), pressed("ctrl-alt-k", false)), ("ctrl-alt-k".to_string(), "ctrl-alt-k".to_string()));
        assert_eq!(pressed("cmd-ctrl-k", false), "ctrl-k");
        // A named key shows as the letter it types.
        assert_eq!(pressed("cmd-comma", true), "cmd-,");
        assert_eq!((key_named(","), key_named("k"), key_named("f5"), key_named("enter"), key_named("é")), (Some("comma"), Some("k"), Some("f5"), Some("enter"), None));
    }

    fn bound() -> Vec<InForce> {
        let stock = keys("- cmd-k: open-palette\n- ctrl-t: start-instance\n- alt-p: open-palette\n- f5: open-next-waiting\n").unwrap();
        layered(&[("stock", &stock)])
    }

    /// The key press a machine reports for `written`, read as that machine reads `cmd`.
    fn press(written: &str, mac: bool) -> Pressed {
        chord(written).pressed(mac)
    }

    fn tool<'a>(gets: &Gets<'a>) -> &'a str {
        match gets {
            Gets::App(binding) => binding.does.tool.as_str(),
            Gets::Terminal => "the terminal",
            Gets::Nobody => "nobody",
        }
    }

    #[test]
    fn a_bound_chord_is_the_apps_while_no_terminal_has_the_keyboard() {
        let bound = bound();
        for mac in [true, false] {
            let gets = |written: &str| tool(&who_gets(&press(written, mac), Focus::Elsewhere, mac, &bound)).to_string();
            assert_eq!(gets("cmd-k"), "open-palette", "mac: {mac}");
            assert_eq!(gets("ctrl-t"), "start-instance");
            assert_eq!(gets("alt-p"), "open-palette");
            assert_eq!(gets("f5"), "open-next-waiting");
            // Not bound: it goes where it would with no keys file.
            assert_eq!(gets("cmd-e"), "nobody");
            assert_eq!(gets("cmd-shift-k"), "nobody");
        }
    }

    #[test]
    fn in_a_terminal_on_a_mac_only_a_chord_bound_with_cmd_is_the_apps() {
        let bound = bound();
        let gets = |written: &str| tool(&who_gets(&press(written, true), Focus::Terminal, true, &bound)).to_string();
        assert_eq!(gets("cmd-k"), "open-palette");
        // Bound, but with ctrl, alt or nothing held: the program's.
        assert_eq!(gets("ctrl-t"), "the terminal");
        assert_eq!(gets("alt-p"), "the terminal");
        assert_eq!(gets("f5"), "the terminal");
        // Not bound: the program's, as every key in a terminal is.
        assert_eq!(gets("cmd-e"), "the terminal");
        assert_eq!(gets("ctrl-c"), "the terminal");
    }

    #[test]
    fn in_a_terminal_off_a_mac_every_chord_stays_the_programs() {
        let bound = bound();
        // `cmd-k` reads as ctrl-k there, which is the program's to kill a line with.
        let gets = |written: &str| tool(&who_gets(&press(written, false), Focus::Terminal, false, &bound)).to_string();
        assert_eq!(gets("cmd-k"), "the terminal");
        assert_eq!(gets("ctrl-t"), "the terminal");
        assert_eq!(gets("alt-p"), "the terminal");
        // The same press outside the terminal is the app's.
        assert_eq!(tool(&who_gets(&press("cmd-k", false), Focus::Elsewhere, false, &bound)), "open-palette");
        // The Windows key held with k is no chord a file can write.
        let windows = Pressed { platform: true, control: false, alt: false, shift: false, key: "k".into() };
        assert_eq!(who_gets(&windows, Focus::Elsewhere, false, &bound), Gets::Nobody);
    }
}
