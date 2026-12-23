//! plan.rs: an agent's work beside its messages: its phases, and the checklist of the one it is in.

use chat::{Plan, Standing, Step};
use dry_core::ui::{Language, word};
use gpui::prelude::FluentBuilder;
use gpui::{AnyElement, Div, FontWeight, IntoElement, ParentElement, Styled, div};
use gpui_component::{IconName, h_flex, v_flex};

use super::ink::Ink;

/// What is told of one phase: the current one has its checklist, one that is done says what was done.
#[derive(Debug, PartialEq)]
pub struct Told<'a> {
    pub name: &'a str,
    pub about: &'a str,
    pub standing: Standing,
    pub items: &'a [(String, bool)],
}

pub fn told(step: &Step) -> Told<'_> {
    let done = step.standing == Standing::Done;
    let about = step.summary.as_deref().filter(|_| done).unwrap_or(&step.description);
    let items: &[(String, bool)] = if step.standing == Standing::Now { &step.items } else { &[] };
    Told { name: &step.name, about, standing: step.standing, items }
}

/// Where the work is, in a line: `build: 2 of 5 done`. None before it begins, and without phases.
pub fn at(plan: &Plan, say: &Language) -> Option<String> {
    if let Some(now) = plan.steps.iter().find(|step| step.standing == Standing::Now) {
        let done = now.items.iter().filter(|(_, done)| *done).count();
        return Some(say.fill(word::CHAT_PHASE_AT, &[("name", &now.name), ("done", &done.to_string()), ("all", &now.items.len().to_string())]));
    }
    let all_done = !plan.steps.is_empty() && plan.steps.iter().all(|step| step.standing == Standing::Done);
    all_done.then(|| say.say(word::CHAT_ALL_DONE).to_string())
}

/// The phases, one under the next.
pub fn phases(plan: &Plan, ink: &Ink) -> AnyElement {
    let drawn = plan.steps.iter().map(|step| phase(&told(step), ink));
    v_flex().flex_shrink_0().w_full().gap(ink.gap[1]).child(ink.heading(ink.say.say(word::CHAT_PHASES))).children(drawn).into_any_element()
}

fn phase(told: &Told, ink: &Ink) -> Div {
    let is_ahead = told.standing == Standing::Ahead;
    let words = v_flex()
        .flex_1()
        .min_w_0()
        .gap(ink.gap[0])
        .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).when(is_ahead, |name| name.text_color(ink.soft)).child(told.name.to_string()))
        .child(ink.note(told.about.to_string()))
        .children(told.items.iter().map(|(item, is_done)| self::item(item, *is_done, ink)));
    h_flex().w_full().items_start().gap(ink.gap[1]).child(mark(told.standing, ink)).child(words)
}

/// One item of a checklist, ticked or not.
pub fn item(words: &str, is_done: bool, ink: &Ink) -> Div {
    let tick = if is_done { ink.icon(IconName::Check, ink.done) } else { ink.icon(IconName::Square, ink.soft) };
    let words = div().flex_1().min_w_0().when(is_done, |words| words.text_color(ink.soft)).child(words.to_string());
    h_flex().w_full().items_start().gap(ink.gap[0]).text_sm().child(ink.level().child(tick)).child(words)
}

/// Where a phase stands: a tick, a full dot, or an empty ring.
fn mark(standing: Standing, ink: &Ink) -> Div {
    let place = ink.level();
    let dot = || div().size_2p5().rounded_full();
    match standing {
        Standing::Done => place.child(ink.icon(IconName::Check, ink.done)),
        Standing::Now => place.child(dot().bg(ink.accent)),
        Standing::Ahead => place.child(dot().border_1().border_color(ink.soft)),
    }
}

/// A file's size as a person reads it.
pub fn size(bytes: u64) -> String {
    match bytes {
        0..1_000 => format!("{bytes} B"),
        1_000..1_000_000 => format!("{:.1} kB", bytes as f64 / 1_000.),
        _ => format!("{:.1} MB", bytes as f64 / 1_000_000.),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(name: &str, standing: Standing, summary: Option<&str>) -> Step {
        let items = vec![("Write store.py".to_string(), true), ("Write app.py".to_string(), false)];
        Step { name: name.into(), description: format!("What {name} is for."), standing, items, summary: summary.map(str::to_string) }
    }

    #[test]
    fn the_phase_it_is_in_shows_its_checklist_and_one_that_is_done_says_what_was_done() {
        let plan = Plan { steps: vec![step("plan", Standing::Done, Some("Two files.")), step("build", Standing::Now, None), step("check", Standing::Ahead, None)], ..Plan::default() };
        let shown: Vec<Told> = plan.steps.iter().map(told).collect();
        assert_eq!((shown[0].about, shown[0].items.len()), ("Two files.", 0));
        assert_eq!((shown[1].about, shown[1].items), ("What build is for.", &plan.steps[1].items[..]));
        assert_eq!((shown[2].about, shown[2].items.len()), ("What check is for.", 0));
        let english = &dry_core::ui::LANGUAGES[0];
        assert_eq!(at(&plan, english).unwrap(), "build: 1 of 2 done");
        assert_eq!(at(&Plan { steps: vec![step("plan", Standing::Done, None)], ..Plan::default() }, english).unwrap(), "Every phase is done");
        assert_eq!(at(&Plan::default(), english), None);
    }

    #[test]
    fn a_size_is_read_at_a_glance() {
        assert_eq!([size(812), size(4_210), size(2_500_000)], ["812 B", "4.2 kB", "2.5 MB"]);
    }
}
