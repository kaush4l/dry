//! mockup.rs: the kind `mockup`: the app that is to be, drawn with a reply's elements. Each screen is
//! `## name` and its elements; a button with `shows: name` goes to that screen, with nobody asked,
//! so the person walks through the app before it is written.

use std::rc::Rc;

use chat::canvas::Part;
use dry_core::ui::reply::{GOES, Reply};
use dry_core::ui::{measure, word};
use gpui::prelude::FluentBuilder as _;
use gpui::{AnyElement, App, AppContext as _, Entity, IntoElement as _, ParentElement as _, SharedString, Styled as _, Window, div};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{Selectable as _, Sizable as _, h_flex, v_flex};

use super::run::Run;
use crate::chat::ink::Ink;
use crate::components::Typed;
use crate::elements::measured_px;
use crate::genui;

#[derive(Clone)]
struct Screen {
    name: String,
    text: String,
    reply: Reply,
}

pub fn check(text: &str) -> Result<(), String> {
    read(text).map(|_| ())
}

/// The screen a mockup opens at, or which there are.
pub fn step(text: &str, step: &str) -> Result<String, String> {
    let screens = read(text)?;
    screens.iter().find(|screen| screen.name == step).map(|screen| screen.name.clone()).ok_or_else(|| format!("{step}: no screen by that name (there are: {})", names(&screens)))
}

fn names(screens: &[Screen]) -> String {
    screens.iter().map(|screen| screen.name.as_str()).collect::<Vec<_>>().join(", ")
}

/// The screen the person sees: the one they walked to, or the first when that is there no more. None
/// where there is but one, without a name.
pub fn at(text: &str, walked: &str) -> Option<String> {
    let names = || text.lines().filter_map(|line| line.strip_prefix("## ")).map(str::trim);
    let shown = names().find(|name| *name == walked).or(names().next())?;
    Some(format!("the screen {shown}"))
}

fn read(text: &str) -> Result<Vec<Screen>, String> {
    let mut texts: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("## ") {
            texts.push((name.trim().to_string(), String::new()));
        } else if let Some((_, text)) = texts.last_mut() {
            *text += &format!("{line}\n");
        } else if !line.trim().is_empty() {
            texts.push(("screen".to_string(), format!("{line}\n")));
        }
    }
    let read = |(name, text): (String, String)| {
        // Its problems say `say`, which is how `shows` is read.
        let told = |problem: &String| problem.replace("the reply", &format!("the screen {name}")).replace("`say`", "`shows`");
        let reply = Reply::screen(&text).map_err(|problems| problems.iter().map(told).collect::<Vec<_>>().join(" "))?;
        if let Some(call) = reply.calls().first() {
            return Err(format!("the screen {name}: a button calls {}; in a mockup nothing is done yet. `shows: name` goes to another screen", call.tool));
        }
        Ok(Screen { name, text, reply })
    };
    let screens = texts.into_iter().map(read).collect::<Result<Vec<Screen>, String>>()?;
    if screens.is_empty() {
        return Err("no screens: write `## list`, then its elements, `- button: Add` and in it `- shows: add`".to_string());
    }
    for screen in &screens {
        if screens.iter().filter(|other| other.name == screen.name).count() > 1 {
            return Err(format!("two screens are called {}", screen.name));
        }
        if let Some(gone) = screen.reply.goes_to().into_iter().find(|to| !screens.iter().any(|screen| screen.name == *to)) {
            return Err(format!("the screen {}: a button shows {gone}, and there is no such screen (there are: {})", screen.name, names(&screens)));
        }
    }
    Ok(screens)
}

/// What the mockup was read from, and its screens: read again only when its text is another.
type Screens = Entity<Rc<Vec<Screen>>>;

pub fn draw(id: &str, part: &Part, _: &Run, kept: &mut Typed, ink: &Ink, window: &mut Window, cx: &mut App) -> AnyElement {
    let key = format!("{id}, its screens");
    let before = kept.find::<Rc<Vec<Screen>>>(&key).map(|screens| screens.read(cx).clone());
    let screens: Screens = kept.get_or_make_from(&key, &part.text, || cx.new(|_| Rc::new(read(&part.text).unwrap_or_default())));
    let screens = screens.read(cx).clone();
    let of = |name: &str| format!("{id}/{name}");
    // What was typed in a screen that is another now is not kept for what stands in its place.
    for old in before.iter().filter(|before| !Rc::ptr_eq(before, &screens)).flat_map(|before| before.iter()) {
        if screens.iter().all(|screen| screen.name != old.name || screen.text != old.text) {
            kept.forget_inside(&of(&old.name));
        }
    }
    let now = super::walked(id, part, kept, cx);
    let Some(screen) = screens.iter().find(|screen| screen.name == *now.read(cx)).or(screens.first()) else { return div().into_any_element() };
    let pressed: Entity<String> = kept.get_or_make_from(&format!("{id}, pressed"), &screen.name, || cx.new(|_| String::new()));
    let tab = |other: &Screen| {
        let (now, name) = (now.clone(), other.name.clone());
        let press = Button::new(SharedString::from(format!("{id}, to {name}"))).label(name.clone()).xsmall().on_click(move |_, window, cx| {
            now.update(cx, |now, _| *now = name.clone());
            window.refresh();
        });
        if other.name == screen.name { press.ghost().selected(true) } else { press.ghost() }
    };
    let on_say: genui::OnSay = Rc::new({
        let (now, pressed) = (now.clone(), pressed.clone());
        move |words, window, cx| {
            match words.strip_prefix(GOES) {
                Some(screen) => now.update(cx, |now, _| *now = screen.to_string()),
                None => pressed.update(cx, |pressed, _| *pressed = words),
            }
            window.refresh();
        }
    });
    let nowhere = Some(pressed.read(cx).clone()).filter(|words| !words.is_empty()).map(|words| ink.note(ink.say.fill(word::CANVAS_NOWHERE, &[("button", &words)])));
    let elements = genui::draw(&of(&screen.name), &screen.reply, kept, on_say, window, cx);
    let bar = h_flex().w_full().flex_wrap().gap(ink.gap[0]).px(ink.inset[0]).py(ink.inset[0]).border_b_1().border_color(ink.line).bg(ink.panel).children(screens.iter().map(tab));
    let frame = v_flex()
        .w_full()
        .max_w(measured_px(measure::CHAT_MOCKUP, cx))
        .rounded(ink.round)
        .border_1()
        .border_color(ink.line)
        .bg(ink.surface)
        .overflow_hidden()
        .when(screens.len() > 1, |frame| frame.child(bar))
        .child(v_flex().w_full().p(ink.inset[1]).gap(ink.gap[1]).child(elements));
    v_flex().w_full().items_center().gap(ink.gap[0]).child(frame).children(nowhere).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_family = "wasm")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    #[test]
    fn a_mockup_is_named_screens_whose_buttons_go_to_each_other() {
        let screens = read("## list\n- card: Water\n  - label: 4 days\n- button: Add\n  - shows: add\n\n## add\n- input: Name\n- button: Save\n  - shows: list\n- button.quiet: Help").unwrap();
        assert_eq!((names(&screens), screens[0].reply.goes_to(), screens[1].reply.goes_to()), ("list, add".to_string(), vec!["add"], vec!["list"]));
        assert_eq!(names(&read("- label: One").unwrap()), "screen");
        let text = "## list\n- label: One\n## add\n- label: Two";
        assert_eq!((step(text, "add").unwrap().as_str(), step(text, "pay").unwrap_err().as_str()), ("add", "pay: no screen by that name (there are: list, add)"));
    }

    #[test]
    fn a_remark_names_the_screen_that_is_drawn() {
        let text = "## list\n- label: One\n## new-expense\n- label: Two";
        assert_eq!(at(text, "new-expense").unwrap(), "the screen new-expense");
        // `add` was renamed while they stood on it, and nothing was walked yet: the first is drawn.
        assert_eq!((at(text, "add"), at(text, "")), (Some("the screen list".into()), Some("the screen list".into())));
        assert_eq!(at("- label: One", ""), None);
    }

    #[test]
    fn a_mistake_names_its_screen() {
        let wrong = |text: &str| read(text).err().unwrap();
        assert_eq!(wrong("## list\n- button: Add\n  - shows: add"), "the screen list: a button shows add, and there is no such screen (there are: list)");
        assert!(wrong("## list\n- graph: One\n  - label: x").starts_with("the screen list, line 1: `graph`: not an element"));
        assert!(wrong("## list\n- button: Go\n  - call: set-preferences\n    - page: home").contains("in a mockup nothing is done yet"));
        assert!(wrong("## a\n- label: x\n## a\n- label: y").contains("two screens are called a"));
    }
}
