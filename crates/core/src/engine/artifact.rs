//! Artifacts: texts an engine keeps in front of itself. Each is a file in
//! its work folder, and the model is shown every one of them, as it is at
//! that moment, each time it is asked.
//!
//! ```text
//!   artifacts/plan.md   1. read ...                       plain: shown as written
//!   artifacts/now.md    kind: clock                       ──► 2026-12-17 Thursday 14:05 UTC+05:30
//!   artifacts/code.md   kind: file\npath: src/main.rs     ──► that file's text now
//!   artifacts/term.md   kind: terminal                    ──► the terminal's screen, its last lines
//!   artifacts/others.md kind: sessions                    ──► one line for each other session
//! ```
//!
//! A first line `kind: <kind>` makes an artifact live: what is kept is only
//! that line (and, for `file`, which files), and what the model is shown
//! is made anew at every ask. So the model reads the state as it is, not
//! as it was some turns ago.
//!
//! | kind       | what the host gives (`Outside`) | shows |
//! |------------|---------------------------------|-------|
//! | `clock`    | the time, and its zone          | the date, the weekday, the time |
//! | `file`     | nothing more: the same folder   | each file named, as it is now |
//! | `terminal` | the screen's text               | its last lines |
//! | `sessions` | one line a session              | those lines |
//!
//! ```text
//!   files ──► gather(folder, outside) ──► Seen ──► laid_out ──► the end of the request
//!                                          (made for one ask, then dropped)
//! ```
//!
//! `gather` is the one place a snapshot is made, and a `Seen` is never
//! written into a run: a run holds what happened, and what an artifact
//! showed at one moment did not happen to the run. That keeps
//! `Agent::want` a plain function of the run, as hosts rely on, and leaves
//! every kept run as it was. A host that has artifacts to show asks with
//! `Agent::want_seeing`.
//!
//! Artifacts are sent last, after the run, with the clock last of all, so
//! everything before them is the same text from one ask to the next. Two
//! caps keep them from filling the model's window: `MOST_OF_ONE` for each,
//! `MOST_OF_ALL` together. Past a cap, the model is told how to read the
//! rest. Shortening a run (`shorten.rs`) leaves them alone: they are
//! files, not turns.
//!
//! They live in `artifacts/`, not in the host's own `.dry/`: a folder on
//! disk refuses the engine every path under `.dry/`, which is what keeps a
//! model from rewriting its own run, and artifacts are the engine's to
//! write.
//!
//! Pure: what only a host knows comes in as `Outside`.

mod clock;
mod tool;

pub use clock::Clock;
pub use tool::ArtifactTool;

use super::tool::Folder;
use crate::ui::outline::is_name;
use serde::{Deserialize, Serialize};

/// The folder in an engine's work folder where its artifacts are kept.
pub const FOLDER: &str = "artifacts";

/// The most characters of one artifact the model is shown; past it the
/// text is cut, with a note saying how to read the rest.
pub const MOST_OF_ONE: usize = 4_000;

/// The most characters of all artifacts together; those past it are named
/// with their size only.
pub const MOST_OF_ALL: usize = 16_000;

/// The most lines of a terminal's screen an artifact shows: its last ones,
/// where the newest output is.
pub const MOST_SCREEN_LINES: usize = 40;

/// A kind of live artifact. In the order they are laid out: the clock is
/// last, because it changes every minute, and all before it stays the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    File,
    Terminal,
    Sessions,
    Clock,
}

impl Kind {
    /// Every kind, in the order a person is told them.
    pub const ALL: [Kind; 4] = [Kind::Clock, Kind::File, Kind::Terminal, Kind::Sessions];

    /// Its word in the `kind:` line.
    pub fn word(self) -> &'static str {
        match self {
            Kind::File => "file",
            Kind::Terminal => "terminal",
            Kind::Sessions => "sessions",
            Kind::Clock => "clock",
        }
    }

    /// What it shows, in the words the model reads beside its name.
    pub fn about(self) -> &'static str {
        match self {
            Kind::File => "these files as they are now",
            Kind::Terminal => "the terminal's screen now",
            Kind::Sessions => "the other sessions now",
            Kind::Clock => "the date and time now",
        }
    }

    /// The kind a word names.
    pub fn named(word: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.word() == word)
    }
}

/// One artifact as the model is shown it at one ask.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Artifact {
    pub name: String,
    /// `None`: a plain one, shown as written.
    pub kind: Option<Kind>,
    /// What a live one shows (`Kind::about`). Empty for a plain one.
    pub about: String,
    /// A plain one's text, or a live one's snapshot.
    pub body: String,
}

/// Every artifact of an engine as it is at one ask. Made by `gather`,
/// handed to `Agent::want_seeing`, and dropped.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Seen {
    pub artifacts: Vec<Artifact>,
}

/// What only a host knows, for the live kinds. A host leaves out what it
/// does not have, and an artifact of that kind says so.
// (`'a`: this only borrows the host's texts, for one `gather`.)
#[derive(Clone, Copy, Debug, Default)]
pub struct Outside<'a> {
    /// The time now.
    pub clock: Option<Clock>,
    /// The text on the session's terminal (`terminal::Screen::text`).
    pub screen: Option<&'a str>,
    /// The other sessions, a line each: its name and what it is doing.
    pub sessions: &'a [String],
}

/// What an artifact's file says it is.
pub(crate) enum Written<'a> {
    /// A text, shown as written.
    Plain,
    /// A live one: its kind, and the lines under the `kind:` line.
    Live(Kind, &'a str),
    /// Its first line is `kind:` with a word that names none.
    Unknown(&'a str),
}

/// Read what an artifact's text says it is, from its first line.
pub(crate) fn written(text: &str) -> Written<'_> {
    let (first, under) = text.split_once('\n').unwrap_or((text, ""));
    let Some(word) = first.trim().strip_prefix("kind:").map(str::trim) else {
        return Written::Plain;
    };
    match Kind::named(word) {
        Some(kind) => Written::Live(kind, under),
        None => Written::Unknown(word),
    }
}

/// The files a file artifact names, from the lines under its `kind:` line:
/// `path: src/main.rs`, one a line. `Err` is the first line that is
/// something else.
pub(crate) fn paths_of(under: &str) -> Result<Vec<&str>, &str> {
    let mut paths = Vec::new();
    for line in under.lines().map(str::trim).filter(|line| !line.is_empty()) {
        paths.push(line.strip_prefix("path:").ok_or(line)?.trim());
    }
    Ok(paths)
}

/// Where the artifact with this name is kept: `artifacts/plan.md`.
pub(crate) fn file_of(name: &str) -> String {
    format!("{FOLDER}/{name}.md")
}

/// Every kind's word: `clock, file, terminal, sessions`.
pub(crate) fn kinds() -> String {
    Kind::ALL.map(Kind::word).join(", ")
}

/// Every artifact in a folder, as it is now: the one place a snapshot is
/// made. Plain ones first, by name, then the live ones, the clock last.
///
/// A file in `artifacts/` is an artifact when its name is a name and
/// `.md`, and it is not empty (an emptied file is a removed artifact).
pub fn gather(folder: &dyn Folder, outside: &Outside) -> Seen {
    let mut artifacts = Vec::new();
    for file in folder.names(FOLDER).unwrap_or_default() {
        let Some(name) = file.strip_suffix(".md").filter(|name| is_name(name)) else { continue };
        let text = match folder.read(&file_of(name)) {
            Ok(text) if text.trim().is_empty() => continue,
            Ok(text) => text,
            // One that cannot be read is still shown, with why.
            Err(why) => why,
        };
        artifacts.push(match written(&text) {
            Written::Live(kind, under) => Artifact { name: name.to_string(), kind: Some(kind), about: kind.about().to_string(), body: snapshot(kind, under, folder, outside) },
            Written::Plain | Written::Unknown(_) => Artifact { name: name.to_string(), kind: None, about: String::new(), body: text.trim_end().to_string() },
        });
    }
    // (`None` sorts before every `Some`, and the kinds in their own order.)
    artifacts.sort_by(|one, other| (one.kind, &one.name).cmp(&(other.kind, &other.name)));
    Seen { artifacts }
}

/// What a live artifact shows now.
fn snapshot(kind: Kind, under: &str, folder: &dyn Folder, outside: &Outside) -> String {
    match kind {
        Kind::Clock => outside.clock.map_or_else(|| "The time is not known here.".to_string(), |clock| clock.to_string()),
        Kind::File => files_now(under, folder),
        Kind::Terminal => screen_now(outside.screen),
        Kind::Sessions if outside.sessions.is_empty() => "No other session.".to_string(),
        Kind::Sessions => outside.sessions.join("\n"),
    }
}

/// Each file a file artifact names, under its path, as it is now. A file
/// that cannot be read says why in its place.
fn files_now(under: &str, folder: &dyn Folder) -> String {
    let paths = match paths_of(under) {
        Ok(paths) if !paths.is_empty() => paths,
        Ok(_) => return "It names no file: after `kind: file`, a line `path: <file>` for each.".to_string(),
        Err(line) => return format!("`{line}` is not `path: <file>`."),
    };
    let mut shown = Vec::new();
    for path in paths {
        let text = folder.read(path).unwrap_or_else(|why| why);
        shown.push(format!("#### {path}\n{}", text.trim_end()));
    }
    shown.join("\n\n")
}

/// A terminal's screen, its last lines when it is long.
fn screen_now(screen: Option<&str>) -> String {
    let Some(screen) = screen else {
        return "No terminal is open.".to_string();
    };
    let lines: Vec<&str> = screen.trim_end().lines().collect();
    if lines.is_empty() {
        return "The terminal's screen is empty.".to_string();
    }
    if lines.len() <= MOST_SCREEN_LINES {
        return lines.join("\n");
    }
    let last = &lines[lines.len() - MOST_SCREEN_LINES..];
    format!("… earlier lines not shown (these are the last {MOST_SCREEN_LINES})\n{}", last.join("\n"))
}

/// The artifacts as the model reads them, each under its name, with both
/// caps kept. Empty when there are none, and then nothing is sent.
pub fn laid_out(seen: &Seen) -> String {
    let mut left = MOST_OF_ALL;
    let mut parts = Vec::new();
    for artifact in &seen.artifacts {
        let size = artifact.body.chars().count();
        // A clock is one short line, and is what the rest was ordered
        // around: it is shown whatever came before it.
        let room = if artifact.kind == Some(Kind::Clock) { size } else { left.min(MOST_OF_ONE) };
        left = left.saturating_sub(size.min(room));
        parts.push(one(artifact, size, room));
    }
    parts.join("\n\n")
}

/// One artifact's part: its heading, then its body, cut to `room`
/// characters with a note; named only when no room is left.
fn one(artifact: &Artifact, size: usize, room: usize) -> String {
    let name = &artifact.name;
    let heading = match artifact.kind {
        None => format!("### {name} ({size} characters)"),
        Some(_) => format!("### {name} — {}", artifact.about),
    };
    // How to read what is not shown: a plain one is a file, and `read` gives it.
    let read = format!("read: {{\"path\": \"{}\"}}", file_of(name));
    if room == 0 && size > 0 {
        return match artifact.kind {
            None => format!("{heading}\n\nNot shown (the artifacts are long); {read} for it."),
            Some(_) => format!("{heading}\n\nNot shown (the artifacts are long)."),
        };
    }
    if size <= room {
        return format!("{heading}\n\n{}", artifact.body);
    }
    let cut = format!("… cut: {room} of {size} characters shown");
    match artifact.kind {
        None => format!("{heading}\n\n{}\n{cut}; {read} for all of it.", first(&artifact.body, room)),
        Some(Kind::File) => format!("{heading}\n\n{}\n{cut}; read the file itself for all of it.", first(&artifact.body, room)),
        // A screen's news is at its end, so that is the part kept.
        Some(Kind::Terminal) => format!("{heading}\n\n… cut: the last {room} of {size} characters shown.\n{}", last(&artifact.body, room)),
        Some(_) => format!("{heading}\n\n{}\n{cut}.", first(&artifact.body, room)),
    }
}

/// The first characters of a text, without the spaces at their end.
fn first(text: &str, most: usize) -> String {
    let shown: String = text.chars().take(most).collect();
    shown.trim_end().to_string()
}

/// The last characters of a text.
fn last(text: &str, most: usize) -> String {
    let skipped = text.chars().count().saturating_sub(most);
    text.chars().skip(skipped).collect()
}

#[cfg(test)]
mod tests {
    use super::super::tool::MemoryFolder;
    use super::*;

    /// A folder holding these files.
    fn folder(files: &[(&str, &str)]) -> MemoryFolder {
        let mut folder = MemoryFolder::default();
        for (path, text) in files {
            folder.write(path, text).unwrap();
        }
        folder
    }

    /// 2026-11-22 14:05:30 UTC, a Sunday.
    fn sunday() -> Outside<'static> {
        Outside { clock: Some(Clock { unix: 1_795_356_330, offset: 0 }), ..Outside::default() }
    }

    fn names(seen: &Seen) -> Vec<&str> {
        seen.artifacts.iter().map(|artifact| artifact.name.as_str()).collect()
    }

    /// The body of the artifact named, as gathered.
    fn body(seen: &Seen, name: &str) -> String {
        seen.artifacts.iter().find(|artifact| artifact.name == name).map(|artifact| artifact.body.clone()).unwrap_or_else(|| panic!("no artifact {name}: {seen:?}"))
    }

    #[test]
    fn a_folder_with_no_artifacts_shows_none_and_nothing_is_laid_out() {
        assert_eq!(gather(&MemoryFolder::default(), &Outside::default()), Seen::default());
        assert_eq!(gather(&folder(&[("notes.txt", "hello")]), &Outside::default()), Seen::default());
        assert_eq!(laid_out(&Seen::default()), "");
    }

    #[test]
    fn a_plain_artifact_is_shown_as_written_under_its_name() {
        let seen = gather(&folder(&[("artifacts/plan.md", "1. read\n2. answer\n")]), &Outside::default());
        assert_eq!(seen.artifacts, [Artifact { name: "plan".into(), kind: None, about: String::new(), body: "1. read\n2. answer".into() }]);
        assert_eq!(laid_out(&seen), "### plan (17 characters)\n\n1. read\n2. answer");
    }

    #[test]
    fn only_named_files_with_something_in_them_are_artifacts() {
        let files = [
            ("artifacts/plan.md", "tea"),
            ("artifacts/removed.md", ""),
            ("artifacts/blank.md", " \n"),
            ("artifacts/Notes.md", "a name must be lower-case"),
            ("artifacts/data.json", "{}"),
            ("artifacts/deeper/inside.md", "a folder is not an artifact"),
        ];
        assert_eq!(names(&gather(&folder(&files), &Outside::default())), ["plan"]);
    }

    #[test]
    fn plain_ones_come_first_by_name_then_the_live_ones_and_the_clock_last() {
        let files = [
            ("artifacts/a-now.md", "kind: clock"),
            ("artifacts/b-code.md", "kind: file\npath: notes.txt"),
            ("artifacts/plan.md", "tea"),
            ("artifacts/a-list.md", "milk"),
            ("artifacts/z-term.md", "kind: terminal"),
            ("notes.txt", "hello\n"),
        ];
        let seen = gather(&folder(&files), &sunday());
        assert_eq!(names(&seen), ["a-list", "plan", "b-code", "z-term", "a-now"]);
        let text = laid_out(&seen);
        assert!(text.ends_with("### a-now — the date and time now\n\n2026-11-22 Sunday 14:05 UTC"), "{text}");
    }

    #[test]
    fn a_clock_reads_as_date_weekday_and_zone_and_says_so_when_no_time_is_known() {
        let now = folder(&[("artifacts/now.md", "kind: clock\n")]);
        let seen = gather(&now, &Outside { clock: Some(Clock { unix: 1_795_356_330, offset: 19_800 }), ..Outside::default() });
        assert_eq!(seen.artifacts[0], Artifact { name: "now".into(), kind: Some(Kind::Clock), about: "the date and time now".into(), body: "2026-11-22 Sunday 19:35 UTC+05:30".into() });
        assert_eq!(body(&gather(&now, &Outside::default()), "now"), "The time is not known here.");
    }

    #[test]
    fn a_file_artifact_shows_the_file_as_it_is_at_this_ask() {
        let mut files = folder(&[("artifacts/code.md", "kind: file\npath: src/main.rs\npath: notes.txt\n"), ("src/main.rs", "fn main() {}\n"), ("notes.txt", "one\n")]);
        let seen = gather(&files, &Outside::default());
        assert_eq!(body(&seen, "code"), "#### src/main.rs\nfn main() {}\n\n#### notes.txt\none");
        assert_eq!(laid_out(&seen), "### code — these files as they are now\n\n#### src/main.rs\nfn main() {}\n\n#### notes.txt\none");
        // The file changes; the artifact's own file does not; the next ask shows the change.
        files.write("notes.txt", "one\ntwo\n").unwrap();
        assert_eq!(body(&gather(&files, &Outside::default()), "code"), "#### src/main.rs\nfn main() {}\n\n#### notes.txt\none\ntwo");
        assert_eq!(files.read("artifacts/code.md").unwrap(), "kind: file\npath: src/main.rs\npath: notes.txt\n");
    }

    #[test]
    fn a_missing_file_says_so_in_its_place() {
        let files = folder(&[("artifacts/code.md", "kind: file\npath: gone.txt\npath: ../out.txt\npath: notes.txt"), ("notes.txt", "one")]);
        let shown = body(&gather(&files, &Outside::default()), "code");
        assert_eq!(shown, "#### gone.txt\ngone.txt: no such file.\n\n#### ../out.txt\n../out.txt: `..` leads out of the folder.\n\n#### notes.txt\none");
        // A file artifact written by hand, with no file or a wrong line, says what it lacks.
        let odd = folder(&[("artifacts/none.md", "kind: file\n"), ("artifacts/wrong.md", "kind: file\nnotes.txt")]);
        let seen = gather(&odd, &Outside::default());
        assert!(body(&seen, "none").starts_with("It names no file"));
        assert_eq!(body(&seen, "wrong"), "`notes.txt` is not `path: <file>`.");
    }

    #[test]
    fn a_terminal_artifact_shows_the_screen_given_and_its_last_lines_when_long() {
        let term = folder(&[("artifacts/term.md", "kind: terminal")]);
        let seen = gather(&term, &Outside { screen: Some("$ ls\nnotes.txt\n$ \n\n"), ..Outside::default() });
        // (The empty lines at its end, and the space after the last `$`, are not shown.)
        assert_eq!(body(&seen, "term"), "$ ls\nnotes.txt\n$");
        assert_eq!(laid_out(&seen), "### term — the terminal's screen now\n\n$ ls\nnotes.txt\n$");
        let long: Vec<String> = (1..=100).map(|line| format!("line {line}")).collect();
        let shown = body(&gather(&term, &Outside { screen: Some(&long.join("\n")), ..Outside::default() }), "term");
        assert!(shown.starts_with("… earlier lines not shown (these are the last 40)\nline 61\n"), "{shown}");
        assert!(shown.ends_with("\nline 100"), "{shown}");
    }

    #[test]
    fn with_no_screen_a_terminal_artifact_says_no_terminal_is_open() {
        let term = folder(&[("artifacts/term.md", "kind: terminal")]);
        assert_eq!(body(&gather(&term, &Outside::default()), "term"), "No terminal is open.");
        assert_eq!(body(&gather(&term, &Outside { screen: Some("  \n"), ..Outside::default() }), "term"), "The terminal's screen is empty.");
    }

    #[test]
    fn a_sessions_artifact_shows_a_line_for_each_other_session() {
        let others = folder(&[("artifacts/others.md", "kind: sessions")]);
        let lines = ["claude-1: waits for you".to_string(), "shell-2: running cargo test".to_string()];
        let seen = gather(&others, &Outside { sessions: &lines, ..Outside::default() });
        assert_eq!(laid_out(&seen), "### others — the other sessions now\n\nclaude-1: waits for you\nshell-2: running cargo test");
        assert_eq!(body(&gather(&others, &Outside::default()), "others"), "No other session.");
    }

    #[test]
    fn an_unknown_kind_written_by_hand_is_shown_as_the_text_it_is() {
        let seen = gather(&folder(&[("artifacts/sky.md", "kind: weather\nrain")]), &Outside::default());
        assert_eq!(seen.artifacts[0], Artifact { name: "sky".into(), kind: None, about: String::new(), body: "kind: weather\nrain".into() });
    }

    #[test]
    fn a_long_artifact_is_cut_and_says_how_to_read_the_rest() {
        let long = "x".repeat(MOST_OF_ONE + 10);
        let text = laid_out(&gather(&folder(&[("artifacts/long.md", &long)]), &Outside::default()));
        assert!(text.starts_with("### long (4010 characters)\n\nxxx"), "{}", &text[..60]);
        assert!(text.ends_with("x\n… cut: 4000 of 4010 characters shown; read: {\"path\": \"artifacts/long.md\"} for all of it."), "{}", &text[text.len() - 120..]);
        assert_eq!(text.matches('x').count(), MOST_OF_ONE);
    }

    #[test]
    fn a_long_file_or_screen_is_cut_too_a_screen_keeping_its_end() {
        let files = folder(&[("artifacts/code.md", "kind: file\npath: big.txt"), ("big.txt", &"y".repeat(5000))]);
        let text = laid_out(&gather(&files, &Outside::default()));
        assert!(text.ends_with("y\n… cut: 4000 of 5013 characters shown; read the file itself for all of it."), "{}", &text[text.len() - 100..]);
        // (A screen is cut by lines before this; one very long line still meets the cap.)
        let screen = format!("{}END", "z".repeat(5000));
        let seen = gather(&folder(&[("artifacts/term.md", "kind: terminal")]), &Outside { screen: Some(&screen), ..Outside::default() });
        let text = laid_out(&seen);
        assert!(text.starts_with("### term — the terminal's screen now\n\n… cut: the last 4000 of 5003 characters shown.\nzzz"), "{}", &text[..120]);
        assert!(text.ends_with("zEND"));
    }

    #[test]
    fn past_the_whole_cap_the_rest_are_named_only_but_the_clock_is_still_shown() {
        let part = "q".repeat(MOST_OF_ONE);
        let mut files: Vec<(String, &str)> = (0..5).map(|index| (format!("artifacts/part{index}.md"), part.as_str())).collect();
        files.push(("artifacts/code.md".into(), "kind: file\npath: notes.txt"));
        files.push(("artifacts/now.md".into(), "kind: clock"));
        files.push(("notes.txt".into(), "hello"));
        let files: Vec<(&str, &str)> = files.iter().map(|(path, text)| (path.as_str(), *text)).collect();
        let text = laid_out(&gather(&folder(&files), &sunday()));
        assert!(text.contains("### part3 (4000 characters)\n\nqqq"), "the first four fit");
        assert!(text.contains("### part4 (4000 characters)\n\nNot shown (the artifacts are long); read: {\"path\": \"artifacts/part4.md\"} for it."), "{}", &text[text.len() - 400..]);
        assert!(text.contains("### code — these files as they are now\n\nNot shown (the artifacts are long)."));
        assert!(text.ends_with("### now — the date and time now\n\n2026-11-22 Sunday 14:05 UTC"));
        assert_eq!(text.matches('q').count(), MOST_OF_ALL);
    }

    #[test]
    fn what_is_seen_is_plain_json_and_reads_back_the_same() {
        let seen = gather(&folder(&[("artifacts/plan.md", "tea"), ("artifacts/now.md", "kind: clock")]), &sunday());
        let json = serde_json::to_string(&seen).unwrap();
        assert!(json.contains(r#"{"name":"now","kind":"clock","about":"the date and time now","body":"2026-11-22 Sunday 14:05 UTC"}"#), "{json}");
        assert_eq!(serde_json::from_str::<Seen>(&json).unwrap(), seen);
    }
}
