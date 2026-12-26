//! chip.rs: who thinks here, on the page where it is asked, and another in two presses. For an agent that has a
//! model of its own it says so, and changes only that one's.

use dry_core::models::{Model, Role};
use dry_core::ui::word;
use engine::inference::address::is_here;
use gpui::{AnyElement, App, IntoElement as _, InteractiveElement as _, SharedString};
use gpui_component::Sizable as _;
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use serde_json::json;

use super::{Current, called, current, keys, swap, think};
use crate::chat::ink::{self, Changed, Ink};
use crate::running::Answers;

/// The page all models are on.
pub const PAGE: &str = "models";

/// The element `model-chip`: of the app's own model.
pub fn draw(cx: &App) -> AnyElement {
    of(None, &Ink::of(cx), cx)
}

/// Whether the app's own model would answer, with its short name. Its key is read, once, where it is kept and not at hand.
pub fn answers<R>(cx: &mut App, says: impl FnOnce(Answers, &mut App) -> R) -> R {
    let now = cx.try_global::<super::CurrentModels>().map(|now| now.0.borrow().clone()).unwrap_or_default();
    let Some(id) = now.picks.think.as_deref().filter(|_| think::is_set(&now)) else { return says(Answers::Nobody, cx) };
    if now.wants_yes(id) {
        return says(Answers::WantsYes(id), cx);
    }
    if super::add::lacks_its_key(&now, id, cx) {
        keys::read_for(&now, &[], cx);
        return says(Answers::LacksItsKey(id), cx);
    }
    says(Answers::Ready(id), cx)
}

/// The chip, for this agent where one is named.
pub fn of(agent: Option<&str>, ink: &Ink, cx: &App) -> AnyElement {
    let now = current(cx);
    let pin = agent.and_then(pin_of);
    let shown = pin.clone().or_else(|| now.picks.think.clone());
    let name = |id: &str| now.model(id).map_or(id.to_string(), |model| called(model, ink.say));
    let label = match (&pin, &shown) {
        (Some(pin), _) => format!("{}: {}", agent.unwrap_or_default(), name(pin)),
        (None, Some(id)) if now.model(id).is_err() => ink.say.fill(word::MODELS_CHIP_GONE, &[("model", id)]),
        (None, Some(id)) => name(id),
        (None, None) => ink.say.say(word::MODELS_NONE).to_string(),
    };
    // (A program's yes is given for the app: one agent is not set to a program that has none.)
    let rows: Vec<(String, String, String)> = thinking(&now).filter(|model| pin.is_none() || !now.wants_yes(&model.id)).map(|model| (model.id.clone(), called(model, ink.say), where_it_is(&now, model, ink, cx))).collect();
    let head = match &pin {
        Some(_) => ink.say.fill(word::MODELS_ONLY_FOR, &[("agent", agent.unwrap_or_default())]),
        None => ink.say.say(word::MODELS_FOR_ALL).to_string(),
    };
    let along = swap::quests_go_along(ink.say).filter(|_| pin.is_none());
    let pinned = pin.is_some().then(|| agent.unwrap_or_default().to_string());
    let (apps, add, all) = (ink.say.say(word::MODELS_THE_APPS_AGAIN), ink.say.say(word::MODELS_ADD), ink.say.say(word::MODELS_ALL));
    let says = ink.say.fill(word::MODELS_CHIP, &[("model", &label)]);
    Button::new("model-chip")
        .debug_selector(|| "model-chip".into())
        .small()
        .ghost()
        .label(short(&label))
        .accessibility_label(says)
        .dropdown_caret(true)
        .dropdown_menu(move |menu, _, _| {
            let mut menu = menu.scrollable(true).item(PopupMenuItem::label(head.clone()));
            for (id, name, place) in &rows {
                let (id, agent, is_picked) = (id.clone(), pinned.clone(), shown.as_ref() == Some(id));
                let words = format!("{name}  {place}");
                menu = menu.item(PopupMenuItem::new(words).checked(is_picked).on_click(move |_, _, cx| match &agent {
                    Some(agent) => pin_to(agent, &id, cx),
                    None => swap::to(&id, cx),
                }));
            }
            if let Some(agent) = pinned.clone() {
                menu = menu.item(PopupMenuItem::new(apps).on_click(move |_, _, cx| pin_to(&agent, "", cx)));
            }
            menu = along.iter().fold(menu, |menu, along| menu.item(PopupMenuItem::label(along.clone())));
            let add = PopupMenuItem::new(add).on_click(|_, _, cx| super::add::open(None, cx));
            menu.separator().item(add).item(PopupMenuItem::new(all).on_click(|_, _, cx| ink::pick(json!({ "page": PAGE }), cx)))
        })
        .into_any_element()
}

/// The model this agent is set to, where it has one of its own.
pub fn pin_of(agent: &str) -> Option<String> {
    chat::agents::agent(&ink::files(), agent).ok()?.model
}

/// So much of a name that the chip fits beside the rest on a phone; the menu has all of it.
fn short(name: &str) -> SharedString {
    const MOST: usize = 22;
    match name.chars().count() > MOST {
        true => format!("{}…", name.chars().take(MOST - 1).collect::<String>()).into(),
        false => name.to_string().into(),
    }
}

fn thinking(now: &Current) -> impl Iterator<Item = &Model> {
    // The one in use first.
    let of = |is_first: bool| now.models.iter().filter(|model| model.roles.contains(&Role::Think)).filter(move |model| now.endpoint(&model.id).is_some_and(|endpoint| think::why_not(endpoint).is_none()) && (model.id == now.picked(Role::Think).id) == is_first);
    of(true).chain(of(false))
}

/// Where it answers, or what it lacks: `on this computer`, `at models.example.com`, `its key is needed`.
pub fn where_it_is(now: &Current, model: &Model, ink: &Ink, cx: &App) -> String {
    let Some(endpoint) = now.endpoint(&model.id) else { return String::new() };
    if endpoint.asks_key && !keys::held(&endpoint.address, cx).is_set() {
        return ink.say.say(word::MODELS_WANTS_KEY).to_string();
    }
    if now.wants_yes(&model.id) {
        return ink.say.say(word::MODELS_WANTS_YES).to_string();
    }
    if endpoint.program.as_ref().is_some_and(|program| !program.stays_here) {
        return ink.say.say(word::MODELS_BY_PROGRAM).to_string();
    }
    // (Its address is the one this page came from; what answers is that computer.)
    if super::paired::is_there(&endpoint.address)
        && let Some((computer, _)) = super::paired::computer(cx)
    {
        return ink.say.fill(word::MODELS_AT, &[("server", &computer)]);
    }
    if endpoint.program.is_some() || endpoint.command.is_some() || is_here(&endpoint.address) {
        return ink.say.say(if cfg!(target_os = "ios") { word::MODELS_ON_THIS_DEVICE } else { word::MODELS_HERE }).to_string();
    }
    ink.say.fill(word::MODELS_AT, &[("server", dry_core::models::host(&endpoint.address).unwrap_or(&endpoint.address))])
}

/// This agent alone is asked with this one from now on; with the app's, for no name.
fn pin_to(agent: &str, id: &str, cx: &mut App) {
    if !id.is_empty() {
        keys::read_for(&current(cx), &[id.to_string()], cx);
    }
    match chat::agents::set(&ink::files(), agent, "model", id) {
        Ok(()) => cx.set_global(Changed),
        Err(problem) => crate::report(&format!("{agent}: its model was not set: {problem}")),
    }
}
