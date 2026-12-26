//! pick.rs: where the person picks a wallpaper (`ui/elements/wallpaper.md`): a small one of each
//! the app draws, a picture of their own, or none. A pick is a call of `set_wallpaper`.

use std::sync::Arc;

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use dry_core::ui::{Call, Given, measure};
use dry_core::id;
use gpui::prelude::FluentBuilder as _;
use gpui::{AnyElement, App, AppContext as _, Entity, Hsla, InteractiveElement as _, IntoElement as _, ObjectFit, ParentElement as _, Pixels, RenderImage, SharedString, Styled as _, StyledImage as _, Window, div, img, px};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{Selectable as _, h_flex, v_flex};

use super::{DRAWN, PICTURE, Tones, fitted, small};
use crate::bridge::{CurrentLook, hsla};
use crate::components::Typed;
use crate::elements::{gap, measured_px};
use crate::text::{self, InStyle as _, style};

/// What a choice is drawn with, of the look shown.
#[derive(Clone, Copy)]
struct Ink {
    tones: Tones,
    line: Hsla,
    soft: Hsla,
    round: Pixels,
}

pub fn draw(id: &str, kept: &mut Typed, cx: &mut App) -> AnyElement {
    let look = &cx.global::<CurrentLook>().0;
    let ink = Ink {
        tones: Tones { back: look.color(id::COLOR_BACKGROUND_BODY), accent: look.color(id::COLOR_ACCENT) },
        line: hsla(look.color(id::COLOR_BORDER)),
        soft: hsla(look.color(id::COLOR_TEXT_SECONDARY)),
        round: px(look.size(id::RADIUS_SM)),
    };
    let shown = look.picture(id::PICTURE_BACKGROUND).map(|name| name.to_string());
    // One just picked has its ring while it is still being painted.
    #[cfg(not(target_family = "wasm"))]
    let shown = super::wear::coming(cx).map(str::to_string).or(shown);
    let is_shown = |word: &str| shown.as_deref().map_or("none", |name| name.split('-').next().unwrap_or(name)) == word;
    let choices: Vec<AnyElement> = DRAWN.iter().map(|name| choice(id, name, is_shown(name), ink, kept, cx)).collect();
    let own = Button::new(SharedString::from(format!("{id}, a picture"))).label(crate::chat::ink::language(cx).say(dry_core::ui::word::PICKS_OWN_PICTURE)).selected(is_shown(PICTURE)).on_click({
        let kept = kept.clone();
        move |_, window, cx| choose(kept.clone(), window, cx)
    });
    let none = Button::new(SharedString::from(format!("{id}, none"))).label(crate::chat::ink::language(cx).say(dry_core::ui::word::PICKS_NO_PICTURE)).ghost().selected(is_shown("none")).on_click({
        let kept = kept.clone();
        move |_, window, cx| wear("none", &kept, window, cx)
    });
    let all = v_flex().id(SharedString::from(format!("{id}, all"))).w_full().gap(gap(cx)).child(h_flex().flex_wrap().gap(gap(cx)).children(choices)).child(h_flex().flex_wrap().gap(gap(cx)).child(own).child(none));
    dropped_on(all, kept).into_any_element()
}

/// One the app draws: how it looks in the theme shown, and its name.
fn choice(id: &str, name: &'static str, is_shown: bool, ink: Ink, kept: &mut Typed, cx: &mut App) -> AnyElement {
    let id = format!("{id}, {name}");
    let called = crate::frame::said(name, crate::chat::ink::language(cx)).unwrap_or_else(|| name.into());
    let picture = painted_once(&id, name, ink.tones, kept, cx).read(cx).clone();
    let ring = if is_shown { hsla(ink.tones.accent) } else { ink.line };
    let kept = kept.clone();
    let framed = div().p(px(2.)).rounded(ink.round + px(4.)).border_2().border_color(ring).child(img(picture).w(measured_px(measure::WALLPAPER_CHOICE, cx)).h(measured_px(measure::WALLPAPER_CHOICE_HEIGHT, cx)).object_fit(ObjectFit::Cover).rounded(ink.round));
    let words = div().in_style(&style(text::SMALL, cx)).when(!is_shown, |words| words.text_color(ink.soft)).child(called.clone());
    Button::new(SharedString::from(id))
        .ghost()
        .h_auto()
        .p(px(2.))
        .accessibility_label(called)
        .child(v_flex().items_center().gap(px(4.)).child(framed).child(words))
        .on_click(move |_, window, cx| wear(name, &kept, window, cx))
        .into_any_element()
}

/// Painted when it is first drawn, and again only in another theme's colours.
fn painted_once(id: &str, name: &str, tones: Tones, kept: &mut Typed, cx: &mut App) -> Entity<Arc<RenderImage>> {
    let began = format!("{} {}", tones.back.to_text(), tones.accent.to_text());
    kept.get_or_make_from(id, &began, || {
        cx.new(|cx| {
            // Its pixels leave the graphics card with it.
            cx.on_release(|picture: &mut Arc<RenderImage>, cx| cx.drop_image(picture.clone(), None)).detach();
            small(name, tones)
        })
    })
}

fn wear(picture: &str, kept: &Typed, window: &mut Window, cx: &mut App) {
    let call = Call { tool: super::TOOL.into(), with: [("picture".into(), Given::Words(picture.into()))].into() };
    crate::press(call, kept, window, cx);
}

/// A picture of the person's own as the tool takes it, made small enough to keep; or a sentence on why it is not one.
fn carried(bytes: &[u8]) -> Result<String, String> {
    Ok(format!("data:image/jpeg;base64,{}", BASE64_STANDARD.encode(fitted(bytes)?)))
}

fn wear_own(read: Result<String, String>, kept: &Typed, window: &mut Window, cx: &mut App) {
    match read {
        Ok(picture) => wear(&picture, kept, window, cx),
        Err(problem) => crate::say_why(&problem, window, cx),
    }
}

/// The system's window to pick a file. Closed without a pick, nothing changes.
#[cfg(not(target_family = "wasm"))]
fn choose(kept: Typed, window: &mut Window, cx: &mut App) {
    let asked = cx.prompt_for_paths(gpui::PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
    window
        .spawn(cx, async move |cx| {
            let Ok(Ok(Some(picked))) = asked.await else { return };
            let Some(file) = picked.into_iter().next() else { return };
            let Ok(number) = cx.update(|window, cx| super::wear::picked(PICTURE, window, cx)) else { return };
            wear_file(file, number, kept, cx).await;
        })
        .detach();
}

/// Read and made smaller beside the window's thread: a large one takes seconds.
#[cfg(not(target_family = "wasm"))]
async fn wear_file(file: std::path::PathBuf, number: usize, kept: Typed, cx: &mut gpui::AsyncWindowContext) {
    let read = cx.background_executor().spawn(async move { carried(&read(&file)?) }).await;
    // (It fails only when the window was closed meanwhile.)
    let _ = cx.update(|window, cx| {
        // Another was picked while this one was read: that one stays.
        if !super::wear::is_last(number) {
            return;
        }
        super::wear::is_past(number, cx);
        wear_own(read, &kept, window, cx);
    });
}

#[cfg(target_family = "wasm")]
fn choose(kept: Typed, window: &mut Window, cx: &mut App) {
    let picked = crate::web::picked::picture();
    window
        .spawn(cx, async move |cx| {
            let read = picked.await.and_then(|bytes| carried(&bytes));
            // The file can come while the app is drawing; a timer of no length lets that finish.
            cx.background_executor().timer(std::time::Duration::ZERO).await;
            let _ = cx.update(|window, cx| wear_own(read, &kept, window, cx));
        })
        .detach();
}

#[cfg(not(target_family = "wasm"))]
fn read(file: &std::path::Path) -> Result<Vec<u8>, String> {
    std::fs::read(file).map_err(|problem| format!("{}: {problem}", file.display()))
}

/// A file dropped on it is as one chosen. (A browser gives a page no path, so there it is chosen.)
#[cfg(not(target_family = "wasm"))]
fn dropped_on(all: gpui::Stateful<gpui::Div>, kept: &Typed) -> gpui::Stateful<gpui::Div> {
    let kept = kept.clone();
    all.on_drop(move |dropped: &gpui::ExternalPaths, window, cx| {
        let Some(file) = dropped.paths().first().cloned() else { return };
        let kept = kept.clone();
        let number = super::wear::picked(PICTURE, window, cx);
        window.spawn(cx, async move |cx| wear_file(file, number, kept, cx).await).detach();
    })
}

#[cfg(target_family = "wasm")]
fn dropped_on(all: gpui::Stateful<gpui::Div>, _: &Typed) -> gpui::Stateful<gpui::Div> {
    all
}
