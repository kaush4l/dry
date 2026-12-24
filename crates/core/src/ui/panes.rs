//! Checks `ui/panes.md`, the panes inside a page whose edge the person can
//! drag, and writes them as Rust. The build runs this (build.rs) beside
//! `layout`: text in, Rust or a list of problems out.
//!
//! The file has one section for each pane, named after it. A pane says its
//! `width` or its `height`, never both; its `min` and `max`; and what it
//! `leaves` to the pane beside it.
//!
//! ```markdown
//! ## chat-files
//! - width: 190
//! - min: 140
//! - max: 560
//! - leaves: 360
//! - folds: yes
//! ```

use std::fmt::Write as _;

use super::outline::{self, Line};

/// How one pane is laid out, as the file says.
#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    pub name: String,
    /// It says a height: it stands over or under another pane.
    pub is_height: bool,
    /// The size it opens at: px, or hundredths of the room (`is_share`).
    pub size: f32,
    pub is_share: bool,
    pub min: f32,
    pub max: f32,
    /// The least that stays for what is beside it.
    pub leaves: f32,
    pub folds: bool,
}

const KEYS: [&str; 6] = ["width", "height", "min", "max", "leaves", "folds"];

/// The frame's own columns: their sizes are kept beside the panes', by
/// these names, so no pane may take one.
const FRAME: [&str; 2] = ["left", "right"];

/// Read the panes from `ui/panes.md`, in the order written.
pub fn panes(file: &str, text: &str) -> Result<Vec<Written>, Vec<String>> {
    let outline = outline::read(text);
    let mut problems: Vec<String> = outline.problems.iter().map(|(number, problem)| format!("{file}, line {number}: {problem}")).collect();
    let mut add = |number: usize, problem: String| problems.push(format!("{file}, line {number}: {problem}"));
    if outline.about.is_empty() {
        add(1, "say what it is, in words, first".to_string());
    }
    let mut panes: Vec<Written> = Vec::new();
    for section in &outline.sections {
        let name = section.name.as_str();
        if FRAME.contains(&name) {
            add(section.number, format!("`## {name}`: that is a column of the frame (ui/layout.md)"));
            continue;
        }
        if !name.starts_with(|first: char| first.is_ascii_lowercase()) || !name.chars().all(|one| one.is_ascii_lowercase() || one.is_ascii_digit() || one == '-') {
            add(section.number, format!("`## {name}`: a pane's name is small letters, digits and `-`"));
            continue;
        }
        if panes.iter().any(|pane| pane.name == name) {
            add(section.number, format!("`## {name}` is here twice"));
            continue;
        }
        let mut pane = Written { name: name.to_string(), is_height: false, size: 0., is_share: false, min: 0., max: 0., leaves: 0., folds: false };
        let mut seen: Vec<&str> = Vec::new();
        let found = problems_of(&mut pane, &section.lines, &mut seen);
        let is_read = found.is_empty();
        found.into_iter().for_each(|(number, problem)| add(number, problem));
        for needed in ["min", "max", "leaves"].into_iter().filter(|needed| !seen.contains(needed)) {
            add(section.number, format!("`## {name}` needs `- {needed}: ...`"));
        }
        match (seen.contains(&"width"), seen.contains(&"height")) {
            (true, false) | (false, true) => {}
            _ => add(section.number, format!("`## {name}`: say its `width` or its `height`, one of them")),
        }
        // (A share is held to the bounds when the room is known.)
        if is_read && seen.contains(&"min") && seen.contains(&"max") {
            if pane.min >= pane.max {
                add(section.number, format!("`## {name}`: its edge can be dragged, so give a `min` below its `max`"));
            } else if !pane.is_share && !(pane.min..=pane.max).contains(&pane.size) {
                add(section.number, format!("`## {name}`: min {} ≤ size {} ≤ max {}, so it opens inside its bounds", pane.min, pane.size, pane.max));
            }
        }
        panes.push(pane);
    }
    if problems.is_empty() { Ok(panes) } else { Err(problems) }
}

/// Put what `lines` say in `pane`; what is wrong with them, by line.
fn problems_of<'a>(pane: &mut Written, lines: &'a [Line], seen: &mut Vec<&'a str>) -> Vec<(usize, String)> {
    let mut problems = Vec::new();
    for line in lines {
        let key = line.key.as_str();
        if !KEYS.contains(&key) {
            problems.push((line.number, format!("`{key}`: a pane says only {}", KEYS.join(", "))));
            continue;
        }
        if seen.contains(&key) {
            problems.push((line.number, format!("`{key}` is here twice")));
        }
        seen.push(key);
        if let Some(inner) = line.inside.first() {
            problems.push((inner.number, "nothing sits inside a line here".to_string()));
        }
        let written = line.value.as_deref().unwrap_or_default();
        let read = match key {
            "folds" => match written {
                "yes" | "no" => {
                    pane.folds = written == "yes";
                    Ok(())
                }
                _ => Err(format!("`{key}: {written}`: write yes or no")),
            },
            "width" | "height" => size(written).map(|(size, is_share)| (pane.size, pane.is_share, pane.is_height) = (size, is_share, key == "height")).ok_or_else(|| format!("`{key}: {written}`: a size in px from 1 to 4000, or a share of the room from 1% to 99%")),
            _ => {
                let into = match key {
                    "min" => &mut pane.min,
                    "max" => &mut pane.max,
                    _ => &mut pane.leaves,
                };
                px(written).map(|size| *into = size).ok_or_else(|| format!("`{key}: {written}`: a size in px, a number from 1 to 4000"))
            }
        };
        problems.extend(read.err().map(|problem| (line.number, problem)));
    }
    problems
}

fn px(written: &str) -> Option<f32> {
    written.parse::<f32>().ok().filter(|size| (1. ..=4000.).contains(size))
}

/// A size and whether it is a share of the room.
fn size(written: &str) -> Option<(f32, bool)> {
    match written.strip_suffix('%') {
        Some(share) => share.parse::<f32>().ok().filter(|share| (1. ..=99.).contains(share)).map(|share| (share, true)),
        None => px(written).map(|size| (size, false)),
    }
}

/// The panes as Rust: `pane::CHAT_FILES` for each, and all of them, `PANES`.
pub fn code(panes: &[Written]) -> String {
    let constant = |name: &str| name.replace('-', "_").to_uppercase();
    let mut out = String::from("/// Every pane whose edge can be dragged (`ui/panes.md`).\npub mod pane {\n");
    for pane in panes {
        writeln!(
            out,
            "    pub const {}: super::Pane = super::Pane {{ name: {:?}, is_height: {}, size: {:?}, is_share: {}, min: {:?}, max: {:?}, leaves: {:?}, folds: {} }};",
            constant(&pane.name), pane.name, pane.is_height, pane.size, pane.is_share, pane.min, pane.max, pane.leaves, pane.folds
        )
        .unwrap();
    }
    let all: Vec<String> = panes.iter().map(|pane| format!("pane::{}", constant(&pane.name))).collect();
    writeln!(out, "}}\n\n/// Those panes, in the file's order: of one screen, the last narrows first.\npub const PANES: &[Pane] = &[{}];\n", all.join(", ")).unwrap();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: &str = "The panes.\n\n## files\n- width: 200\n- min: 140\n- max: 480\n- leaves: 320\n- folds: yes\n";

    #[test]
    fn a_pane_says_its_width_or_its_height_in_px_or_as_a_share() {
        let read = panes("panes.md", &format!("{ONE}\n## under\n- height: 30%\n- min: 100\n- max: 900\n- leaves: 160\n")).unwrap();
        assert_eq!(read[0], Written { name: "files".into(), is_height: false, size: 200., is_share: false, min: 140., max: 480., leaves: 320., folds: true });
        assert_eq!((read[1].is_height, read[1].size, read[1].is_share, read[1].folds), (true, 30., true, false));
        let code = code(&read);
        assert!(code.contains("pub const FILES: super::Pane = super::Pane { name: \"files\", is_height: false, size: 200.0,"), "{code}");
        assert!(code.contains("&[pane::FILES, pane::UNDER]"), "{code}");
    }

    #[test]
    fn a_mistake_names_its_line() {
        let wrong = |from: &str, to: &str| panes("panes.md", &ONE.replace(from, to)).unwrap_err();
        assert_eq!(wrong("- width: 200", "- width: 900"), ["panes.md, line 3: `## files`: min 140 ≤ size 900 ≤ max 480, so it opens inside its bounds"]);
        assert_eq!(wrong("- width: 200", "- width: 120%"), ["panes.md, line 4: `width: 120%`: a size in px from 1 to 4000, or a share of the room from 1% to 99%"]);
        assert_eq!(wrong("- min: 140", "- min: 480"), ["panes.md, line 3: `## files`: its edge can be dragged, so give a `min` below its `max`"]);
        assert_eq!(wrong("- leaves: 320\n", ""), ["panes.md, line 3: `## files` needs `- leaves: ...`"]);
        assert_eq!(wrong("- width: 200", "- width: 200\n- height: 200"), ["panes.md, line 3: `## files`: say its `width` or its `height`, one of them"]);
        assert_eq!(wrong("- folds: yes", "- folds: maybe"), ["panes.md, line 8: `folds: maybe`: write yes or no"]);
        assert_eq!(wrong("- folds: yes", "- colour: red"), ["panes.md, line 8: `colour`: a pane says only width, height, min, max, leaves, folds"]);
        assert_eq!(wrong("## files", "## left"), ["panes.md, line 3: `## left`: that is a column of the frame (ui/layout.md)"]);
    }
}
