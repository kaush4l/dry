//! swap.rs: another model thinks from now on. The chat's next request and each quest at work go on with it; where
//! that is not what the person may have in mind, they are asked once, before anything changes. A run of an engine
//! keeps the model it began with, and the page Models says so, with the press that moves it.
//!
//! ```text
//!   pick ──► no quest at work, or nothing to ask about ──────────────────────► it thinks now. Back to …
//!       └──► quests at work, and the new one is elsewhere, holds much less,
//!            or cannot be asked now ──► asked ──► with it, or they keep the old one (models/kept-for.json)
//! ```

use std::collections::BTreeMap;
use std::sync::Arc;

use chat::{Choices, Settings};
use dry_core::models::Role;
use dry_core::ui::{Language, Word, word};
use engine::inference::length;
use gpui::{AnyElement, App, Global, InteractiveElement as _, IntoElement as _, ParentElement as _, StatefulInteractiveElement as _, Styled as _};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{Sizable as _, h_flex};
use serde_json::json;

use super::{called, current, file, keys, think};
use crate::chat::ink::{self, Ink};
use crate::store::Store;

/// Which quests keep which model, until they end.
const KEPT_FOR: &str = "models/kept-for.json";

/// Why the person is asked before the quests at work go on with another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Concern {
    /// The one before was on this computer, and this one is not.
    Elsewhere,
    /// It holds less than half of what the one before does.
    Smaller,
    /// Its key is not at hand.
    NotNow,
}

/// What a swap came to, or waits for.
#[derive(Clone, Debug, PartialEq)]
enum Swap {
    Asks { to: String, concern: Concern, quests: Vec<String> },
    Done { from: Option<String>, to: String },
}

/// The last one, for whoever shows it.
#[derive(Default)]
pub struct LastSwap(Option<Swap>);
impl Global for LastSwap {}

/// What there is to ask about, when quests are at work.
fn concern(from: &Settings, to: &Settings) -> Option<Concern> {
    if !to.is_connected() {
        return Some(Concern::NotNow);
    }
    if from.stays_here() && !to.stays_here() {
        return Some(Concern::Elsewhere);
    }
    (to.told().length().tokens * 2 < from.told().length().tokens).then_some(Concern::Smaller)
}

/// The person picked this one to think.
pub fn to(id: &str, cx: &mut App) {
    let now = current(cx);
    if now.picks.think.as_deref() == Some(id) {
        return;
    }
    // A program is not begun before the person has seen its line.
    if now.wants_yes(id) {
        return super::add::open(Some(id), cx);
    }
    keys::read_for(&now, &[id.to_string()], cx);
    let quests = crate::quests::at_work();
    let new = think::of(id, &now, cx).unwrap_or_default();
    match concern(&think::in_force(cx), &new).filter(|_| !quests.is_empty()) {
        Some(concern) => cx.set_global(LastSwap(Some(Swap::Asks { to: id.to_string(), concern, quests }))),
        None => go(id, false, cx),
    }
}

/// It thinks from now on; the quests at work go on with the one before when they are to keep it.
pub fn go(id: &str, is_kept: bool, cx: &mut App) {
    let before = Some(current(cx).picked(Role::Think).id.clone()).filter(|id| !id.is_empty());
    let quests = crate::quests::at_work();
    let kept = crate::with_store(cx, |store| keep_for(store, &quests, before.as_deref().filter(|_| is_kept)));
    if let Err(problem) = kept.and_then(|kept| kept) {
        crate::report(&format!("which model the quests keep was not kept: {problem}"));
    }
    match ink::try_keep("change_model", json!({ "model": id }), cx) {
        Ok(()) => cx.set_global(LastSwap(Some(Swap::Done { from: before, to: id.to_string() }))),
        Err(problem) => {
            cx.set_global(LastSwap(None));
            super::page::tell(problem, cx);
        }
    }
    ask_what_it_holds(id, cx);
}

/// What is said of the last swap is said no longer: the person went on.
pub fn is_past(cx: &mut App) {
    if cx.try_global::<LastSwap>().is_some_and(|last| matches!(last.0, Some(Swap::Done { .. }))) {
        cx.set_global(LastSwap(None));
    }
}

/// Its server may have been started with another length since: its list is asked again, off the page.
fn ask_what_it_holds(id: &str, cx: &mut App) {
    let Some(settings) = think::of(id, &current(cx), cx).filter(|settings| settings.is_connected() && settings.program.is_none()) else { return };
    if cfg!(test) {
        return;
    }
    let id = id.to_string();
    ink::work_beside(
        cx,
        {
            let settings = settings.clone();
            move || async move { chat::models(&settings).await }
        },
        move |listed, cx| {
            let holds = listed.unwrap_or_default().into_iter().find(|one| one.name == settings.model).and_then(|one| one.holds);
            let Some(holds) = holds else { return };
            length::forget(&settings.base, &settings.model);
            let kept = crate::with_store(cx, |store| file::keep_says(store, &id, holds)).and_then(|kept| kept);
            if kept == Ok(true)
                && let Err(problem) = crate::reload(cx)
            {
                crate::report(&format!("state not read again: {problem}"));
            }
        },
    );
}

// ── Quests that keep the one before ──────────────────────────────────────

fn kept_for(store: &dyn Store) -> BTreeMap<String, String> {
    store.read_bytes(KEPT_FOR).ok().flatten().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

/// These quests keep `model` from now on; none: whichever thinks. One that keeps an older one keeps that.
fn keep_for(store: &dyn Store, quests: &[String], model: Option<&str>) -> Result<(), String> {
    let before = kept_for(store);
    let mut kept = before.clone();
    for quest in quests {
        match model {
            Some(model) => drop(kept.entry(quest.clone()).or_insert_with(|| model.to_string())),
            None => drop(kept.remove(quest)),
        }
    }
    write(store, &before, &kept)
}

fn write(store: &dyn Store, before: &BTreeMap<String, String>, kept: &BTreeMap<String, String>) -> Result<(), String> {
    if before == kept {
        return Ok(());
    }
    store.write_bytes(KEPT_FOR, &serde_json::to_vec_pretty(kept).map_err(|problem| problem.to_string())?)
}

/// What each quest that is not done yet asks; what was kept for one that ended is let go of.
pub fn for_quests(unfinished: &[String], choices: &Choices, cx: &App) -> impl Fn(&str) -> Choices + use<> {
    let kept = crate::with_store(cx, |store| {
        let before = kept_for(store);
        let kept = before.iter().filter(|(quest, _)| unfinished.contains(quest)).map(|(quest, model)| (quest.clone(), model.clone())).collect();
        if let Err(problem) = write(store, &before, &kept) {
            crate::report(&problem);
        }
        kept
    });
    let (kept, choices) = (kept.unwrap_or_default(), Arc::new(choices.clone()));
    move |quest| kept.get(quest).map_or_else(|| (*choices).clone(), |model| choices.led_by(model))
}

/// Which quests keep this model.
pub fn who_keeps(store: &dyn Store, model: &str) -> Vec<String> {
    kept_for(store).into_iter().filter(|(_, kept)| kept == model).map(|(quest, _)| quest).collect()
}

// ── Said and asked ───────────────────────────────────────────────────────

/// How many quests go on with whichever thinks: `2 quests at work go on with it too`.
pub fn quests_go_along(say: &Language) -> Option<String> {
    counted(crate::quests::at_work().len(), word::MODELS_ONE_QUEST_GOES_ALONG, word::MODELS_QUESTS_GO_ALONG, say)
}

/// `one`, or `some` with the count; none for nothing.
pub fn counted(count: usize, one: Word, some: Word, say: &Language) -> Option<String> {
    match count {
        0 => None,
        1 => Some(say.say(one).to_string()),
        count => Some(say.fill(some, &[("count", &count.to_string())])),
    }
}

/// The question of a swap, or what the last one came to; none while there was none.
pub fn told(ink: &Ink, cx: &App) -> Option<AnyElement> {
    let swap = cx.try_global::<LastSwap>()?.0.clone()?;
    let now = current(cx);
    let name = |id: &str| now.model(id).map_or(id.to_string(), |model| called(model, ink.say));
    let button = |id: &'static str, says: Word| Button::new(id).debug_selector(move || id.into()).small().label(ink.say.say(says));
    Some(match swap {
        Swap::Done { from, to } => {
            let line = ink.note(ink.say.fill(word::MODELS_THINKS_NOW, &[("model", &name(&to))])).flex_1().min_w_0();
            // (One that was taken away cannot be gone back to.)
            let back = from.filter(|from| now.model(from).is_ok()).map(|from| {
                let says = ink.say.fill(word::MODELS_BACK_TO, &[("model", &name(&from))]);
                Button::new("swap-back").debug_selector(|| "swap-back".into()).small().ghost().label(says).on_click(move |_, _, cx| self::to(&from, cx))
            });
            h_flex().id("swapped").role(gpui::Role::Status).w_full().flex_wrap().gap(ink.gap[1]).child(line).children(back).into_any_element()
        }
        Swap::Asks { to, concern, quests } => {
            let why = match concern {
                Concern::Elsewhere => word::MODELS_SWAP_ELSEWHERE,
                Concern::Smaller => word::MODELS_SWAP_SMALLER,
                Concern::NotNow => word::MODELS_SWAP_NOT_NOW,
            };
            let count = counted(quests.len(), word::MODELS_ONE_QUEST_AT_WORK, word::MODELS_QUESTS_AT_WORK, ink.say).unwrap_or_default();
            let words = format!("{count} {}", ink.say.fill(why, &[("model", &name(&to))]));
            let (all, new, before) = (to.clone(), to, think::in_force(cx));
            let with_it = button("swap-all", word::MODELS_SWAP_ALL).primary().on_click(move |_, _, cx| go(&all, false, cx));
            let keep = button("swap-keep", word::MODELS_SWAP_KEEP).on_click(move |_, _, cx| go(&new, true, cx));
            let no = button("swap-no", word::MODELS_NO).ghost().on_click(|_, _, cx| cx.set_global(LastSwap(None)));
            // (With no model before there is none to keep.)
            let keep = Some(keep).filter(|_| before.is_connected());
            ink.panel().id("swap-asks").role(gpui::Role::Alert).child(ink.note(words).text_color(ink.ink)).child(h_flex().flex_wrap().gap(ink.gap[0]).child(with_it).children(keep).child(no)).into_any_element()
        }
    })
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use engine::inference::key::Key;

    use super::*;
    use crate::store::Database;

    #[test]
    fn the_person_is_asked_only_where_the_work_would_go_elsewhere_or_not_go_on() {
        let at = |base: &str, holds: usize| Settings { base: base.into(), model: "m".into(), holds: Some(holds), ..Settings::default() };
        let (here, there) = (at("http://127.0.0.1:1/v1", 65_536), at("https://models.example/v1", 65_536));
        assert_eq!(concern(&here, &there), Some(Concern::Elsewhere));
        assert_eq!(concern(&there, &here), None);
        assert_eq!(concern(&here, &at("http://127.0.0.1:2/v1", 32_768)), None, "half is enough");
        assert_eq!(concern(&here, &at("http://127.0.0.1:2/v1", 8_192)), Some(Concern::Smaller));
        let locked = Settings { needs_key: true, ..there.clone() };
        assert_eq!(concern(&there, &locked), Some(Concern::NotNow));
        assert_eq!(concern(&there, &Settings { key: Key::of("dummy-key-1").unwrap(), ..locked }), None);
    }

    #[test]
    fn quests_at_work_keep_their_model_and_the_first_they_kept() {
        let store = Database::in_memory();
        let quests = |names: &[&str]| names.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        keep_for(&store, &quests(&["boat", "tent"]), Some("large-1")).unwrap();
        keep_for(&store, &quests(&["boat"]), Some("large-2")).unwrap();
        assert_eq!(who_keeps(&store, "large-1"), ["boat", "tent"]);
        keep_for(&store, &quests(&["boat", "tent"]), None).unwrap();
        assert!(who_keeps(&store, "large-1").is_empty());
    }
}
