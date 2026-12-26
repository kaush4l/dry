//! list.rs: a list of what is to be made, in the form that `skills/live-goal.md` gives it: the ideas of a
//! mission, and the steps on a lead's pad. One form, read and written here and nowhere else.
//!
//! ```text
//! - [>] 1. A page with the timers: from "pick green or black"
//!   - seen when: says(python3 test.py): ok
//!   - size: small, about 12 calls
//!   - needs: 2
//!   - next: the sound
//! - [x] 0. The numbers are kept
//!   - took: 9 calls
//!   - seen: test.py, 4 tests, OK
//!
//!   [.] open    [>] at work    [x] made    [!] stuck
//! ```
//!
//! What a line says that is none of these is kept as it stands: a person may write in the file too.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mark {
    #[default]
    Open,
    AtWork,
    Made,
    Stuck,
}

impl Mark {
    const EVERY: [(Mark, char); 4] = [(Mark::Open, '.'), (Mark::AtWork, '>'), (Mark::Made, 'x'), (Mark::Stuck, '!')];

    /// For a page.
    pub fn word(self) -> &'static str {
        match self {
            Mark::Open => "open",
            Mark::AtWork => "at-work",
            Mark::Made => "made",
            Mark::Stuck => "stuck",
        }
    }

    fn of(letter: char) -> Option<Mark> {
        let letter = if letter == ' ' { '.' } else { letter.to_ascii_lowercase() };
        Mark::EVERY.iter().find(|(_, known)| *known == letter).map(|(mark, _)| *mark)
    }

    fn letter(self) -> char {
        Mark::EVERY.iter().find(|(mark, _)| *mark == self).map_or('.', |(_, letter)| *letter)
    }
}

/// How much work something is thought to be. Progress is weighed by it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Size {
    Small,
    #[default]
    Middle,
    Large,
}

impl Size {
    const EVERY: [(Size, &'static str, u32); 3] = [(Size::Small, "small", 1), (Size::Middle, "middle", 3), (Size::Large, "large", 8)];

    pub fn named(name: &str) -> Option<Size> {
        Size::EVERY.iter().find(|(_, known, _)| *known == name.trim()).map(|(size, ..)| *size)
    }

    pub fn word(self) -> &'static str {
        Size::EVERY.iter().find(|(size, ..)| *size == self).map_or("", |(_, word, _)| word)
    }

    fn weight(self) -> u32 {
        Size::EVERY.iter().find(|(size, ..)| *size == self).map_or(0, |(.., weight)| *weight)
    }
}

/// One thing to be made.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    pub n: usize,
    /// In one line, with the words it comes from where somebody wrote them there.
    pub what: String,
    pub mark: Mark,
    /// By what it is seen (`shown.rs`).
    pub when: String,
    /// None: nobody has said.
    pub size: Option<Size>,
    /// The model calls it is thought to take, and those it took.
    pub calls: Option<u32>,
    pub took: Option<u32>,
    /// The numbers of those that have to be made first.
    pub needs: Vec<usize>,
    pub next: String,
    /// What showed it.
    pub seen: String,
    /// Which agent has it.
    pub who: String,
    /// Lines under it that say something else.
    pub others: Vec<String>,
}

/// The items in this text, in their order. A line that is none and stands under one is that one's.
pub fn read(text: &str) -> Vec<Item> {
    let mut items: Vec<Item> = Vec::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        match (begun(line, items.len()), items.last_mut()) {
            (Some(item), _) => items.push(item),
            (None, Some(item)) => item.hears(line),
            (None, None) => {}
        }
    }
    items
}

pub fn write(items: &[Item]) -> String {
    items.iter().map(Item::write).collect::<Vec<_>>().join("\n")
}

/// `- [>] 1. A page`, where it stands at the beginning of the line. One with no number is given the next.
fn begun(line: &str, before: usize) -> Option<Item> {
    let rest = line.strip_prefix("- [").or_else(|| line.strip_prefix("* ["))?;
    let mut letters = rest.chars();
    let mark = Mark::of(letters.next()?)?;
    let rest = letters.as_str().strip_prefix(']')?.trim();
    let numbered = rest.split_once('.').and_then(|(n, what)| Some((n.trim().parse().ok()?, what.trim())));
    let (n, what) = numbered.unwrap_or((before + 1, rest));
    Some(Item { n, what: what.to_string(), mark, ..Item::default() })
}

impl Item {
    fn hears(&mut self, line: &str) {
        let bare = line.trim().trim_start_matches("- ").trim();
        let Some((key, value)) = bare.split_once(':').map(|(key, value)| (key.trim().to_lowercase(), value.trim())) else {
            return self.others.push(line.trim_end().to_string());
        };
        match key.as_str() {
            "seen when" => self.when = value.to_string(),
            "next" => self.next = value.to_string(),
            "seen" => self.seen = value.to_string(),
            "who" => self.who = value.to_string(),
            "took" => self.took = number_in(value),
            "needs" => self.needs = value.split([',', ' ']).filter_map(|n| n.trim().parse().ok()).collect(),
            "size" => {
                let (size, calls) = value.split_once(',').unwrap_or((value, ""));
                (self.size, self.calls) = (Size::named(size), number_in(calls));
            }
            _ => self.others.push(line.trim_end().to_string()),
        }
    }

    pub fn write(&self) -> String {
        let calls = |calls: u32| format!("{calls} call{}", if calls == 1 { "" } else { "s" });
        let size = self.size.map(|size| format!("{}{}", size.word(), self.calls.map_or(String::new(), |most| format!(", about {}", calls(most)))));
        let needs = self.needs.iter().map(usize::to_string).collect::<Vec<_>>().join(", ");
        let keys = [("seen when", self.when.clone()), ("size", size.unwrap_or_default()), ("needs", needs), ("who", self.who.clone()), ("next", self.next.clone()), ("took", self.took.map(calls).unwrap_or_default()), ("seen", self.seen.clone())];
        let under = keys.iter().filter(|(_, value)| !value.is_empty()).map(|(key, value)| format!("\n  - {key}: {}", one_line(value)));
        let others = self.others.iter().map(|line| format!("\n{line}"));
        format!("- [{}] {}. {}{}", self.mark.letter(), self.n, one_line(&self.what), under.chain(others).collect::<String>())
    }

    /// What it is, without the words of the person it comes from.
    pub fn title(&self) -> &str {
        self.what.split_once(": from ").map_or(&self.what, |(title, _)| title)
    }

    /// It was made and seen, and somebody works on it once more.
    pub fn is_mended(&self) -> bool {
        self.mark == Mark::AtWork && !self.seen.is_empty()
    }

    /// It can be begun: nobody has it, and what it needs is made.
    pub fn is_ready(&self, among: &[Item]) -> bool {
        self.mark == Mark::Open && self.needs.iter().all(|need| among.iter().any(|item| item.n == *need && item.mark == Mark::Made))
    }
}

/// How much of it is made, in percent, each weighed by its size: only what was seen counts, and it still does while it
/// is mended. None of an empty list.
pub fn progress(items: &[Item]) -> Option<u32> {
    let weight = |item: &Item| item.size.unwrap_or_default().weight();
    let all: u32 = items.iter().map(weight).sum();
    let made: u32 = items.iter().filter(|item| item.mark == Mark::Made || item.is_mended()).map(weight).sum();
    (all > 0).then(|| made * 100 / all)
}

fn number_in(words: &str) -> Option<u32> {
    words.split(|letter: char| !letter.is_ascii_digit()).find(|digits| !digits.is_empty())?.parse().ok()
}

pub fn one_line(words: &str) -> String {
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "- [>] 1. A page with the timers: from \"pick green or black\"\n  - seen when: says(python3 test.py): ok\n  - size: small, about 12 calls\n  - needs: 2, 3\n  - who: lead-1\n  - next: the sound\n- [x] 0. The numbers are kept\n  - took: 1 call\n  - seen: test.py: 4 tests, OK\n  I wrote this myself\n- [.] 4. A sound\n- [!] 5. On a phone";

    #[test]
    fn a_list_is_the_same_after_it_was_read_and_written_with_every_line_of_a_person() {
        let items = read(LIST);
        assert_eq!(write(&items), LIST);
        assert_eq!((items[0].size, items[0].calls, &items[0].needs, items[1].took), (Some(Size::Small), Some(12), &vec![2, 3], Some(1)));
        assert_eq!(items[1].others, ["  I wrote this myself"]);
        assert_eq!(items.iter().map(|item| item.mark).collect::<Vec<_>>(), [Mark::AtWork, Mark::Made, Mark::Open, Mark::Stuck]);
    }

    #[test]
    fn one_written_as_a_checklist_with_no_numbers_is_read_too() {
        let items = read("- [ ] One\n- [X] Two\nno item");
        assert_eq!(items.iter().map(|item| (item.n, item.what.as_str(), item.mark)).collect::<Vec<_>>(), [(1, "One", Mark::Open), (2, "Two", Mark::Made)]);
    }

    #[test]
    fn progress_is_what_was_seen_weighed_by_its_size() {
        let items = read("- [x] 1. a\n  - size: small\n- [>] 2. b\n  - size: large\n- [x] 3. c");
        assert_eq!((progress(&items), progress(&[])), (Some(33), None));
        // One that is mended was seen once: only a proof that fails takes that away.
        let mended = read("- [>] 1. a\n  - seen: it runs\n- [>] 2. b");
        assert_eq!(progress(&mended), Some(50));
    }

    #[test]
    fn one_is_ready_once_all_it_needs_is_made() {
        let mut items = read("- [.] 1. a\n- [.] 2. b\n  - needs: 1");
        assert!(items[0].is_ready(&items) && !items[1].is_ready(&items));
        items[0].mark = Mark::Made;
        assert!(items[1].is_ready(&items));
    }
}
