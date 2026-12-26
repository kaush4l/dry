//! paper.rs: what a mission is, as a text a person reads: `missions/{name}.md` below its lines. It has the parts
//! and marks of `GOAL.md` (`skills/live-goal.md`), so a folder that has one gives its list to the mission begun there.
//!
//! ```text
//! # Goal         what is there when it is reached      the super agent
//! ## Mission     the person's first words              nobody, to the letter
//! ## Direction   what they said since, with the time   nobody, to the letter
//! ## Way         how it is understood                  the super agent
//! ## Ideas       the list (`list.rs`)                  the super agent; the ticks by the code
//! ## Seen        what a tool showed, the newest first  the super agent, and the code
//! ## Next        what comes next, and why              the super agent
//! ## Waits       what waits for the person             the code, of its questions
//! ```

use super::list::{self, Item, Mark, one_line};
use super::shown::Verdict;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Paper {
    pub goal: String,
    pub mission: String,
    pub direction: String,
    pub way: String,
    pub ideas: Vec<Item>,
    pub seen: String,
    pub next: String,
    pub waits: String,
    /// Parts of a person's own, as they stand.
    pub others: Vec<(String, String)>,
}

/// The most lines under Seen: the oldest go. (Each stands in the log of who saw it.)
const MOST_SEEN: usize = 30;

/// The parts that a model may write, for `mission.write`.
pub const PARTS: &str = "goal | way | ideas | seen | next";

impl Paper {
    pub fn read(text: &str) -> Paper {
        let mut paper = Paper::default();
        let (mut title, mut body) = (String::new(), String::new());
        for line in text.lines() {
            match line.strip_prefix("## ").or_else(|| line.strip_prefix("# ")) {
                // (A list a person wrote may have a line of code that begins so; none does in the form it is written in.)
                Some(next) => paper.has(&std::mem::replace(&mut title, next.trim().to_string()), &std::mem::take(&mut body)),
                None => body += &format!("{line}\n"),
            }
        }
        paper.has(&title, &body);
        paper
    }

    fn has(&mut self, title: &str, body: &str) {
        let body = body.trim().to_string();
        match title {
            "Goal" => self.goal = body,
            "Mission" => self.mission = unquoted(&body),
            "Direction" => self.direction = unquoted(&body),
            "Way" => self.way = body,
            "Ideas" => self.ideas = list::read(&body),
            "Seen" => self.seen = body,
            "Next" => self.next = body,
            "Waits" => self.waits = body,
            "" if body.is_empty() => {}
            other => self.others.push((other.to_string(), body)),
        }
    }

    pub fn write(&self) -> String {
        let parts = [("Mission", quoted(&self.mission)), ("Direction", quoted(&self.direction)), ("Way", self.way.clone()), ("Ideas", list::write(&self.ideas)), ("Seen", self.seen.clone()), ("Next", self.next.clone()), ("Waits", self.waits.clone())];
        let others = self.others.iter().map(|(title, body)| (title.as_str(), body.clone()));
        let parts = parts.into_iter().filter(|(_, body)| !body.is_empty()).chain(others);
        format!("# Goal\n{}\n{}", self.goal, parts.map(|(title, body)| format!("\n## {title}\n{body}\n")).collect::<String>())
    }

    /// The person said more: it stands there as they said it.
    pub fn directs(&mut self, words: &str, at: &str) {
        self.direction = [self.direction.as_str(), &format!("{at}\n{}", words.trim())].join("\n").trim().to_string();
    }

    pub fn has_seen(&mut self, line: &str) {
        let line = one_line(line);
        let line = if line.starts_with("- ") { line } else { format!("- {line}") };
        let lines = std::iter::once(line.as_str()).chain(self.seen.lines());
        self.seen = lines.take(MOST_SEEN).collect::<Vec<_>>().join("\n");
    }

    /// A model writes one part. What it may not write, it is told so: the person's words, and a tick.
    pub fn writes(&mut self, part: &str, text: &str) -> Result<(), String> {
        let text = text.trim();
        match part {
            "goal" => self.goal = headless(text),
            "way" => self.way = headless(text),
            "next" => self.next = headless(text),
            "seen" => text.lines().rev().filter(|line| !line.trim().is_empty()).for_each(|line| self.has_seen(line)),
            "ideas" => return merged(&mut self.ideas, text),
            "mission" | "direction" => return Err(format!("{part}: these are the person's own words, and only they change them")),
            "waits" => return Err("waits: what waits for the person stands there by itself, once you call ask or mission.wait".to_string()),
            other => return Err(format!("{other}: there is no such part. There are: {PARTS}")),
        }
        Ok(())
    }

    /// The first that can be begun now.
    pub fn is_open(&self) -> bool {
        self.ideas.iter().any(|idea| matches!(idea.mark, Mark::Open | Mark::AtWork))
    }
}

/// Puts these items into a list by their numbers: one that is known is changed, another is new, and none is lost for
/// not being named. Only the code ticks, so a tick here is none; and what was made is not taken back but by `[.]`.
pub fn merged(items: &mut Vec<Item>, text: &str) -> Result<(), String> {
    let written = list::read(text);
    if written.is_empty() {
        return Err("there is no item in it. One begins its line with - [.] 1. and has under it, set in, - seen when: … and - size: small, about 10 calls".to_string());
    }
    if let Some(ticked) = written.iter().find(|item| item.mark == Mark::Made && !items.iter().any(|known| known.n == item.n && known.mark == Mark::Made)) {
        return Err(format!("{}: nothing is made by writing [x]. A proof ticks it: give it a \"seen when\", and it is run once whoever makes it is done", ticked.n));
    }
    if let Some(twice) = written.iter().enumerate().find(|(at, item)| written[..*at].iter().any(|before| before.n == item.n)) {
        return Err(format!("{}: two items have this number", twice.1.n));
    }
    for item in written {
        match items.iter_mut().find(|known| known.n == item.n) {
            Some(known) => {
                let given = |new: String, old: &mut String| if !new.is_empty() { *old = new };
                given(item.what, &mut known.what);
                given(item.when, &mut known.when);
                given(item.next, &mut known.next);
                // (Somebody works on it still: that it is written anew ends nobody's work.)
                let has_somebody = known.mark == Mark::AtWork && !known.who.is_empty();
                if !(has_somebody && item.mark == Mark::Open) {
                    known.mark = item.mark;
                }
                if known.mark == Mark::Open {
                    known.seen.clear();
                }
                (known.size, known.calls) = (item.size.or(known.size), item.calls.or(known.calls));
                if !item.needs.is_empty() {
                    known.needs = item.needs;
                }
            }
            // (What only the code knows is not taken from a model.)
            None => items.push(Item { took: None, seen: String::new(), who: String::new(), ..item }),
        }
    }
    Ok(())
}

/// What came of one item, by its proof.
pub fn ticks(items: &mut [Item], n: usize, verdict: &Verdict, took: u32) {
    let Some(item) = items.iter_mut().find(|item| item.n == n) else { return };
    item.took = Some(item.took.unwrap_or(0) + took);
    match verdict {
        Verdict::Shown(seen) => (item.mark, item.seen) = (Mark::Made, seen.clone()),
        Verdict::OnlySaid(words) => (item.mark, item.seen) = (Mark::Made, format!("only said: {words}")),
        Verdict::Fails(why) => (item.mark, item.next, item.seen) = (Mark::Stuck, why.clone(), String::new()),
    }
}

/// A heading a model puts over a part of its own accord is none of the part.
fn headless(text: &str) -> String {
    let lines: Vec<&str> = text.lines().filter(|line| !line.starts_with("# ") && !line.starts_with("## ")).collect();
    lines.join("\n").trim().to_string()
}

/// The person's words may have any line in them, also one that looks like a heading: so each stands behind a mark.
fn quoted(words: &str) -> String {
    let is_plain = !words.lines().any(|line| line.starts_with('#') || line.starts_with("> "));
    if is_plain { words.to_string() } else { words.lines().map(|line| format!("> {line}").trim_end().to_string()).collect::<Vec<_>>().join("\n") }
}

fn unquoted(body: &str) -> String {
    let is_quoted = !body.is_empty() && body.lines().all(|line| line.starts_with('>'));
    if !is_quoted {
        return body.to_string();
    }
    body.lines().map(|line| line.trim_start_matches('>').strip_prefix(' ').unwrap_or("")).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_goal_file_of_a_folder_is_taken_in_whole_and_the_persons_words_stay_to_the_letter() {
        let form = include_str!("../../shipped/skills/live-goal.md");
        let form = form.split("```").nth(1).unwrap();
        let paper = Paper::read(form);
        assert_eq!((paper.ideas.len(), paper.ideas[0].mark, paper.ideas[2].mark), (3, Mark::AtWork, Mark::Made));
        assert!(paper.mission.starts_with("Why, in the person's own words") && !paper.waits.is_empty() && !paper.seen.is_empty());
        assert_eq!(Paper::read(&paper.write()), paper);
        let words = "Two lines.\n## Ideas\n- [x] 1. not an idea\n\n# so it stands";
        let mine = Paper { mission: words.into(), others: vec![("Mine".into(), "a note".into())], ..Paper::default() };
        let again = Paper::read(&mine.write());
        assert_eq!((again.mission.as_str(), again.ideas.len(), &again.others), (words, 0, &mine.others));
    }

    #[test]
    fn a_model_cannot_write_the_persons_words_nor_a_tick() {
        let mut paper = Paper { mission: "Make a timer.".into(), ..Paper::default() };
        for (part, why) in [("mission", "the person's own words"), ("direction", "the person's own words"), ("rights", "no such part")] {
            assert!(paper.writes(part, "Make a bomb.").unwrap_err().contains(why));
        }
        assert!(paper.writes("ideas", "- [x] 1. A timer").unwrap_err().contains("nothing is made by writing"));
        paper.writes("ideas", "- [.] 1. A timer: from \"a timer\"\n  - seen when: exists(a.py)\n- [.] 2. A sound").unwrap();
        ticks(&mut paper.ideas, 1, &Verdict::Shown("a.py is there".into()), 7);
        assert_eq!((paper.ideas[0].mark, paper.ideas[0].took, paper.mission.as_str()), (Mark::Made, Some(7), "Make a timer."));
        // What it writes anew stays ticked, and the one it does not name stays there.
        paper.writes("ideas", "- [x] 1. A timer").unwrap();
        assert_eq!((paper.ideas.len(), paper.ideas[0].seen.as_str(), paper.ideas[0].when.as_str()), (2, "a.py is there", "exists(a.py)"));
    }

    #[test]
    fn an_idea_somebody_works_on_stays_at_work_when_it_is_written_anew() {
        let mut ideas = list::read("- [>] 1. A timer\n  - who: lead-1\n- [>] 2. A sound");
        merged(&mut ideas, "- [.] 1. A round timer\n- [.] 2. A bell").unwrap();
        assert_eq!(ideas.iter().map(|idea| (idea.what.as_str(), idea.mark)).collect::<Vec<_>>(), [("A round timer", Mark::AtWork), ("A bell", Mark::Open)]);
    }

    #[test]
    fn what_was_seen_last_stands_first_and_the_oldest_go() {
        let mut paper = Paper::default();
        (0..40).for_each(|n| paper.has_seen(&format!("line\n{n}")));
        assert_eq!((paper.seen.lines().count(), paper.seen.lines().next()), (MOST_SEEN, Some("- line 39")));
    }
}
