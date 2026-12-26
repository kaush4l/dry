//! flow.rs: the kind `flow`: what happens, a line for each step (`person -> page: adds an expense`),
//! drawn as boxes and arrows. One step is marked, and the person can go through them.

use chat::canvas::Part;
use gpui::prelude::FluentBuilder as _;
use gpui::{AnyElement, App, IntoElement as _, ParentElement as _, SharedString, Styled as _, Window, div};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{Disableable as _, Sizable as _, h_flex, v_flex};
use dry_core::ui::{Icon, icon, word};

use super::graph::{self, Card, Drawing, Line};
use super::run::Run;
use crate::chat::ink::Ink;
use crate::components::Typed;
use crate::text::{InStyle as _, sign};

/// More than this is read by nobody.
const MOST_BOXES: usize = 14;
const MOST_STEPS: usize = 24;

#[derive(Debug, Clone, PartialEq)]
struct Step {
    from: String,
    to: String,
    words: String,
}

pub fn check(text: &str) -> Result<(), String> {
    let steps = read(text)?;
    let boxes = names(&steps).len();
    if steps.len() > MOST_STEPS || boxes > MOST_BOXES {
        return Err(format!("{boxes} boxes and {} arrows are too many to read: at most {MOST_BOXES} and {MOST_STEPS}. Show the main way through, or two flows", steps.len()));
    }
    Ok(())
}

/// A step by its number, or which there are.
pub fn step(text: &str, step: &str) -> Result<String, String> {
    let steps = read(text)?;
    let number = step.trim_start_matches("step").trim().parse::<usize>().ok().filter(|number| (1..=steps.len()).contains(number));
    number.map(|number| number.to_string()).ok_or_else(|| format!("{step}: give a step by its number, 1 to {}", steps.len()))
}

fn read(text: &str) -> Result<Vec<Step>, String> {
    let mut steps: Vec<Step> = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim().trim_start_matches("- ").trim();
        if line.is_empty() || line.starts_with("```") {
            continue;
        }
        let wrong = || format!("line {}: `{line}`: write a step as `person -> page: adds an expense`", number + 1);
        let line = line.replace("-->", "->").replace(['→', '⟶'], "->");
        // The words are after the last arrow's first colon: a name may not have one.
        let (way, words) = line.rfind("->").and_then(|at| line[at..].find(':').map(|colon| (line[..at + colon].to_string(), line[at + colon + 1..].trim().to_string()))).unwrap_or((line.clone(), String::new()));
        let boxes: Vec<&str> = way.split("->").map(|name| name.trim().trim_matches(['[', ']', '(', ')', '"']).trim()).collect();
        if boxes.len() < 2 || boxes.iter().any(|name| name.is_empty() || name.len() > 60) {
            return Err(wrong());
        }
        // `a -> b -> c: words`: the words are the last arrow's.
        let last = boxes.len() - 2;
        steps.extend(boxes.windows(2).enumerate().map(|(at, pair)| Step { from: pair[0].into(), to: pair[1].into(), words: if at == last { words.clone() } else { String::new() } }));
    }
    if steps.is_empty() { Err("no steps: write each on a line of its own, `person -> page: adds an expense`".to_string()) } else { Ok(steps) }
}

/// Every box, in the order it is first named.
fn names(steps: &[Step]) -> Vec<&str> {
    let mut names: Vec<&str> = Vec::new();
    for name in steps.iter().flat_map(|step| [step.from.as_str(), step.to.as_str()]) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

pub fn draw(id: &str, part: &Part, _: &Run, kept: &mut Typed, ink: &Ink, window: &mut Window, cx: &mut App) -> AnyElement {
    let steps = read(&part.text).unwrap_or_default();
    let now = super::walked(id, part, kept, cx);
    let at = now.read(cx).parse::<usize>().ok().filter(|at| (1..=steps.len()).contains(at));
    let names = names(&steps);
    let place = |name: &str| names.iter().position(|one| *one == name).unwrap_or_default();
    let mut cards: Vec<Card> = names.iter().map(|name| Card { title: name.to_string(), ..Card::default() }).collect();
    let mut lines = Vec::new();
    for (number, step) in steps.iter().enumerate() {
        // One that stays where it is is a line in its box.
        if step.from == step.to {
            cards[place(&step.from)].lines.push((format!("{}", number + 1), step.words.clone()));
            continue;
        }
        lines.push(Line { from: place(&step.from), to: place(&step.to), words: step.words.clone(), number: Some(number + 1) });
    }
    let drawing = Drawing { cards, lines, marked: at };
    let go = |name: &'static str, icon: Icon, to: Option<usize>, says| {
        let now = now.clone();
        Button::new(SharedString::from(format!("{id}, {name}"))).icon(sign(icon)).accessibility_label(ink.say.say(says)).small().ghost().disabled(to.is_none()).on_click(move |_, window, cx| {
            now.update(cx, |now, _| *now = to.map(|to| to.to_string()).unwrap_or_default());
            window.refresh();
        })
    };
    let next = at.map_or(Some(1), |at| (at < steps.len()).then_some(at + 1));
    let told = match at {
        Some(at) => {
            let step = &steps[at - 1];
            let words = if step.words.is_empty() { String::new() } else { format!(": {}", step.words) };
            ink.say.fill(word::CANVAS_STEP, &[("at", &at.to_string()), ("all", &steps.len().to_string()), ("what", &format!("{} → {}{words}", step.from, step.to))])
        }
        None => ink.say.fill(word::CANVAS_STEPS, &[("all", &steps.len().to_string())]),
    };
    let told = div().flex_1().min_w_0().in_style(&ink.small).when(at.is_none(), |told| told.text_color(ink.soft)).child(told);
    let walk = h_flex().w_full().gap(ink.gap[0]).child(go("back", icon::STEP_BACK, at.and_then(|at| (at > 1).then(|| at - 1)), word::CANVAS_BACK)).child(go("on", icon::STEP_ON, next, word::CANVAS_ON)).child(told);
    v_flex().w_full().min_w_0().gap(ink.gap[1]).child(graph::draw(id, &drawing, kept, ink, window, cx)).child(walk).into_any_element()
}

/// The step shown, in words, for a remark on it.
pub fn at(text: &str, step: &str) -> Option<String> {
    let steps = read(text).ok()?;
    let step = steps.get(step.parse::<usize>().ok()?.checked_sub(1)?).map(|one| (step, one))?;
    Some(format!("step {} ({} -> {}: {})", step.0, step.1.from, step.1.to, step.1.words))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_family = "wasm")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    #[test]
    fn a_step_is_two_boxes_and_what_happens_between_them() {
        let steps = read("person -> page: adds an expense: 4 €\n- page --> [server]\n\nserver → store -> page: shows it").unwrap();
        let of = |from: &str, to: &str, words: &str| Step { from: from.into(), to: to.into(), words: words.into() };
        assert_eq!(steps, [of("person", "page", "adds an expense: 4 €"), of("page", "server", ""), of("server", "store", ""), of("store", "page", "shows it")]);
        assert_eq!(names(&steps), ["person", "page", "server", "store"]);
        assert_eq!(read("the page saves it").unwrap_err(), "line 1: `the page saves it`: write a step as `person -> page: adds an expense`");
        assert!(read("a -> ").is_err() && read(" \n").is_err());
        assert!(check(&(0..20).map(|n| format!("a{n} -> b{n}\n")).collect::<String>()).unwrap_err().contains("too many"));
    }

    #[test]
    fn a_step_is_marked_by_its_number() {
        assert_eq!(step("a -> b\nb -> c", "step 2").unwrap(), "2");
        assert_eq!(step("a -> b\nb -> c", "3").unwrap_err(), "3: give a step by its number, 1 to 2");
        assert_eq!(at("a -> b: asks", "1").unwrap(), "step 1 (a -> b: asks)");
    }
}
