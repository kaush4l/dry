//! A `.md` file: exactly five kinds of line. A theme, for example:
//!
//! ```markdown
//! # Ocean
//!
//! ## dark
//! - color-accent: #409CFF
//! <!-- - color-error: #F5394F -->
//! ```
//!
//! `# name` (once, before any section), `## section` (starts one),
//! `- key: value` (one value), `<!-- ... -->` (a comment, on one line;
//! a default is written as one) and blank lines. Any other line is kept as
//! a problem, with its line number, and the rest still reads.

use std::fmt::Write;

use super::{File, Format, Pair, Section, off_a_line, on_a_line};

pub struct Markdown;

/// How a file the app wrote begins.
const BEGINS: &str = "<!-- A line in a comment is a default this file does not set. -->";

impl Format for Markdown {
    fn extension(&self) -> &'static str {
        "md"
    }

    fn repeats_sections(&self) -> bool {
        true
    }

    fn read(&self, text: &str) -> File {
        let mut file = File { name: None, sections: Vec::new(), problems: Vec::new() };
        for (index, line) in text.lines().enumerate() {
            let number = index + 1;
            let line = line.trim();
            if line.is_empty() || (line.starts_with("<!--") && line.ends_with("-->")) {
                continue;
            }
            if let Some(section) = line.strip_prefix("## ") {
                file.sections.push(Section { name: section.trim().to_string(), pairs: Vec::new() });
            } else if let Some(name) = line.strip_prefix("# ") {
                if file.name.is_none() && file.sections.is_empty() {
                    file.name = Some(name.trim().to_string());
                } else {
                    file.problems.push(format!("line {number}: `# name` comes once, before any section"));
                }
            } else if let Some(pair) = line.strip_prefix("- ") {
                match (pair.split_once(':'), file.sections.last_mut()) {
                    (Some((key, value)), Some(section)) => section.pairs.push(Pair {
                        key: key.trim().to_string(),
                        value: off_a_line(value.trim()),
                        is_default: false,
                    }),
                    (Some(_), None) => file.problems.push(format!("line {number}: a value before any `## section`")),
                    (None, _) => file.problems.push(format!("line {number}: `{line}` is not `- key: value`")),
                }
            } else {
                file.problems
                    .push(format!("line {number}: `{line}` is not `# name`, `## section`, `- key: value` or a comment"));
            }
        }
        file
    }

    fn write(&self, file: &File) -> String {
        let mut text = format!("{BEGINS}\n");
        if let Some(name) = &file.name {
            let _ = writeln!(text, "\n{}", title(name));
        }
        file.sections.iter().for_each(|section| whole(section, &mut text));
        text
    }

    fn amend(&self, before: &str, file: &File, built_in: &File) -> Option<String> {
        let mut lines: Vec<String> = Vec::new();
        // Each section is taken once: the second `## card` is the file's second.
        let mut left: Vec<&Section> = file.sections.iter().collect();
        let mut name = file.name.as_ref();
        let every: Vec<&str> = before.lines().collect();
        let is_ours = every.contains(&BEGINS);
        let starts = |at: usize| (at..every.len()).find(|at| every[*at].trim().starts_with("## ")).unwrap_or(every.len());
        let mut at = starts(0);
        for line in &every[..at] {
            match line.trim().strip_prefix("# ") {
                Some(was) => lines.extend(name.take().map(|name| if was.trim() == name { line.to_string() } else { title(name) })),
                None => lines.push(line.to_string()),
            }
        }
        lines.splice(0..0, name.map(|name| title(name)));
        while at < every.len() {
            let next = starts(at + 1);
            let header = every[at].trim()[3..].trim();
            if let Some(found) = left.iter().position(|section| section.name == header) {
                let defaults = built_in.sections.iter().find(|section| section.name == header).map_or(&[][..], |section| &section.pairs);
                lines.push(every[at].to_string());
                lines.extend(amended(&every[at + 1..next], &left.remove(found).pairs, defaults, is_ours));
            } else {
                // One that went leaves what the person noted in it, under its name in a comment.
                let is_noted = |line: &&str| in_comment(line).is_some_and(|words| !is_ours || said(words).is_none());
                let noted: Vec<String> = every[at + 1..next].iter().filter(|line| line.trim().is_empty() || is_noted(line)).map(|line| line.to_string()).collect();
                if noted.iter().any(|line| !line.trim().is_empty()) {
                    lines.push(format!("{WENT}{header} -->"));
                    lines.extend(noted);
                }
            }
            at = next;
        }
        let mut text = lines.join("\n") + "\n";
        left.into_iter().for_each(|section| whole(section, &mut text));
        Some(text)
    }
}

/// One line: a line break in the name would start a new line of the file.
fn title(name: &str) -> String {
    format!("# {}", name.lines().collect::<Vec<_>>().join(" "))
}

fn written(pair: &Pair) -> String {
    let value = on_a_line(&pair.value);
    match pair.is_default {
        false => format!("- {}: {value}", pair.key),
        true => format!("<!-- - {}: {value} -->", pair.key),
    }
}

/// A section not in the file yet, after what is.
fn whole(section: &Section, text: &mut String) {
    let _ = writeln!(text, "\n## {}", section.name);
    for pair in &section.pairs {
        let _ = writeln!(text, "{}", written(pair));
    }
}

/// The key a line sets, and its value.
fn said(line: &str) -> Option<(&str, &str)> {
    line.trim().strip_prefix("- ")?.split_once(':').map(|(key, value)| (key.trim(), value.trim()))
}

/// How the name of a section that went begins.
const WENT: &str = "<!-- ## ";

/// What a line that is a comment holds.
fn in_comment(line: &str) -> Option<&str> {
    line.trim().strip_prefix("<!--")?.strip_suffix("-->")
}

/// A section's lines saying `pairs`. A default in a comment gives its place
/// to the value set; any other comment is a person's, and stays. In a file
/// the app wrote (`is_ours`), the only comment with a key's value is that
/// key's default, though an earlier version of the app had another.
fn amended(lines: &[&str], pairs: &[Pair], defaults: &[Pair], is_ours: bool) -> Vec<String> {
    let shows = |line: &str, key: &str| in_comment(line).and_then(said).is_some_and(|(shown, _)| shown == key);
    let is_only = |key: &str| lines.iter().filter(|line| shows(line, key)).count() == 1;
    let mut placed: Vec<&str> = lines.iter().filter_map(|line| said(line)).map(|(key, _)| key).collect();
    let mut amended: Vec<String> = Vec::new();
    for line in lines {
        let shown = || defaults.iter().map(|pair| (pair.key.as_str(), pair)).find(|(key, pair)| !placed.contains(key) && (line.trim() == written(pair) || is_ours && shows(line, key) && is_only(key)));
        let Some(key) = said(line).map(|(key, _)| key).or_else(|| shown().map(|(key, _)| key)) else {
            amended.push(line.to_string());
            continue;
        };
        // One that is no longer set, and has no default to show, goes.
        let Some(pair) = pairs.iter().find(|pair| pair.key == key) else { continue };
        placed.push(&pair.key);
        let says_so = said(line).map_or(line.trim() == written(pair), |(_, value)| !pair.is_default && off_a_line(value) == pair.value);
        amended.push(if says_so { line.to_string() } else { written(pair) });
    }
    let end = amended.iter().position(|line| line.starts_with(WENT)).unwrap_or(amended.len());
    let last = amended[..end].iter().rposition(|line| !line.trim().is_empty()).map_or(0, |last| last + 1);
    amended.splice(last..last, pairs.iter().filter(|pair| !pair.is_default && !placed.contains(&pair.key.as_str())).map(written));
    amended
}

#[cfg(test)]
mod tests {
    use super::BEGINS;
    use crate::format::{amended, from_text, to_text};
    use serde_json::json;

    #[test]
    fn one_value_changes_its_line_and_every_other_line_stays() {
        let before = "<!-- mine -->\n# Ocean\n\n## dark\n<!-- as the deep sea -->\n- color-text:   #EEE\n- color-accent: #111\n<!-- - color-error: #F00 -->\n<!-- - color-error: #ABC was too pale -->\n\n## light\n- color-text: #000\n";
        let defaults = json!({ "dark": { "color-text": "#FFF", "color-accent": "#00F", "color-error": "#F00" }, "light": { "color-text": "#000" } });
        let (tree, _) = from_text("theme.md", before).unwrap();
        let changed = |change: fn(&mut serde_json::Value)| {
            let mut tree = tree.clone();
            change(&mut tree);
            let text = amended("theme.md", before, &tree, &defaults, false, false).unwrap();
            assert_eq!(from_text("theme.md", &text), Ok((tree, Vec::new())));
            text
        };
        assert_eq!(changed(|_| {}), before);
        assert_eq!(changed(|tree| tree["dark"]["color-accent"] = json!("#222")), before.replace("#111", "#222"));
        // A default gives its place to the value; what the person noted beside it stays.
        assert_eq!(changed(|tree| tree["dark"]["color-error"] = json!("#900")), before.replace("<!-- - color-error: #F00 -->", "- color-error: #900"));
        // One given back shows its default again, and one of no default goes.
        assert_eq!(changed(|tree| drop(tree["dark"].as_object_mut().unwrap().remove("color-accent"))), before.replace("- color-accent: #111", "<!-- - color-accent: #00F -->"));
        assert_eq!(changed(|tree| tree["dark"]["size"] = json!("2")), before.replace("too pale -->\n", "too pale -->\n- size: 2\n"));
        assert_eq!(changed(|tree| tree["name"] = json!("Sea")), before.replace("# Ocean", "# Sea"));
        assert_eq!(changed(|tree| tree["mine"] = json!({ "size": "2" })), format!("{before}\n## mine\n- size: 2\n"));
        // A section that went takes its values with it; what was noted in it stays, apart from the section before.
        let more = format!("{before}\n## mine\n<!-- of mine -->\n- size: 2\n");
        let went = format!("{before}\n<!-- ## mine -->\n<!-- of mine -->\n");
        assert_eq!(amended("theme.md", &more, &tree, &defaults, false, false), Ok(went.clone()));
        assert_eq!(amended("theme.md", &went, &tree, &defaults, false, false), Ok(went.clone()));
        let mut larger = tree.clone();
        larger["light"]["size"] = json!("2");
        assert_eq!(amended("theme.md", &went, &larger, &defaults, false, false), Ok(went.replace("#000\n", "#000\n- size: 2\n")));
        assert_eq!(amended("theme.md", &format!("{before}\n## mine\n- size: 2\n"), &tree, &defaults, false, false), Ok(format!("{before}\n")));
    }

    /// Whatever a value holds, it is read back as it was, and so is all beside it.
    #[test]
    fn a_value_of_many_lines_is_one_line_of_the_file() {
        let none = serde_json::Value::Null;
        for value in ["one\ntwo", "x\n\n## planted\n- title: Planted", "x\n# name\n<!-- y -->"] {
            let tree = json!({ "boat": { "about": value, "title": "Boat" }, "car": { "title": "Car" } });
            let text = to_text("projects.md", &tree, &none).unwrap();
            assert_eq!(from_text("projects.md", &text), Ok((tree.clone(), Vec::new())), "{text}");
            let changed = json!({ "boat": { "about": value, "title": "Boat 2" }, "car": { "title": "Car" } });
            assert_eq!(amended("projects.md", &text, &changed, &none, false, true), Ok(text.replace("Boat", "Boat 2")));
        }
    }

    #[test]
    fn a_default_of_an_earlier_version_is_known_in_a_file_the_app_wrote() {
        let file = |begins: &str, lines: &str| format!("{begins}\n\n## dark\n{lines}\n- gap: 1\n");
        let defaults = json!({ "dark": { "radius": "4", "gap": "2" } });
        let said = |before: &str, dark| amended("theme.md", before, &json!({ "dark": dark }), &defaults, false, false).unwrap();
        let old = file(BEGINS, "<!-- - radius: 3 -->");
        assert_eq!(said(&old, json!({ "gap": "1", "radius": "9" })), file(BEGINS, "- radius: 9"));
        assert_eq!(said(&old, json!({ "gap": "1" })), file(BEGINS, "<!-- - radius: 4 -->"));
        // One the person noted beside the default stays, and so does every one in a file of their own.
        let noted = "<!-- - radius: 4 -->\n<!-- - radius: 3 was sharp -->";
        assert_eq!(said(&file(BEGINS, noted), json!({ "gap": "1", "radius": "9" })), file(BEGINS, "- radius: 9\n<!-- - radius: 3 was sharp -->"));
        let own = file("<!-- mine -->", "<!-- - radius: 3 -->");
        assert_eq!(said(&own, json!({ "gap": "1" })), own);
    }

    #[test]
    fn records_are_kept_in_their_own_order_and_values_in_the_files() {
        let (before, none) = ("## b\n- name: B\n<!-- mine -->\n\n## a\n- name: A\n", serde_json::Value::Null);
        let tree = json!({ "a": { "name": "A" }, "b": { "name": "B" } });
        assert_eq!(amended("projects.md", before, &tree, &none, false, true), to_text("projects.md", &tree, &none));
        assert_eq!(amended("theme.md", before, &tree, &none, false, false).unwrap(), before);
    }

    #[test]
    fn a_page_whose_parts_moved_and_a_toml_file_are_written_whole() {
        let page = |text: &str| crate::from_text_repeating("page.md", text).unwrap().0;
        let before = "<!-- mine -->\n## card\n- text: a\n\n## input\n- text: b\n";
        let none = serde_json::Value::Null;
        let said = |tree| amended("page.md", before, &tree, &none, true, true).unwrap();
        assert_eq!(said(page("## card\n- text: z\n## input\n- text: b\n## card\n- text: c\n")), before.replace(": a", ": z") + "\n## card\n- text: c\n");
        let turned = page("## input\n- text: b\n## card\n- text: a\n");
        assert_eq!(said(turned.clone()), crate::to_text_repeating("page.md", &turned, &none).unwrap());
        let toml = json!({ "look": { "size": "2" } });
        assert_eq!(amended("a.toml", "# mine\n[look]\nsize = \"1\"\n", &toml, &none, false, false), to_text("a.toml", &toml, &none));
    }
}
