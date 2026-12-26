//! proof.rs: what shows that an item of a checklist is done. An item may begin with the key of its proof,
//! and then the code ticks it by itself, from the calls that were made; the model's word does not.
//!
//! ```text
//! - [ ] ran(test): The tests pass            a test command ended with 0, and no file was changed since
//! - [ ] ran(bun run check): …                this command did
//! - [ ] exists(README.md): …                 there is such a file in the folder
//! - [ ] looked(1024), looked(390): …         the page was looked at that wide, and no file was changed since
//!
//! a call ─► Shown ─► is each key of the item shown? ─► ticked, and opened again once that is no longer so
//! ```
//!
//! The command that runs the tests is known by itself where it is a usual one (`is_test`); any other is named
//! once: `plan.done(ran(python3 check.py))`. Where something came after it ran last, the engine runs it once
//! more before the phase ends or the reply goes out (`react.rs`), so that nobody has to.
//!
//! What this cannot see: a program that writes a file by itself, a script say, takes no tick back. It only has
//! the tests run once more. And a text about the work (`.md`, `.txt`) takes nothing back.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::format::block;
use crate::tool::Called;

/// The calls by which an item can be shown, by their names here.
pub const RUN: &str = "terminal.run";
const OPEN: &str = "files.open";
const LOOK: &str = "preview.look";

/// What only tells of the work: a change to it takes nothing from what was seen.
const TELLS: [&str; 3] = [".md", ".txt", ".rst"];
/// What a page is made of.
const PAGE: [&str; 5] = [".html", ".jsx", ".tsx", ".vue", ".svelte"];
/// What a program is written in: a command that writes one of these changed the program.
const SOURCE: [&str; 21] = [".py", ".js", ".mjs", ".ts", ".css", ".rs", ".go", ".java", ".kt", ".swift", ".rb", ".php", ".c", ".h", ".cpp", ".cs", ".sh", ".sql", ".toml", ".lua", ".dart"];
/// Commands that change nothing, unless what they write goes into a file.
const ONLY_LOOK: [&str; 25] = ["ls", "cat", "head", "tail", "grep", "rg", "find", "wc", "pwd", "echo", "printf", "which", "sleep", "stat", "file", "du", "tree", "diff", "sed", "awk", "true", "test", "[", "date", "sort"];
/// As wide as a phone, and no wider.
const NARROW: u32 = 600;

/// What an item asks to be shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Proof {
    /// This command, `test`: whichever runs the tests.
    Ran(String),
    Exists(String),
    Looked(u32),
}

impl Proof {
    /// The keys an item begins with: `looked(1024), looked(390): The page was seen`.
    pub fn of(item: &str) -> Vec<Proof> {
        let mut found = Vec::new();
        let mut rest = item.trim_start();
        while let Some((proof, after)) = Proof::first(rest) {
            found.push(proof);
            let after = after.trim_start_matches([',', ' ']);
            rest = after.strip_prefix("and ").unwrap_or(after);
        }
        found
    }

    fn first(text: &str) -> Option<(Proof, &str)> {
        let (key, rest) = text.split_once('(')?;
        let (of, after) = rest.split_once(')')?;
        let of = of.trim().trim_matches(['`', '"']);
        let proof = match key {
            _ if of.is_empty() => return None,
            "ran" => Proof::Ran(of.to_string()),
            "exists" => Proof::Exists(of.trim_start_matches("./").to_string()),
            "looked" => Proof::Looked(of.trim_end_matches("px").trim().parse().ok()?),
            _ => return None,
        };
        Some((proof, after))
    }

    /// The call without which nothing can show it.
    pub fn needs(&self) -> &'static str {
        match self {
            Proof::Ran(_) => RUN,
            Proof::Exists(_) => OPEN,
            Proof::Looked(_) => LOOK,
        }
    }
}

/// The command in `ran(python3 check.py)`, where that is all there is.
pub fn named(input: &str) -> Option<String> {
    let of = input.trim().strip_prefix("ran(")?.strip_suffix(')')?.trim().trim_matches(['`', '"']).trim();
    (!of.is_empty() && of != "test").then(|| of.to_string())
}

/// A command that was run, and what came of it last.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Ran {
    /// With the folder it was run in: `cd habits && bun test`.
    pub command: String,
    /// Its exit code; none where it is not known: it was never run, or only inside a pipe that has its own.
    #[serde(default)]
    pub exit: Option<i32>,
    /// No file was changed since.
    #[serde(default)]
    pub is_so_still: bool,
    /// The agent said that this is how it is tried.
    #[serde(default)]
    is_named: bool,
    /// How much had been changed by then, and how much may have been.
    #[serde(skip)]
    at: (usize, usize),
}

/// What the calls showed until now.
#[derive(Debug, Clone, Default)]
pub struct Shown {
    runs: Vec<Ran>,
    /// The files that were written or opened.
    files: BTreeSet<String>,
    /// How wide the page was looked at since the last change; none: as wide as a desk's screen.
    looks: Vec<Option<u32>>,
    is_page: bool,
    /// Something was started that may answer with a page.
    is_served: bool,
    /// How often a file of the program was changed, and how often something was done that may have changed one.
    changed: usize,
    done: usize,
}

impl Shown {
    /// One more call was made, by whoever.
    pub fn called(&mut self, called: &Called) {
        let path = |most| block::parts(&called.input, most).ok().and_then(|parts| Some(parts.first()?.text.trim().trim_start_matches("./").to_string()));
        match called.name.as_str() {
            RUN => self.ran(&called.input, exit_of(called)),
            _ if called.has_failed() => {}
            "files.write" | "files.edit" => {
                let Some(path) = path(if called.name == "files.write" { 2 } else { 3 }) else { return };
                if !ends(&path, &TELLS) {
                    self.is_changed();
                }
                self.is_page |= ends(&path, &PAGE);
                self.files.insert(path);
            }
            OPEN => self.files.extend(path(1)),
            LOOK => {
                self.is_page = true;
                let width = block::parts(&called.input, 2).ok().and_then(|parts| parts.get(1)?.text.trim().trim_end_matches("px").trim().parse().ok());
                self.looks.push(width);
            }
            "terminal.start" => {
                self.is_served = true;
                self.done += 1;
            }
            _ => {}
        }
    }

    fn is_changed(&mut self) {
        self.changed += 1;
        self.done += 1;
        self.looks.clear();
    }

    /// The parts of one command line, one after the other. Of each it is known whether it went well only where
    /// the exit code says so.
    fn ran(&mut self, input: &str, exit: Option<i32>) {
        let pieces = pieces(input);
        let mut before = String::new();
        for (at, piece) in pieces.iter().enumerate() {
            let is_reached = at == 0 || pieces[at - 1].then != Then::Else;
            let is_told = is_reached && pieces[at..].iter().all(|piece| matches!(piece.then, Then::And | Then::End));
            // (What went wrong may be what came after it.)
            let exit = exit.filter(|exit| is_told && (*exit == 0 || piece.then == Then::End));
            let words = words(&piece.command);
            let first = words.first().map_or("", |word| name(word));
            if first == "cd" || first == "export" {
                before += &format!("{} && ", piece.command);
                continue;
            }
            let written = written(&words);
            if written.iter().any(|path| ends(path, &SOURCE) || ends(path, &PAGE)) {
                self.is_page |= written.iter().any(|path| ends(path, &PAGE));
                self.is_changed();
            } else if !written.is_empty() || (!ONLY_LOOK.contains(&first) && !is_test(&words)) {
                self.done += 1;
            }
            match first {
                "rm" => self.files.retain(|file| !written.contains(file)),
                _ => self.files.extend(written),
            }
            if ONLY_LOOK.contains(&first) {
                continue;
            }
            let command = format!("{before}{}", piece.command);
            let was = self.runs.iter().position(|ran| ran.command == command).map(|at| self.runs.remove(at));
            self.runs.push(Ran { is_named: was.is_some_and(|was| was.is_named), command, exit, is_so_still: true, at: (self.changed, self.done) });
        }
    }

    /// The agent names the command that shows it.
    pub fn names(&mut self, command: &str) {
        let at = self.runs.iter().rposition(|ran| ran.command.contains(command));
        let ran = at.map_or_else(|| Ran { command: command.to_string(), ..Ran::default() }, |at| self.runs.remove(at));
        self.runs.push(Ran { is_named: true, ..ran });
    }

    /// The work begins anew, or goes back: what was seen before is seen again.
    pub fn is_over(&mut self) {
        self.is_changed();
    }

    /// The last run of what this key asks for.
    fn run_of(&self, key: &str) -> Option<&Ran> {
        let is_it = |ran: &&Ran| if key == "test" { ran.is_named || is_test(&words(last_of(&ran.command))) } else { ran.command.contains(key) };
        self.runs.iter().rfind(is_it)
    }

    /// The same, as it stands now.
    pub fn ran_for(&self, key: &str) -> Option<Ran> {
        self.run_of(key).map(|ran| Ran { is_so_still: ran.exit.is_some() && ran.at.0 == self.changed, ..ran.clone() })
    }

    /// The command to run once more for this key, before its item counts: something came after it, or how it went
    /// is not known. Never one that only has the key in it: it may add something each time.
    pub fn to_run(&self, key: &str) -> Option<String> {
        let ran = self.run_of(key)?;
        let is_all = ran.is_named || is_test(&words(last_of(&ran.command))) || last_of(&ran.command) == key;
        (is_all && (ran.exit.is_none() || ran.at != (self.changed, self.done))).then(|| ran.command.clone())
    }

    /// `is_there`: whether the folder has a file of this name, where that is known.
    pub fn shows(&self, proof: &Proof, is_there: &dyn Fn(&str) -> Option<bool>) -> bool {
        match proof {
            Proof::Ran(key) => self.ran_for(key).is_some_and(|ran| ran.exit == Some(0) && ran.is_so_still),
            // (What is there was looked at before the last prompt, and it may have been written since.)
            Proof::Exists(file) => self.files.iter().any(|known| is_named(known, file)) || is_there(file) == Some(true),
            Proof::Looked(wide) => self.looks.iter().any(|look| (look.unwrap_or(NARROW) < NARROW) == (*wide < NARROW)),
        }
    }

    /// Whether this can be asked for here: a page is looked at only where there is one.
    pub fn may_show(&self, proof: &Proof, is_there: &dyn Fn(&str) -> Option<bool>) -> bool {
        !matches!(proof, Proof::Looked(_)) || self.is_page || is_there("index.html") == Some(true)
    }

    /// There is no page to look at: the folder is known to have none, none was written, and nothing was started that may
    /// answer with one.
    pub fn has_no_page(&self, is_there: &dyn Fn(&str) -> Option<bool>) -> bool {
        !self.is_served && !self.is_page && is_there("index.html") == Some(false)
    }

    /// What is missing of a proof that is not there, in words for who works.
    pub fn missing(&self, proof: &Proof) -> String {
        match proof {
            Proof::Ran(key) => match (self.to_run(key), self.ran_for(key)) {
                (Some(command), _) => format!("`{command}` is run for you when you go on"),
                (None, Some(Ran { command, exit: Some(STOPPED), .. })) => format!("`{command}` took too long and was stopped"),
                (None, Some(Ran { command, exit: Some(exit), .. })) if exit != 0 => format!("`{command}` ended with exit {exit}"),
                (None, Some(Ran { command, .. })) => format!("a file was changed since `{command}` ran"),
                (None, None) if key == "test" => "no tests were run yet; where the command is an unusual one, name it once: plan.done(ran(python3 check.py))".to_string(),
                (None, None) => format!("`{key}` was not run yet"),
            },
            Proof::Exists(file) => format!("there is no {file} in the folder"),
            Proof::Looked(wide) => format!("no preview.look at {wide} since the last change"),
        }
    }
}

/// Whether a path is this file, or one of this name in some folder.
pub fn is_named(path: &str, file: &str) -> bool {
    path.strip_suffix(file).is_some_and(|before| before.is_empty() || before.ends_with('/'))
}

/// Whether this command only shows what stands in files.
pub fn only_reads(command: &str) -> bool {
    let reads = |words: &[String]| match words.first().map_or("", |word| name(word)) {
        "cd" | "cat" | "head" | "tail" | "nl" | "less" | "more" | "bat" => written(words).is_empty(),
        "sed" => words.get(1).is_some_and(|word| word == "-n"),
        _ => false,
    };
    let pieces = pieces(command);
    !pieces.is_empty() && pieces.iter().all(|piece| reads(&words(&piece.command)))
}

fn ends(path: &str, with: &[&str]) -> bool {
    with.iter().any(|end| path.ends_with(end))
}

/// The exit code of one that was stopped, since it took too long.
const STOPPED: i32 = -1;

/// The exit code a command's result says last; none of one that never ran.
fn exit_of(called: &Called) -> Option<i32> {
    if called.has_failed() && called.result.contains("[stopped") {
        return Some(STOPPED);
    }
    called.result.rsplit_once("[exit ")?.1.split_once(']')?.0.parse().ok()
}

/// The command without the folder it is run in.
fn last_of(command: &str) -> &str {
    command.rsplit(" && ").next().unwrap_or(command)
}

/// `/usr/bin/python3` is `python3`.
fn name(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

/// Whether this runs tests, by how such commands are written.
fn is_test(words: &[String]) -> bool {
    let mut words: Vec<&str> = words.iter().map(String::as_str).collect();
    // `CI=1 timeout 60 npx vitest`
    while let Some(first) = words.first() {
        let is_before = first.split_once('=').is_some_and(|(name, _)| name.chars().all(|letter| letter.is_ascii_uppercase() || letter == '_'));
        let taken = match name(first) {
            _ if is_before => 1,
            "timeout" => 2,
            "npx" | "bunx" | "env" | "time" => 1,
            "uv" | "poetry" if words.get(1) == Some(&"run") => 2,
            _ => break,
        };
        words.drain(..taken.min(words.len()));
    }
    let [first, rest @ ..] = &words[..] else { return false };
    let first = name(first);
    let is_test_file = |word: &str| {
        let Some((stem, _)) = name(word).rsplit_once('.') else { return false };
        ["test", "tests"].contains(&stem) || stem.starts_with("test_") || [".test", "_test", ".spec"].iter().any(|end| stem.ends_with(end))
    };
    let second = rest.first().copied().unwrap_or_default();
    match first {
        "pytest" | "jest" | "vitest" | "mocha" | "ctest" | "phpunit" | "rspec" | "tox" => true,
        "node" if rest.contains(&"--test") => true,
        _ if first.starts_with("python") => rest.windows(2).any(|two| two[0] == "-m" && ["unittest", "pytest"].contains(&two[1])) || rest.iter().find(|word| !word.starts_with('-')).is_some_and(|word| is_test_file(word)),
        "bun" | "npm" | "pnpm" | "yarn" | "deno" | "cargo" | "go" | "swift" | "dotnet" | "make" | "mix" | "zig" | "gradle" | "gradlew" | "mvn" if second.starts_with("test") => true,
        "bun" | "npm" | "pnpm" | "yarn" if second == "run" => rest.get(1).is_some_and(|script| script.starts_with("test")),
        "node" | "bun" | "sh" | "bash" | "ruby" | "php" => is_test_file(second),
        _ => is_test_file(first),
    }
}

/// The files this command writes, as far as its words say so.
fn written(words: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    for (at, word) in words.iter().enumerate() {
        let into = word.trim_start_matches(|letter: char| letter.is_ascii_digit()).strip_prefix('>').map(|rest| rest.trim_start_matches('>'));
        match into {
            Some("") => found.extend(words.get(at + 1).cloned()),
            Some(into) if !into.starts_with('&') => found.push(into.to_string()),
            _ => {}
        }
    }
    let first = words.first().map_or("", |word| name(word));
    let is_in_place = first == "sed" && words.iter().any(|word| word.starts_with("-i"));
    if is_in_place || ["tee", "cp", "mv", "rm"].contains(&first) {
        found.extend(words[1..].iter().filter(|word| !word.starts_with('-') && !word.contains([' ', '>'])).cloned());
    }
    found.retain(|path| !path.starts_with("/dev/") && !path.starts_with("/tmp/"));
    found.into_iter().map(|path| path.trim_start_matches("./").to_string()).collect()
}

/// What stands between a command and the next.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Then {
    /// `&&`
    And,
    /// `||`
    Else,
    /// `;`, a pipe, a line: its own exit code is not that of the whole.
    Any,
    End,
}

#[derive(Debug, PartialEq)]
struct Piece {
    command: String,
    then: Then,
}

/// The commands of a line, or of several, without the texts that are given to them (`<<EOF`).
fn pieces(line: &str) -> Vec<Piece> {
    let (mut found, mut now, mut quote, mut deep) = (Vec::new(), String::new(), None, 0usize);
    let mut text_ends: Option<String> = None;
    let letters: Vec<char> = line.chars().collect();
    let mut at = 0;
    while at < letters.len() {
        let (letter, next) = (letters[at], letters.get(at + 1).copied());
        let mut then = None;
        match letter {
            '\\' if quote != Some('\'') => {
                now.extend([Some(letter), next].into_iter().flatten());
                at += 2;
                continue;
            }
            _ if quote.is_some() => quote = quote.filter(|quote| *quote != letter),
            '\'' | '"' => quote = Some(letter),
            '(' => deep += 1,
            ')' => deep = deep.saturating_sub(1),
            '<' if next == Some('<') && letters.get(at + 2) != Some(&'<') => {
                let rest: String = letters[at + 2..].iter().collect();
                let word = rest.trim_start_matches(['-', '~', ' ']).split_whitespace().next().unwrap_or_default();
                text_ends = Some(word.trim_matches(['\'', '"']).to_string());
            }
            '\n' => {
                if let Some(end) = text_ends.take() {
                    let rest: String = letters[at + 1..].iter().collect();
                    at += rest.split_inclusive('\n').take_while(|line| line.trim() != end).chain([end.as_str()]).map(|line| line.chars().count()).sum::<usize>();
                }
                then = Some((Then::Any, 1));
            }
            _ if deep > 0 => {}
            '&' if next == Some('&') => then = Some((Then::And, 2)),
            '|' if next == Some('|') => then = Some((Then::Else, 2)),
            // (`2>&1` and `&> file` are where it writes to.)
            '&' if now.ends_with('>') || next == Some('>') => {}
            ';' | '|' | '&' => then = Some((Then::Any, 1)),
            _ => {}
        }
        match then {
            Some((then, long)) => {
                found.push(Piece { command: std::mem::take(&mut now), then });
                at += long;
            }
            None => {
                now.push(letter);
                at += 1;
            }
        }
    }
    found.push(Piece { command: now, then: Then::End });
    found.iter_mut().for_each(|piece| piece.command = piece.command.trim().to_string());
    found.retain(|piece| !piece.command.is_empty() && !piece.command.starts_with('#'));
    // (A `;` or a line's end after the last is none between two.)
    if let Some(last) = found.last_mut() {
        last.then = Then::End;
    }
    found
}

/// The words of a command, each without its quotes.
fn words(command: &str) -> Vec<String> {
    let (mut found, mut now, mut quote, mut is_word) = (Vec::new(), String::new(), None, false);
    for letter in command.chars() {
        match letter {
            _ if quote == Some(letter) => quote = None,
            _ if quote.is_some() => now.push(letter),
            '\'' | '"' => (quote, is_word) = (Some(letter), true),
            _ if letter.is_whitespace() => {
                if is_word {
                    found.push(std::mem::take(&mut now));
                }
                is_word = false;
            }
            _ => {
                now.push(letter);
                is_word = true;
            }
        }
    }
    if is_word {
        found.push(now);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn called(name: &str, input: &str, came: &str) -> Called {
        Called::new(name, input, if came.contains("[exit 0]") || !came.contains('[') { Ok(came.to_string()) } else { Err(came.to_string()) })
    }

    fn shown(calls: &[(&str, &str, &str)]) -> Shown {
        let mut shown = Shown::default();
        calls.iter().for_each(|(name, input, came)| shown.called(&called(name, input, came)));
        shown
    }

    fn is(shown: &Shown, item: &str) -> bool {
        Proof::of(item).iter().all(|proof| shown.shows(proof, &|_| None))
    }

    #[test]
    fn an_item_begins_with_the_keys_of_its_proofs_and_words_with_a_bracket_are_none() {
        assert_eq!(Proof::of("ran(test): they pass"), [Proof::Ran("test".into())]);
        assert_eq!(Proof::of("ran(`bun run check`), ran(bun test) and looked(390px): all"), [Proof::Ran("bun run check".into()), Proof::Ran("bun test".into()), Proof::Looked(390)]);
        for none in ["The tests ran(test)", "skills.open(web)", "looked(wide): a", "exists()", "store.py (the data)"] {
            assert_eq!(Proof::of(none), [], "{none}");
        }
    }

    #[test]
    fn a_test_command_is_known_by_how_it_is_written_and_a_word_like_it_is_none() {
        for command in ["bun test", "python3 -m unittest -v", "python3 test_store.py", "CI=1 timeout 60 npx vitest run", "npm run test:unit", "node --test", "./gradlew test", ".venv/bin/pytest -q", "sh tests.sh", "./test.sh", "cargo test --workspace"] {
            assert!(is_test(&words(command)), "{command}");
        }
        for command in ["python3 app.py add \"a test\"", "cat test_store.py", "mkdir tests", "bun run build", "python3 app.py", "git add test.py", "curl localhost/test", "python3 latest.py"] {
            assert!(!is_test(&words(command)), "{command}");
        }
    }

    #[test]
    fn a_line_is_read_command_by_command_without_the_texts_in_it() {
        let read = |line: &str| pieces(line).into_iter().map(|piece| (piece.command, piece.then)).collect::<Vec<_>>();
        assert_eq!(read("cd a && bun test 2>&1 | tail -5; ls"), [("cd a".into(), Then::And), ("bun test 2>&1".into(), Then::Any), ("tail -5".into(), Then::Any), ("ls".into(), Then::End)]);
        assert_eq!(read("echo 'a; b | c' || true;"), [("echo 'a; b | c'".into(), Then::Else), ("true".into(), Then::End)]);
        assert_eq!(read("cat > t.py <<'EOF'\nbun test\nEOF\npython3 t.py\n# done"), [("cat > t.py <<'EOF'".into(), Then::Any), ("python3 t.py".into(), Then::End)]);
        assert_eq!(read("echo $(date; pwd)"), [("echo $(date; pwd)".into(), Then::End)]);
    }

    #[test]
    fn tests_show_it_until_a_file_of_the_program_is_changed() {
        let good = ("terminal.run", "bun test", "3 pass\n[exit 0]");
        assert!(is(&shown(&[good]), "ran(test)"));
        assert!(!is(&shown(&[("terminal.run", "bun test", "1 fail\n[exit 1]")]), "ran(test)"));
        for change in [("files.write", "app.js, <<<\na\n>>>", "wrote app.js"), ("files.edit", "app.js, <<<\na\n>>>, <<<\nb\n>>>", "changed app.js"), ("terminal.run", "sed -i s/a/b/ app.js", "[exit 0]"), ("terminal.run", "cat > a.py <<E\nx\nE", "[exit 0]")] {
            let mut after = shown(&[good, change]);
            assert!(!is(&after, "ran(test)"), "{change:?}");
            after.called(&called(good.0, good.1, good.2));
            assert!(is(&after, "ran(test)"));
        }
        // What only tells of the work, what only looks, and what failed take nothing back.
        for other in [("files.write", "README.md, <<<\na\n>>>", "wrote README.md"), ("terminal.run", "cat app.js", "a\n[exit 0]"), ("files.write", "app.js, <<<\na\n>>>", "error [no room]")] {
            assert!(is(&shown(&[good, other]), "ran(test)"), "{other:?}");
        }
    }

    #[test]
    fn a_command_whose_own_exit_code_is_hidden_shows_nothing_and_is_run_again_without_what_hides_it() {
        for hidden in ["cd a && bun test 2>&1 | tail -5", "cd a && bun test 2>&1 || true", "cd a; bun test 2>&1; ls"] {
            let shown = shown(&[("terminal.run", hidden, "1 fail\n[exit 0]")]);
            assert!(!is(&shown, "ran(test)"), "{hidden}");
            assert_eq!(shown.to_run("test").as_deref(), Some("cd a && bun test 2>&1"), "{hidden}");
        }
        assert!(is(&shown(&[("terminal.run", "cd a && bun test && bun run build", "[exit 0]")]), "ran(bun test), ran(bun run build)"));
        let failed = shown(&[("terminal.run", "bun test && bun run build", "[exit 1]")]);
        assert_eq!((failed.ran_for("bun test").unwrap().exit, failed.ran_for("bun run build").unwrap().exit), (None, Some(1)));
    }

    #[test]
    fn what_ran_is_run_again_only_after_something_was_done_and_never_what_adds_to_the_data() {
        let good = ("terminal.run", "bun test", "[exit 0]");
        assert_eq!(shown(&[good, ("terminal.run", "ls -l", "[exit 0]"), good]).to_run("test"), None);
        // (It may have changed something: the tick stays, and it is looked at once more.)
        let used = shown(&[good, ("terminal.run", "python3 app.py add milk", "[exit 0]")]);
        assert!(is(&used, "ran(test)"));
        assert_eq!(used.to_run("test").as_deref(), Some("bun test"));
        // Two that are each asked for do not make each other old.
        assert_eq!(shown(&[("terminal.run", "bun run test:a", "[exit 0]"), good]).to_run("bun run test:a"), None);
        let adds = shown(&[("terminal.run", "python3 app.py add milk", "[exit 0]"), ("files.write", "app.py, <<<\na\n>>>", "wrote app.py")]);
        assert_eq!((adds.to_run("python3 app.py"), is(&adds, "ran(python3 app.py)")), (None, false));
        assert_eq!(shown(&[("terminal.run", "bun test", "error: [exit 1]")]).to_run("test"), None, "it went wrong, and nothing was done about it");
    }

    #[test]
    fn a_command_of_ones_own_is_named_once_whether_it_was_run_or_not() {
        assert_eq!((named("ran(python3 check.py)").as_deref(), named("ran(test)"), named("1, 2")), (Some("python3 check.py"), None, None));
        let mut ran = shown(&[("terminal.run", "cd a && python3 check.py", "[exit 0]")]);
        assert!(!is(&ran, "ran(test)"));
        ran.names("python3 check.py");
        assert!(is(&ran, "ran(test)"));
        let mut never = Shown::default();
        never.names("python3 check.py");
        assert_eq!((never.to_run("test").as_deref(), is(&never, "ran(test)")), (Some("python3 check.py"), false));
    }

    #[test]
    fn a_page_is_seen_as_wide_as_asked_and_only_where_there_is_one() {
        let page = ("files.write", "index.html, <<<\na\n>>>", "wrote index.html");
        let looked = |input: &'static str| shown(&[page, ("preview.look", input, "the page")]);
        assert!(is(&looked("/"), "looked(1024)") && !is(&looked("/"), "looked(390)"));
        assert!(is(&looked("/, 375"), "looked(390)") && !is(&looked("/, 375"), "looked(1024)"));
        assert!(!is(&shown(&[page, ("preview.look", "/, 390", "the page"), page]), "looked(390)"));
        let may = |shown: Shown| shown.may_show(&Proof::Looked(390), &|_| None);
        assert!(!may(shown(&[("files.write", "app.py, <<<\na\n>>>", "wrote app.py")])) && may(shown(&[page])));
    }

    #[test]
    fn a_file_is_there_by_who_wrote_it_or_by_the_folder() {
        let wrote = shown(&[("files.write", "habits/README.md, <<<\na\n>>>", "wrote")]);
        let item = Proof::Exists("README.md".into());
        assert!(wrote.shows(&item, &|_| None) && wrote.shows(&item, &|_| Some(false)) && Shown::default().shows(&item, &|_| Some(true)) && !Shown::default().shows(&item, &|_| Some(false)));
        assert!(!wrote.shows(&Proof::Exists("ME.md".into()), &|_| None));
        let gone = shown(&[("files.write", "README.md, <<<\na\n>>>", "wrote"), ("terminal.run", "rm -f README.md", "[exit 0]")]);
        assert!(!gone.shows(&item, &|_| None));
    }
}
