//! Reads an outline: a Markdown file in `ui/`, whose list lines may sit
//! inside one another. The build reads every file there with this, so a
//! mistake names its line.
//!
//! ```markdown
//! The main page.
//!
//! ## content
//! - button.quiet: Open
//!   - hint: Opens the project
//! ```
//!
//! The words that describe it, `## section`, and `- key` or `- key: value`,
//! two spaces in to sit inside the line above. A dot in a key goes one level
//! in: `button.quiet` is the `quiet` of `button`. The file's own name is its
//! name, so nothing inside repeats it.
//! Comments (`<!-- -->`, on one line) and blank lines are skipped.

/// A file read.
#[derive(Debug, Default)]
pub struct Outline {
    /// The words above every section, as one line.
    pub about: String,
    pub sections: Vec<Section>,
    /// What could not be read: the line's number, and why.
    pub problems: Vec<(usize, String)>,
}

/// One `## section` and the lines in it.
#[derive(Debug)]
pub struct Section {
    pub name: String,
    pub number: usize,
    pub lines: Vec<Line>,
}

/// One `- key: value` line, and the lines inside it.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub key: String,
    pub value: Option<String>,
    /// The key of the app's word that `value` is, when the file points at
    /// one instead of writing it (`check::worded`).
    pub word: Option<String>,
    pub number: usize,
    pub inside: Vec<Line>,
}

/// Read a file's text. Never fails: what cannot be read is a problem, and
/// the rest still reads, so one build shows every mistake.
pub fn read(text: &str) -> Outline {
    read_with(text, false, false)
}

/// As `read`, where a key may also have `_` between words: a file that
/// names the keys of someone else's API (`max_tokens`) writes them as that
/// API does. No file of `ui/` reads this way. (The build compiles this
/// file too and never reads an endpoint, hence `allow`.)
#[allow(dead_code)]
pub fn read_with_underscores(text: &str) -> Outline {
    read_with(text, true, false)
}

/// As `read`, where a section may come more than once: a model's file has
/// a `## file` for each of its files.
#[allow(dead_code)]
pub fn read_repeating(text: &str) -> Outline {
    read_with(text, false, true)
}

fn read_with(text: &str, underscores: bool, repeats: bool) -> Outline {
    let mut outline = Outline::default();
    for (index, raw) in text.lines().enumerate() {
        let number = index + 1;
        let line = raw.trim();
        if line.is_empty() || (line.starts_with("<!--") && line.ends_with("-->")) {
            continue;
        }
        if let Err(problem) = read_line(&mut outline, raw, line, number, underscores, repeats) {
            outline.problems.push((number, problem));
        }
    }
    outline
}

/// Add one line to the outline, or say why it cannot be.
fn read_line(outline: &mut Outline, raw: &str, line: &str, number: usize, underscores: bool, repeats: bool) -> Result<(), String> {
    if let Some(name) = raw.strip_prefix("## ") {
        let name = name.trim().to_string();
        if !repeats && outline.sections.iter().any(|section| section.name == name) {
            return Err(format!("`## {name}` is here twice"));
        }
        outline.sections.push(Section { name, number, lines: Vec::new() });
        return Ok(());
    }
    if let Some(name) = raw.strip_prefix("# ") {
        return Err(format!("`# {}`: the file's name is its name already", name.trim()));
    }
    let item = line.strip_prefix("- ");
    let Some(section) = outline.sections.last_mut() else {
        // Above every section: the words that describe the file.
        if item.is_some() {
            return Err(format!("`{line}` comes before any `## section`"));
        }
        if !outline.about.is_empty() {
            outline.about.push(' ');
        }
        outline.about.push_str(line);
        return Ok(());
    };
    let item = item.ok_or_else(|| format!("`{line}` is not `- key` or `- key: value`"))?;
    let (key, value) = match item.split_once(':') {
        Some((key, value)) => (key.trim(), Some(value.trim()).filter(|value| !value.is_empty())),
        None => (item.trim(), None),
    };
    let fits = |part: &str| if underscores { is_name(&part.replace('_', "-")) } else { is_name(part) };
    if !key.split('.').all(fits) {
        return Err(format!("`{key}`: a name is lower-case letters, digits and dashes"));
    }
    // How far in it is: every two spaces is one line deeper.
    let before = &raw[..raw.len() - raw.trim_start().len()];
    if before.contains('\t') || !before.len().is_multiple_of(2) {
        return Err("put two spaces before a line for each line it sits inside".to_string());
    }
    let lines = inside(&mut section.lines, before.len() / 2).ok_or("there is no line above for it to sit inside")?;
    lines.push(Line { key: key.to_string(), value: value.map(str::to_string), word: None, number, inside: Vec::new() });
    Ok(())
}

/// The list `depth` lines deep, under the last line at each depth.
fn inside(lines: &mut Vec<Line>, depth: usize) -> Option<&mut Vec<Line>> {
    let mut lines = lines;
    for _ in 0..depth {
        lines = &mut lines.last_mut()?.inside;
    }
    Some(lines)
}

/// `text` with `lines` in place of the one line of `## section` whose key
/// `is`, and of all inside it; with none, without it. A key not there yet
/// comes last in its section, and a section not there yet after them all.
/// Every other line stays as it is written, a blank one or a comment between
/// the lines inside it too.
#[allow(dead_code)]
pub fn set(text: &str, section: &str, is: impl Fn(&str) -> bool, lines: Option<&str>) -> String {
    let mut every: Vec<&str> = text.lines().collect();
    let next = |from: usize, is: &dyn Fn(&str) -> bool| (from..every.len()).find(|at| is(every[*at])).unwrap_or(every.len());
    let heading = next(0, &|line| line.strip_prefix("## ").is_some_and(|name| name.trim() == section));
    if heading == every.len() {
        let before = if text.is_empty() { String::new() } else { every.join("\n") + "\n\n" };
        return lines.map_or(text.to_string(), |lines| format!("{before}## {section}\n{lines}\n"));
    }
    let first = heading + 1;
    let end = next(first, &|line| line.starts_with("## "));
    let old = next(first, &|line| line.strip_prefix("- ").is_some_and(|item| is(item.split(':').next().unwrap_or(item).trim())));
    let place = match old < end {
        true => old..next(old + 1, &|line| line.starts_with("- ") || line.starts_with("## ")),
        // After the last line of the section that says something.
        false => {
            let last = (0..end).rfind(|at| !every[*at].trim().is_empty()).map_or(0, |last| last + 1);
            last..last
        }
    };
    let stay: Vec<&str> = every[place.clone()].iter().skip(1).filter(|line| !line.starts_with(' ')).copied().collect();
    every.splice(place, lines.into_iter().chain(stay));
    every.join("\n") + "\n"
}

/// Lower-case letters and digits, starting with a letter, with one dash
/// between words.
pub fn is_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.split('-').all(|word| !word.is_empty() && word.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_sit_inside_the_line_they_are_indented_under() {
        let outline = read("The main\npage.\n\n\n## content\n- grid: 2\n  - button.quiet\n    - label: Open: now\n  - text: Hi\n- text\n");
        assert_eq!(outline.problems, []);
        assert_eq!(outline.about, "The main page.");
        let content = &outline.sections[0];
        assert_eq!((content.name.as_str(), content.number), ("content", 5));
        let keys = |lines: &[Line]| lines.iter().map(|line| line.key.clone()).collect::<Vec<_>>();
        assert_eq!(keys(&content.lines), ["grid", "text"]);
        assert_eq!(keys(&content.lines[0].inside), ["button.quiet", "text"]);
        // Only the first `:` splits a line, so words may hold one.
        let label = &content.lines[0].inside[0].inside[0];
        assert_eq!((label.value.as_deref(), label.number), (Some("Open: now"), 8));
    }

    #[test]
    fn each_mistake_names_its_line_and_the_rest_reads() {
        let outline = read("- early\nWords.\n# home\n## content\n- button\n   - label: x\n      - deep: y\nwords\n- Bad\n\t- tab\n- text\n## content\n");
        let numbers: Vec<usize> = outline.problems.iter().map(|(number, _)| *number).collect();
        assert_eq!(numbers, [1, 3, 6, 7, 8, 9, 10, 12]);
        assert_eq!(outline.sections[0].lines.len(), 2);
    }

    #[test]
    fn one_line_is_set_and_all_the_others_stay() {
        let text = "Mine.\n\n## keys\n- cmd-e: go\n  - page: notes\n<!-- by hand -->\n- cmd-j: nothing\n\n## more\n- cmd-e: other\n";
        let set = |key: &str, lines| set(text, "keys", |one| one == key, lines);
        assert_eq!(set("cmd-e", Some("- cmd-e: stop")), text.replacen("- cmd-e: go\n  - page: notes", "- cmd-e: stop", 1));
        assert_eq!(set("cmd-e", None), text.replacen("- cmd-e: go\n  - page: notes\n", "", 1));
        assert_eq!(set("cmd-k", Some("- cmd-k: go\n  - page: home")), text.replace("nothing\n", "nothing\n- cmd-k: go\n  - page: home\n"));
        assert_eq!(set("cmd-k", None), text);
        // A section there is not yet.
        assert_eq!(super::set("Mine.\n", "keys", |_| false, Some("- cmd-k: go")), "Mine.\n\n## keys\n- cmd-k: go\n");
        assert_eq!(super::set("", "keys", |_| false, Some("- cmd-k: go")), "## keys\n- cmd-k: go\n");
        assert_eq!(super::set("Mine.\n", "keys", |_| false, None), "Mine.\n");
        // What stands between the lines inside does not end them.
        for between in ["", "<!-- home -->"] {
            let text = format!("## keys\n- cmd-y: go\n- cmd-e: go\n{between}\n  - page: home\n- cmd-j: nothing\n");
            assert_eq!(super::set(&text, "keys", |one| one == "cmd-e", None), format!("## keys\n- cmd-y: go\n{between}\n- cmd-j: nothing\n"));
            assert_eq!(super::set(&text, "keys", |one| one == "cmd-e", Some("- cmd-e: go\n  - pet: cat")), format!("## keys\n- cmd-y: go\n- cmd-e: go\n  - pet: cat\n{between}\n- cmd-j: nothing\n"));
        }
    }

    #[test]
    fn an_underscore_in_a_key_is_read_only_when_asked() {
        let text = "## endpoint\n- max_tokens: 5\n";
        assert_eq!(read(text).problems.len(), 1);
        let outline = read_with_underscores(text);
        assert_eq!(outline.problems, []);
        assert_eq!(outline.sections[0].lines[0].key, "max_tokens");
        assert_eq!(read_with_underscores("## a\n- _x: 1\n- x__y: 1\n- X: 1\n").problems.len(), 3);
    }
}
