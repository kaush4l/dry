//! form.rs: a split as the super agent writes it, read line by line. It is a form, so that a small model
//! has only to fill it in, and each line that cannot be read is named with what may stand there. A line
//! written twice adds to the first, or is refused where only one can hold: none is lost without a word.
//!
//! ```text
//! - called: Habit tracker
//! - never: send anything
//! - item: The page counts habits
//!   - from: 1, 2
//!   - by: builder
//!   - done when: + adds one, and it is there after a reload
//! - item: The page is tried on a phone
//!   …
//! - who: phone tester
//!   - is: tester
//!   - told: a finger is as wide as 9 mm
//! - no work: 3, a greeting
//! ```

use std::collections::BTreeSet;

use crate::job::{Item, NoItem, SubAgent};
use crate::which::Pick;

/// How one is written, for who writes it.
pub const HOW: &str = "A line for each thing, as a block:
- item: what is to be there afterwards
  - from: the numbers of the sentences it comes from: 1, 2
  - by: who does it
  - done when: what is seen then, for each wish in it
  - needs: the numbers of items before it that it builds on (leave out: none)
  - files: only where they said that nothing else may change: what may (leave out: any)
  - question: yes, when it only asks for an answer and nothing is to be changed
  - tried by: who tries it (leave out: the tester)
  - measure: only where they want a number to get better (faster, smaller, more of them right) in what is there or in an item before this one: what is counted, in which unit. The code measures it before, and after each of many small changes, and keeps what is better: this is one item, and none is needed for measuring
  - better: lower or higher, under a measure
  - wanted: the number they named, in that unit (leave out: as good as it gets)
- who: a name you give, only where one of those who can do work here has to know more or may do less for this
  - is: which of them it is made from; then write its name at by or tried by
  - told: what it has to know beside its item
  - without: the tools that are taken from it (leave out: none)
- called: a name for all of it, two to four words, in their language
- no work: 3, why that sentence asks for nothing
- answer: 4, the answer to a sentence that only asks, which you know
- never: what must not happen, where they said so
- in: the name of an earlier quest, when this changes or goes on with what that one made: its files are only there";

/// What stands after `in:` where a file of an earlier quest is named, and another is meant.
pub const NEW: &str = "new";

/// In `seen` while the lines under a `who` are read.
const WHO: &str = "who";

/// What was written.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Form {
    pub called: Option<String>,
    pub goes_on_with: Option<String>,
    pub never: Vec<String>,
    pub items: Vec<Item>,
    pub who: Vec<SubAgent>,
    pub others: Vec<(usize, NoItem)>,
}

/// The form as a call gives it. A model may name the argument before it: `form, <<<`.
pub fn given(input: &str) -> Result<Form, String> {
    let named = input.trim_start().strip_prefix("form").map(|rest| rest.trim_start_matches([',', ':', '=', ' '])).filter(|rest| rest.starts_with("<<<"));
    let block = named.and_then(|rest| engine::format::block::read(rest).ok().flatten()).map(|block| block.text);
    read(block.unwrap_or(input))
}

/// The form, or every line of it that is wrong.
pub fn read(text: &str) -> Result<Form, String> {
    let (mut form, mut wrong, mut seen) = (Form::default(), Vec::new(), BTreeSet::new());
    for line in text.lines() {
        let line = line.trim().trim_start_matches(['-', '*']).trim();
        if line.is_empty() {
            continue;
        }
        if ["item", "who"].iter().any(|name| line.split_once(':').is_some_and(|(is, _)| is.trim().trim_matches('*').eq_ignore_ascii_case(name))) {
            wrong.extend(half_measured(&seen));
        }
        if let Err(why) = form.line(line, &mut seen) {
            wrong.push(format!("`{line}`: {why}"));
        }
    }
    wrong.extend(half_measured(&seen));
    if wrong.is_empty() { Ok(form) } else { Err(wrong.join("\n")) }
}

/// What is missing of an item's measure: which way is better is not guessed.
fn half_measured(seen: &BTreeSet<String>) -> Option<String> {
    let [is_measured, says_better, is_wanted] = ["measure", "better", "wanted"].map(|name| seen.contains(name));
    match (is_measured, says_better) {
        (true, false) => Some("an item with `measure` needs `better: lower` or `better: higher` too".to_string()),
        (false, _) if says_better || is_wanted => Some("an item with `better` or `wanted` needs `measure` too: what is counted, in which unit".to_string()),
        _ => None,
    }
}

impl Form {
    /// `seen`: the lines of the item that is read now that can stand there once, and those of the whole.
    fn line(&mut self, line: &str, seen: &mut BTreeSet<String>) -> Result<(), String> {
        const LINES: &str = "a line is one of item, from, by, tried by, done when, needs, files, without, model, question, measure, better, wanted, who, is, told, no work, answer, never, called, in; then a colon and its words, all on that line";
        let (name, words) = line.split_once(':').ok_or(LINES)?;
        let name = name.trim().trim_matches('*').to_lowercase().replace('_', " ");
        let words = words.trim_start_matches('*').trim();
        if words.is_empty() || ["none", "-"].contains(&words) {
            return if name == "item" { Err("say what is to be there afterwards".to_string()) } else { Ok(()) };
        }
        if ["in", "called", "by", "role", "tried by", "question", "model", "is", "measure", "better", "wanted"].contains(&name.as_str()) && !seen.insert(name.clone()) {
            return Err("it stands there already, with other words: write it once".to_string());
        }
        match name.as_str() {
            "item" => {
                seen.retain(|name| ["in", "called"].contains(&name.as_str()));
                return Ok(self.items.push(Item::new(words, &[], "", &[], "")));
            }
            "who" => {
                seen.retain(|name| ["in", "called"].contains(&name.as_str()));
                seen.insert(WHO.to_string());
                return Ok(self.who.push(SubAgent { name: words.to_string(), ..SubAgent::default() }));
            }
            "never" => return Ok(self.never.push(words.to_string())),
            "called" => return Ok(self.called = Some(words.trim_matches(['"', '“', '”', '.']).to_string())),
            "in" => return Ok(self.goes_on_with = Some(words.to_string())),
            "no work" => return numbered(words).map(|(n, why)| self.others.push((n, NoItem::Because(why)))),
            "answer" => return numbered(words).map(|(n, answer)| self.others.push((n, NoItem::Answered(answer)))),
            _ => {}
        }
        if let Some(who) = self.who.last_mut().filter(|_| seen.contains(WHO)) {
            match name.as_str() {
                "is" => who.is = words.to_string(),
                "told" if who.told.is_empty() => who.told = words.to_string(),
                "told" => who.told = format!("{} {words}", who.told),
                "without" => add(&mut who.without, names(words)),
                _ => return Err("under who stand is, told and without; the lines of an item stand under it".to_string()),
            }
            return Ok(());
        }
        let item = self.items.last_mut().ok_or("it stands under an item, and there is none yet")?;
        match name.as_str() {
            "from" => add(&mut item.from, numbers(words)?),
            "by" | "role" => item.role = words.to_string(),
            "tried by" => item.tried_by = Some(words.to_string()),
            "done when" if item.done_when.is_empty() => item.done_when = words.to_string(),
            "done when" => item.done_when = format!("{}; {words}", item.done_when),
            "needs" => add(&mut item.needs, numbers(words)?),
            "files" => add(&mut item.files, names(words)),
            "without" => add(&mut item.without, names(words)),
            "measure" => item.rounds.get_or_insert_default().number = words.to_string(),
            "better" => {
                let is_more_better = match words.to_lowercase().split_whitespace().next() {
                    Some("lower" | "less" | "smaller") => false,
                    Some("higher" | "more" | "larger") => true,
                    _ => return Err("write lower or higher".to_string()),
                };
                item.rounds.get_or_insert_default().is_more_better = is_more_better;
            }
            "wanted" => {
                let number = words.split_whitespace().find_map(|word| word.parse().ok().filter(|number: &f64| number.is_finite())).ok_or("write one number, in the unit of the measure: 500")?;
                item.rounds.get_or_insert_default().wanted = Some(number);
            }
            "question" => item.is_question = words.to_lowercase().starts_with('y'),
            "model" => {
                let (model, why) = words.split_once(',').ok_or("write the model's name, a comma, and why that one")?;
                item.model = Some(Pick { model: model.trim().to_string(), why: why.trim().to_string() });
            }
            "is" | "told" => return Err("it stands under `- who:`, a name you give".to_string()),
            _ => return Err(LINES.to_string()),
        }
        Ok(())
    }
}

fn add<T: PartialEq>(there: &mut Vec<T>, more: Vec<T>) {
    for one in more {
        if !there.contains(&one) {
            there.push(one);
        }
    }
}

/// `3, a greeting`.
fn numbered(words: &str) -> Result<(usize, String), String> {
    let (n, rest) = words.split_once([',', ':']).ok_or("write the sentence's number, a comma, and the words")?;
    let n = numbers(n)?.first().copied().ok_or("write the sentence's number first")?;
    Ok((n, rest.trim().to_string()))
}

/// `1, 2`, `1 and 2`, `1-3`.
fn numbers(words: &str) -> Result<Vec<usize>, String> {
    let mut found = Vec::new();
    for part in words.split([',', ' ', '[', ']', '.']).filter(|part| !part.is_empty() && *part != "and") {
        let refused = || format!("{part} is no number: write 1, 2");
        let (first, last) = part.split_once(['-', '–']).unwrap_or((part, part));
        let (first, last): (usize, usize) = (first.parse().map_err(|_| refused())?, last.parse().map_err(|_| refused())?);
        if last > first + 999 {
            return Err(refused());
        }
        found.extend(first..=last);
    }
    Ok(found)
}

fn names(words: &str) -> Vec<String> {
    words.split(',').map(|name| name.trim().trim_matches('`').to_string()).filter(|name| !name.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::rounds::Rounds;

    #[test]
    fn a_form_is_read_with_all_that_it_says() {
        let text = "- called: Habit tracker.\n- never: send anything\n- in: shop\n- item: The page: it counts\n  - from: 1, 2\n  - by: builder\n  - done when: + adds one: 1, then 2\n  - needs: none\n  - files: `src`, app.js\n- item: Which file\n  - **from:** 3-4 and 6\n  - by: tester\n  - done when: it is named\n  - needs: 1\n  - without: terminal\n  - question: yes\n  - model: far, it reads more\n\n- no work: 5, a greeting\n- answer: 7, it takes an hour, about";
        let form = read(text).unwrap();
        assert_eq!((form.called.as_deref(), form.goes_on_with.as_deref(), form.never), (Some("Habit tracker"), Some("shop"), vec!["send anything".to_string()]));
        let first = Item { files: vec!["src".into(), "app.js".into()], ..Item::new("The page: it counts", &[1, 2], "builder", &[], "+ adds one: 1, then 2") };
        let second = Item { without: vec!["terminal".into()], is_question: true, model: Some(Pick { model: "far".into(), why: "it reads more".into() }), ..Item::new("Which file", &[3, 4, 6], "tester", &[1], "it is named") };
        assert_eq!(form.items, [first, second]);
        assert_eq!(form.others, [(5, NoItem::Because("a greeting".into())), (7, NoItem::Answered("it takes an hour, about".into()))]);
    }

    #[test]
    fn a_number_that_is_to_get_better_is_read_and_another_way_to_say_it_is_refused() {
        let form = read("- item: Faster\n  - from: 1\n  - by: builder\n  - done when: it is\n  - measure: ms for 1000 orders\n  - better: lower\n  - wanted: 500 ms\n- item: More right\n  - by: builder\n  - better: higher is better\n  - measure: of 40 right").unwrap();
        assert_eq!(form.items[0].rounds, Some(Rounds { wanted: Some(500.), ..Rounds::of("ms for 1000 orders") }));
        assert_eq!(form.items[1].rounds, Some(Rounds { is_more_better: true, ..Rounds::of("of 40 right") }));
        for (line, why) in [("better: faster", "write lower or higher"), ("wanted: half", "write one number"), ("wanted: inf", "write one number")] {
            assert!(read(&format!("- item: a\n  - measure: ms\n  - {line}")).unwrap_err().contains(why), "{line}");
        }
        assert!(read("- item: a\n  - by: builder\n  - wanted: 5\n- item: b").unwrap_err().contains("needs `measure`"));
        assert!(read("- item: a\n  - measure: of 40 right").unwrap_err().contains("needs `better: lower`"));
    }

    #[test]
    fn a_sub_agent_has_lines_of_its_own_and_an_item_names_it() {
        let form = read("- item: The form\n  - from: 1\n  - by: builder\n  - tried by: form tester\n  - done when: it is sent\n- who: form tester\n  - is: tester\n  - told: an order is a file.\n  - told: a phone has no tab key\n  - without: `web`\n- item: The page\n  - by: builder").unwrap();
        assert_eq!(form.who, [SubAgent { name: "form tester".into(), is: "tester".into(), told: "an order is a file. a phone has no tab key".into(), without: vec!["web".into()] }]);
        assert_eq!((form.items.len(), form.items[0].tried_by.as_deref(), &form.items[1].tried_by), (2, Some("form tester"), &None));
        let refused = |lines: &str, why: &str| assert!(read(lines).unwrap_err().contains(why), "{lines}");
        refused("- who: a\n  - is: tester\n  - is: builder", "it stands there already");
        refused("- who: a\n  - done when: it is there", "under who stand is, told and without");
        refused("- item: a\n  - told: b", "it stands under `- who:`");
    }

    #[test]
    fn a_form_is_the_same_with_its_name_before_it() {
        let form = "- item: Dark\n  - by: app\n  - done when: it is dark";
        for input in [form.to_string(), format!("form, <<<\n{form}\n>>>"), format!("form=<<<\n{form}\n>>>")] {
            assert_eq!(given(&input), read(form), "{input}");
        }
    }

    #[test]
    fn each_line_that_cannot_be_read_is_named() {
        let why = read("- from: 1\n- item: The page\n  - from: one\n  - depends on: 2\nIt is blue\n- no work: 3").unwrap_err();
        for part in ["`from: 1`: it stands under an item", "`from: one`: one is no number", "`depends on: 2`: a line is one of", "`It is blue`: a line is one of", "`no work: 3`: write the sentence's number"] {
            assert!(why.contains(part), "{part}\n{why}");
        }
    }

    #[test]
    fn a_line_written_twice_adds_to_the_first_or_is_refused_and_nothing_is_lost() {
        let item = |lines: &str| read(&format!("- item: The page\n{lines}"));
        let form = item("- done when: it counts\n- done when: it is loud\n- from: 1\n- from: 2, 1\n- needs: 1\n- needs: 2\n- files: a.py\n- files: b.py\n- without: terminal\n- without: files.edit").unwrap();
        let found = &form.items[0];
        assert_eq!((found.done_when.as_str(), &found.from[..], &found.needs[..]), ("it counts; it is loud", &[1, 2][..], &[1, 2][..]));
        assert_eq!((&found.files[..], &found.without[..]), (&["a.py".to_string(), "b.py".to_string()][..], &["terminal".to_string(), "files.edit".to_string()][..]));
        for twice in ["- by: builder\n- by: tester", "- model: far, x\n- model: near, y", "- question: yes\n- question: no", "- in: shop\n- in: other", "- called: Shop\n- called: Other"] {
            assert!(item(twice).unwrap_err().contains("it stands there already"), "{twice}");
        }
        assert!(item("- by: builder\n- item: Another\n- by: tester").is_ok(), "each item has its own");
    }
}
