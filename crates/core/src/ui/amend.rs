//! One value changed in a reply's text, every other line left as it was: a
//! progress further on, a table's row, where a slider stands. The one place
//! that writes in what a model wrote.
//!
//! ```text
//!   set(text, "Score", "4") ──► its lines, read as `reply.rs` reads them
//!                                 │ which one goes by Score?  its words, else what it is
//!                                 ▼
//!                      - label: 3  ──►  - label: 4        (its own words)
//!                      - slider: Volume ──► - value: 7    (a line inside it)
//!                                 │
//!                                 └──► read again as a reply: a wrong value is said, nothing is changed
//! ```

use super::reply::{IN_A_REPLY, Mark, Reply, cells, indent, is_a_control, item, kept, marked, named, unescaped};

/// A line of an element, and what is around it.
struct Written<'a> {
    /// Its place among the text's lines.
    at: usize,
    /// How many lines it is inside of.
    depth: usize,
    /// What it is, without its look: `button` of `button.quiet`.
    key: &'a str,
    value: &'a str,
    /// The line it is inside of, by its place in the list.
    around: Option<usize>,
}

/// `text` with `value` in the element that goes by `name`. The error says
/// which names there are, or what is wrong with the value.
pub fn set(text: &str, name: &str, value: &str) -> Result<String, String> {
    changed(text, value, |written| place(written, name))
}

/// `text` with `value` in one of what the person can set, by its place among those
/// (`Reply::controls`): what else has the same words does not matter.
pub fn put_in(text: &str, control: usize, value: &str) -> Result<String, String> {
    changed(text, value, |written| {
        let is_one = |at: &usize| is_a_control(written[*at].key) && can_be_set(written, &written[*at]) == Some(*at);
        (0..written.len()).filter(is_one).nth(control).ok_or_else(|| format!("there is no control {}", control + 1))
    })
}

fn changed(text: &str, value: &str, which: impl FnOnce(&[Written]) -> Result<usize, String>) -> Result<String, String> {
    let text = unescaped(text);
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let given: Vec<&str> = text.lines().collect();
    let written = written(&given);
    let one = &written[which(&written)?];
    // A value is on one line.
    let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
    let value = in_its_row(&written, one, &value);
    match held_in(&written, one) {
        None => lines[one.at] = with_value(given[one.at], &value),
        Some(key) => match inside(&written, one).find(|inner| inner.key == key) {
            // A box with nothing in it is one that says no value.
            Some(inner) if value.is_empty() && one.key == "input" => drop(lines.remove(inner.at)),
            None if value.is_empty() && one.key == "input" => {}
            Some(inner) => lines[inner.at] = with_value(given[inner.at], &value),
            None => {
                let deep = inside(&written, one).next().map_or(indent(given[one.at]) + 2, |first| indent(given[first.at]));
                lines.insert(one.at + 1, format!("{}- {key}: {value}", " ".repeat(deep)));
            }
        },
    }
    let changed = lines.join("\n");
    match Reply::read(&changed) {
        Ok(_) => Ok(changed),
        Err(problems) => Err(problems.join(" ")),
    }
}

/// Every element's lines, in the order written.
fn written<'a>(lines: &[&'a str]) -> Vec<Written<'a>> {
    let mut written: Vec<Written> = Vec::new();
    for (at, mark) in marked(lines, &kept()).into_iter().enumerate() {
        let (Mark::Element(depth), Some((path, value))) = (mark, item(lines[at])) else { continue };
        let around = written.iter().rposition(|before| before.depth < depth).filter(|_| depth > 0);
        written.push(Written { at, depth, key: path.split('.').next().unwrap_or(path), value: value.unwrap_or_default(), around });
    }
    written
}

fn inside<'a, 'b>(written: &'b [Written<'a>], one: &'b Written<'a>) -> impl Iterator<Item = &'b Written<'a>> {
    written.iter().filter(move |inner| inner.around.is_some_and(|around| written[around].at == one.at))
}

fn is_in(written: &[Written], one: &Written, around: &str) -> bool {
    one.around.is_some_and(|at| written[at].key == around)
}

/// The place of the line `name` means: the only one with those words, or
/// else the only one of that kind (`progress`).
fn place(written: &[Written], name: &str) -> Result<usize, String> {
    let wanted = named(name);
    let of = |goes: &dyn Fn(&Written) -> bool| -> Vec<usize> {
        let found = written.iter().filter(|one| goes(one)).filter_map(|one| can_be_set(written, one));
        let mut found: Vec<usize> = found.collect();
        found.dedup();
        found
    };
    let by_words = of(&|one| words(written, one).iter().any(|words| named(words) == wanted));
    let found = if by_words.is_empty() { of(&|one| IN_A_REPLY.contains(&one.key) && one.key == wanted) } else { by_words };
    match found[..] {
        [one] => Ok(one),
        [] => Err(format!("{name}: nothing here goes by that; there is {}", names(written).join(", "))),
        _ => Err(format!("{name}: {} go by that: give each words of its own", found.len())),
    }
}

/// The words a line goes by: its own, and a label given inside it. A
/// table's row goes by its first cell.
fn words<'a>(written: &[Written<'a>], one: &Written<'a>) -> Vec<&'a str> {
    if one.key == "row" && is_in(written, one, "table") {
        return cells(one.value).into_iter().take(1).collect();
    }
    let labels = inside(written, one).filter(|inner| ["label", "hint", "title"].contains(&inner.key) && !holds_elements(one.key)).map(|inner| inner.value);
    std::iter::once(one.value).chain(labels).filter(|words| !words.is_empty()).collect()
}

fn holds_elements(key: &str) -> bool {
    ["card", "row", "grid", "tab", "section", "entry", "collapsible", "accordion", "description-list"].contains(&key)
}

/// The place of the line that is set when `one` is meant: its own, or, for
/// what only holds others, that of the one element in it. None for what
/// has nothing to set.
fn can_be_set(written: &[Written], one: &Written) -> Option<usize> {
    let at = written.iter().position(|line| line.at == one.at)?;
    if one.key == "row" && is_in(written, one, "table") {
        return Some(at);
    }
    // Inside an element that holds no others, a line is one of its keys.
    let is_key = one.around.is_some_and(|around| !holds_elements(written[around].key));
    if holds_elements(one.key) {
        let mut held = inside(written, one);
        return held.next().filter(|_| held.next().is_none()).and_then(|only| can_be_set(written, only));
    }
    (!is_key && IN_A_REPLY.contains(&one.key) && !["table", "separator"].contains(&one.key)).then_some(at)
}

/// The key inside `one` that holds its value; none when its own words do.
fn held_in(written: &[Written], one: &Written) -> Option<&'static str> {
    let has = |key: &str| inside(written, one).any(|inner| inner.key == key);
    match one.key {
        "slider" | "input" | "radio" | "stepper" | "color-picker" => Some("value"),
        "switch" | "checkbox" => Some("on"),
        // Its own words may be what it is called (`reply.rs`).
        "rating" if has("stars") => Some("stars"),
        "rating" if one.value.parse::<f32>().is_err() => Some("value"),
        "select" if has("value") || !inside(written, one).any(|inner| inner.key == "option" && inner.value == one.value) => Some("value"),
        _ => None,
    }
}

/// A row's value without its first cell keeps the one it has: the row
/// `Ada | 3` set to `4` is `Ada | 4`.
fn in_its_row(written: &[Written], one: &Written, value: &str) -> String {
    let (had, given) = (cells(one.value), cells(value));
    match one.key == "row" && is_in(written, one, "table") && given.len() + 1 == had.len() {
        true => format!("{} | {}", had[0], given.join(" | ")),
        false => value.to_string(),
    }
}

/// A line with another value: how far in it is, and its key, stay.
fn with_value(line: &str, value: &str) -> String {
    let key = line.split_once(':').map_or(line, |(key, _)| key);
    format!("{}: {value}", key.trim_end())
}

/// Every name something can be set by, to tell a model. What has only a
/// number for words goes by what it is: `progress`.
fn names(written: &[Written]) -> Vec<String> {
    let of = |one: &Written| can_be_set(written, one).map(|_| words(written, one).into_iter().find(|words| words.parse::<f32>().is_err()).unwrap_or(one.key).to_string());
    let mut names: Vec<String> = written.iter().filter_map(of).collect();
    names.dedup();
    if names.is_empty() { vec!["nothing to set".to_string()] } else { names }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAME: &str = "Round one.\n- card: Score\n  - label: 3\n- progress: 20\n- slider: Volume\n  - max: 10\n- switch: Loud\n- table: Name | Points\n  - row: Ada | 3\n  - row: Bo | 5\n- select: Size\n  - option: Small\n  - option: Large\n- rating: How was it?\n- button: Next";

    #[test]
    fn one_value_is_changed_and_every_other_line_stays() {
        let changed = |name: &str, value: &str, before: &str, after: &str| assert_eq!(set(GAME, name, value).unwrap(), GAME.replacen(before, after, 1), "{name}");
        changed("progress", "40", "- progress: 20", "- progress: 40");
        // A card with one thing in it goes by the card's title.
        changed("Score", "4", "- label: 3", "- label: 4");
        changed("volume", "7", "  - max: 10", "  - value: 7\n  - max: 10");
        changed("Loud", "yes", "- switch: Loud", "- switch: Loud\n  - on: yes");
        changed("Ada", "4", "- row: Ada | 3", "- row: Ada | 4");
        changed("Bo", "Bob | 6", "- row: Bo | 5", "- row: Bob | 6");
        changed("Size", "Large", "- select: Size", "- select: Size\n  - value: Large");
        changed("How was it?", "4", "- rating: How was it?", "- rating: How was it?\n  - value: 4");
        changed("Next", "Go on", "- button: Next", "- button: Go on");
        let twice = set(&set(GAME, "Volume", "7").unwrap(), "Volume", "8").unwrap();
        assert!(twice.contains("  - value: 8\n") && !twice.contains("value: 7"), "{twice}");
    }

    #[test]
    fn a_name_nothing_has_or_a_wrong_value_changes_nothing_and_says_why() {
        let wrong = |name: &str, value: &str| set(GAME, name, value).unwrap_err();
        assert_eq!(wrong("Lives", "3"), "Lives: nothing here goes by that; there is Score, label, progress, Volume, Loud, Ada, Bo, Size, How was it?, Next");
        assert!(wrong("Volume", "99").contains("value is 99, which is not from 0 to 10"));
        assert!(set("- label: a\n- label: b", "label", "c").unwrap_err().contains("2 go by that"));
    }

    #[test]
    fn a_control_is_set_by_its_place_whatever_else_has_its_words() {
        let text = "- label: Volume\n- card: Sound\n  - slider: Volume\n    - max: 10\n  - switch: Loud\n- input: Name\n  - value: Ada";
        assert!(set(text, "Volume", "7").unwrap_err().contains("2 go by that"));
        assert_eq!(put_in(text, 0, "7").unwrap(), text.replace("    - max: 10", "    - value: 7\n    - max: 10"));
        assert_eq!(put_in(text, 1, "yes").unwrap(), text.replace("Loud", "Loud\n    - on: yes"));
        assert_eq!(put_in(text, 2, "Bo").unwrap(), text.replace("Ada", "Bo"));
        // Emptied by the person: it begins with nothing, not with what the model gave.
        assert_eq!(put_in(text, 2, "").unwrap(), text.replace("\n  - value: Ada", ""));
        assert_eq!(put_in(text, 3, "x").unwrap_err(), "there is no control 4");
        assert!(put_in(text, 0, "11").unwrap_err().contains("not from 0 to 10"));
    }

    #[test]
    fn a_line_inside_deeper_ones_is_found_and_keeps_its_place() {
        let text = "- card: Mix\n    - row\n        - slider: Red\n            - max: 255\n        - slider: Blue\n            - max: 255";
        assert_eq!(set(text, "Blue", "9").unwrap(), format!("{}\n            - value: 9\n            - max: 255", text.rsplit_once('\n').unwrap().0));
        let list = "- description-list\n  - entry: Points\n    - label: 3";
        assert_eq!(set(list, "Points", "4").unwrap(), list.replace("label: 3", "label: 4"));
    }
}
