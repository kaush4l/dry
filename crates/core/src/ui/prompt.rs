//! Reads `ui/prompt.md`: the parts of the prompt the shell in the app's own
//! Linux machine shows, and writes them as that shell reads them (`PS1`).
//! The build runs `read` (build.rs), and the app runs it again on the
//! person's own file: text in, parts or a list of problems out.
//!
//! ```text
//!   - folder                          \[\033[36m\]\w\[\033[0m\]
//!     - color: color-terminal-cyan
//!   - exit-code                  ─►   \[\033[31m\]$(…)\[\033[0m\]
//!     - color: color-terminal-red
//!   - text: ⇒                         ⇒
//! ```
//!
//! The shell is BusyBox's `ash`. It has no hook that runs before a prompt
//! (bash's PROMPT_COMMAND), but it expands `$(...)` in `PS1` each time it
//! shows it. So what changes is found there, by the shell's own words only:
//! each such part costs one fork, some tenths of a millisecond in the
//! machine, and no program is started but `date`. The branch is read from
//! the repository's files, so git need not be installed.
//!
//! Two things each `$(...)` keeps to. It ends with the exit code it began
//! with, so the parts after it, and the person's `$?`, see the command's.
//! And what it prints is read by the shell once more, for `\w` and the
//! like, so nothing with a backslash or a control byte in it is printed: a
//! repository is somebody else's file.

use super::outline::{self, Line};

/// The one section the file has.
const SECTION: &str = "prompt";

/// The tokens a part may name, by the number a terminal's program calls
/// the colour by. The terminal draws that number in the token's colour.
pub const COLOURS: [&str; 16] = [
    "color-terminal-black",
    "color-terminal-red",
    "color-terminal-green",
    "color-terminal-yellow",
    "color-terminal-blue",
    "color-terminal-magenta",
    "color-terminal-cyan",
    "color-terminal-white",
    "color-terminal-bright-black",
    "color-terminal-bright-red",
    "color-terminal-bright-green",
    "color-terminal-bright-yellow",
    "color-terminal-bright-blue",
    "color-terminal-bright-magenta",
    "color-terminal-bright-cyan",
    "color-terminal-bright-white",
];

/// The most parts, and the most letters of a text: a prompt is a part of a line.
const MOST_PARTS: usize = 12;
const MOST_LETTERS: usize = 40;

/// Prints the branch and a space, or nothing outside a repository. It goes
/// up from the folder to the first one that has a `.git`, which in a
/// worktree is a file that says where the repository is.
///
/// Nothing here may wait or go round for ever, for then no prompt appears.
/// `PWD` is a variable anybody may set, and going up ends only from a path
/// that starts with `/`. And a `HEAD` that is a pipe or a device may never
/// give a whole line, so only a file is read.
const BRANCH: &str = concat!(
    r#"$(e=$?;exec 2>/dev/null;case $PWD in /*);;*)exit $e;;esac;d=$PWD;until [ -e "$d/.git" ]||[ -z "$d" ];do d=${d%/*};done;g=$d/.git;"#,
    r#"[ -f "$g" ]&&read -r _ g <"$g"&&case $g in /*);;*)g=$d/$g;;esac;"#,
    r#"b=;[ -f "$g/HEAD" ]&&read -r b <"$g/HEAD";case $b in ""|*[\\[:cntrl:]]*);;"ref: refs/heads/"*)echo "${b#ref: refs/heads/} ";;"#,
    r#"ref:*);;*)echo "${b%"${b#???????}"} ";;esac;exit $e)"#
);

/// Prints the last command's exit code and a space, or nothing when it is 0.
const EXIT_CODE: &str = r#"$(e=$?;[ $e = 0 ]||echo "$e ";exit $e)"#;

/// What a part shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shows {
    Folder,
    Branch,
    ExitCode,
    Time,
    Text(String),
}

/// One part of the prompt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub shows: Shows,
    /// Its place in `COLOURS`; `None` has the colour of all other text.
    pub colour: Option<usize>,
}

/// Read a prompt file: its parts, in order, or every problem in it, each
/// with its line.
pub fn read(file: &str, text: &str) -> Result<Vec<Part>, Vec<String>> {
    let outline = outline::read(text);
    let mut problems = outline.problems.clone();
    if outline.about.is_empty() {
        problems.push((1, "say what it is, in words, first".to_string()));
    }
    for section in outline.sections.iter().filter(|section| section.name != SECTION) {
        problems.push((section.number, format!("`## {}`: the file has one section, `## {SECTION}`", section.name)));
    }
    let lines = outline.sections.iter().find(|section| section.name == SECTION).map_or(&[][..], |section| &section.lines);
    match lines.len() {
        0 => problems.push((1, format!("`## {SECTION}` needs at least one part"))),
        1..=MOST_PARTS => {}
        _ => problems.push((lines[MOST_PARTS].number, format!("a prompt has at most {MOST_PARTS} parts"))),
    }
    let mut parts: Vec<Part> = Vec::new();
    for line in lines {
        match part(line) {
            Ok(part) if !matches!(part.shows, Shows::Text(_)) && parts.iter().any(|known| known.shows == part.shows) => problems.push((line.number, format!("`{}` is here twice", line.key))),
            Ok(part) => parts.push(part),
            Err(problem) => problems.push(problem),
        }
    }
    problems.sort_by_key(|(number, _)| *number);
    if problems.is_empty() { Ok(parts) } else { Err(problems.iter().map(|(number, problem)| format!("{file}, line {number}: {problem}")).collect()) }
}

/// One line as a part, or what is wrong and in which line.
fn part(line: &Line) -> Result<Part, (usize, String)> {
    let wrong = |problem: String| (line.number, problem);
    let shows = match (line.key.as_str(), line.value.as_deref()) {
        ("text", Some(words)) => Shows::Text(plain(words).map_err(wrong)?),
        ("text", None) => return Err(wrong("`text` needs its words: `- text: ⇒`".to_string())),
        (key @ ("folder" | "branch" | "exit-code" | "time"), Some(_)) => return Err(wrong(format!("`{key}` takes no words: its colour goes inside it, `- color: {}`", COLOURS[6]))),
        ("folder", None) => Shows::Folder,
        ("branch", None) => Shows::Branch,
        ("exit-code", None) => Shows::ExitCode,
        ("time", None) => Shows::Time,
        (key, _) => return Err(wrong(format!("`{key}` is not a part of a prompt (folder, branch, exit-code, time, text)"))),
    };
    Ok(Part { shows, colour: colour(line)? })
}

/// The colour a part names inside it.
fn colour(line: &Line) -> Result<Option<usize>, (usize, String)> {
    let Some(given) = line.inside.first() else { return Ok(None) };
    if given.key != "color" || !given.inside.is_empty() {
        return Err((given.number, format!("`{}`: a part takes only its colour, `- color: {}`", given.key, COLOURS[6])));
    }
    if let Some(second) = line.inside.get(1) {
        return Err((second.number, format!("`{}`: a part takes one colour and nothing more", second.key)));
    }
    let named = given.value.as_deref().unwrap_or_default();
    match COLOURS.iter().position(|token| *token == named) {
        Some(number) => Ok(Some(number)),
        None => Err((given.number, format!("`{named}` is not one of the terminal's colours ({})", COLOURS.join(", ")))),
    }
}

/// Words a shell can be given to show as they are.
fn plain(words: &str) -> Result<String, String> {
    if words.chars().count() > MOST_LETTERS {
        return Err(format!("a text has at most {MOST_LETTERS} letters"));
    }
    match words.chars().find(|letter| letter.is_control() || matches!(letter, '\\' | '`')) {
        Some(letter) => Err(format!("{letter:?} means something to the shell, so a text cannot hold it")),
        None => Ok(words.to_string()),
    }
}

/// What the machine's shell reads as it starts, so it shows these parts: a
/// piece of `/etc/profile`. `minutes_east` is how far the clock here is
/// ahead of UTC, for the machine's own clock runs on that.
pub fn profile(parts: &[Part], minutes_east: i32) -> String {
    let prompt: String = parts.iter().map(|part| written(part, minutes_east)).collect();
    // (Inside single quotes the shell reads nothing but the quote itself.)
    format!("# The prompt, made by the app from its prompt.md at each start of a terminal.\nPS1='{}'\nexport PS1\n", prompt.replace('\'', r"'\''"))
}

/// One part in the language of `PS1`, with the space after it.
fn written(part: &Part, minutes_east: i32) -> String {
    let (shown, space) = match &part.shows {
        Shows::Folder => (r"\w".to_string(), " "),
        // (These two print their space themselves, or nothing at all.)
        Shows::Branch => (BRANCH.to_string(), ""),
        Shows::ExitCode => (EXIT_CODE.to_string(), ""),
        Shows::Time => (time(minutes_east), " "),
        // (`\$` is `$`, and `#` for root, as every shell has it.)
        Shows::Text(words) => (words.replace('$', r"\$"), " "),
    };
    let Some(number) = part.colour else { return format!("{shown}{space}") };
    // (`\[` and `\]`: what is between takes no room on the line. The first
    // eight colours are 30 to 37, the bright ones 90 to 97.)
    let code = if number < 8 { 30 + number } else { 90 + number - 8 };
    format!(r"\[\033[{code}m\]{shown}\[\033[0m\]{space}")
}

/// Prints the time here. (`TZ` counts the hours the other way round: what
/// is added to the time here to have UTC.)
fn time(minutes_east: i32) -> String {
    let (sign, minutes) = (if minutes_east > 0 { "-" } else { "" }, minutes_east.unsigned_abs());
    format!(r#"$(e=$?;TZ="<here>{sign}{}:{:02}" date +%H:%M;exit $e)"#, minutes / 60, minutes % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(lines: &str) -> Result<Vec<Part>, Vec<String>> {
        read("prompt.md", &format!("Mine.\n## prompt\n{lines}"))
    }

    fn wrong(lines: &str) -> Vec<String> {
        parts(lines).unwrap_err()
    }

    fn prompt(lines: &str) -> String {
        let profile = profile(&parts(lines).unwrap(), 0);
        profile.split_once("PS1='").unwrap().1.split_once("'\nexport PS1\n").unwrap().0.to_string()
    }

    #[test]
    fn the_parts_are_read_in_order_each_with_its_colour() {
        let read = parts("- text: at\n- folder\n  - color: color-terminal-cyan\n- time\n- text: >\n  - color: color-terminal-bright-white\n").unwrap();
        let part = |shows: Shows, colour: Option<usize>| Part { shows, colour };
        assert_eq!(read, [part(Shows::Text("at".into()), None), part(Shows::Folder, Some(6)), part(Shows::Time, None), part(Shows::Text(">".into()), Some(15))]);
    }

    #[test]
    fn the_file_the_app_ships_is_read_and_ends_with_a_space() {
        let shipped = super::super::shipped_prompt();
        assert_eq!(shipped.iter().map(|part| &part.shows).collect::<Vec<_>>(), [&Shows::Folder, &Shows::Branch, &Shows::ExitCode, &Shows::Text("⇒".into())]);
        assert!(profile(&shipped, 0).ends_with("⇒\\[\\033[0m\\] '\nexport PS1\n"));
    }

    #[test]
    fn each_part_is_written_as_the_shell_reads_it() {
        assert_eq!(prompt("- folder\n  - color: color-terminal-cyan\n- text: $\n"), r"\[\033[36m\]\w\[\033[0m\] \$ ");
        assert_eq!(prompt("- text: hi\n  - color: color-terminal-bright-black\n"), r"\[\033[90m\]hi\[\033[0m\] ");
        assert_eq!(prompt("- text: it's\n"), r"it'\''s ");
        assert_eq!(prompt("- exit-code\n"), EXIT_CODE);
        // The branch's shell words end no quote of the file they are in.
        assert!(!BRANCH.contains('\'') && !EXIT_CODE.contains('\''));
    }

    #[test]
    fn the_time_is_the_one_here_and_not_the_machines() {
        assert!(time(330).contains(r#"TZ="<here>-5:30" date"#), "{}", time(330));
        assert!(time(-480).contains(r#"TZ="<here>8:00" date"#));
        assert!(time(-210).contains(r#"TZ="<here>3:30" date"#));
        assert!(time(0).contains(r#"TZ="<here>0:00" date"#));
    }

    #[test]
    fn a_mistake_is_refused_with_its_line_and_what_would_be_right() {
        assert_eq!(wrong("- colour: red\n"), ["prompt.md, line 3: `colour` is not a part of a prompt (folder, branch, exit-code, time, text)"]);
        assert_eq!(wrong("- folder\n- text\n"), ["prompt.md, line 4: `text` needs its words: `- text: ⇒`"]);
        assert_eq!(wrong("- folder: blue\n"), ["prompt.md, line 3: `folder` takes no words: its colour goes inside it, `- color: color-terminal-cyan`"]);
        assert_eq!(wrong("- folder\n- time\n- folder\n"), ["prompt.md, line 5: `folder` is here twice"]);
        assert!(wrong("- folder\n  - color: color-accent\n")[0].starts_with("prompt.md, line 4: `color-accent` is not one of the terminal's colours (color-terminal-black, "));
        assert!(wrong("- folder\n  - size: 3\n")[0].starts_with("prompt.md, line 4: `size`: a part takes only its colour"));
        assert_eq!(wrong(""), ["prompt.md, line 1: `## prompt` needs at least one part"]);
        assert_eq!(wrong(&"- text: a\n".repeat(13)), ["prompt.md, line 15: a prompt has at most 12 parts"]);
        assert_eq!(read("prompt.md", "## prompt\n- folder\n").unwrap_err(), ["prompt.md, line 1: say what it is, in words, first"]);
        assert_eq!(read("prompt.md", "Mine.\n## keys\n- folder\n## prompt\n- folder\n").unwrap_err(), ["prompt.md, line 2: `## keys`: the file has one section, `## prompt`"]);
    }

    #[test]
    fn a_text_the_shell_would_run_or_read_as_a_code_is_refused_or_shown_as_it_is() {
        assert!(wrong("- text: `id`\n")[0].contains("means something to the shell"));
        assert!(wrong("- text: \\w\n")[0].contains("means something to the shell"));
        assert!(wrong("- text: a\u{1b}[2J\n")[0].contains("means something to the shell"));
        assert!(wrong(&format!("- text: {}\n", "a".repeat(41)))[0].ends_with("a text has at most 40 letters"));
        assert_eq!(prompt("- text: $(id) ${HOME}\n"), r"\$(id) \${HOME} ");
    }
}
