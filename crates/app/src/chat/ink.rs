//! ink.rs: what the chat page and the Agents page share: what they are drawn with (`Ink`), the files
//! both read and change (`files`), work done off the page (`work`), and what one tells the other.
//!
//! ```text
//! the Agents page ── writes agents/{name}/… ──► Changed ──► the chat page reads the agents again
//! the Agents page ── Chat with it ──► ChatWith(name) ─────► the chat page opens that agent
//! the chat page ──── a request ended ──► Changed ─────────► the Agents page reads them again
//! ```

use std::future::Future;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use dry_core::id;
use dry_core::ui::{Language, Word};
use engine::Store;
use gpui::{
    AnyElement, App, Context, Div, FontWeight, Global, Hsla, IntoElement, ParentElement, Pixels, SharedString, Styled, div, px, relative,
};
#[cfg(not(target_family = "wasm"))]
use gpui::AppContext as _;
use gpui_component::{ActiveTheme as _, Icon, IconName, Sizable, h_flex, v_flex};
use serde_json::Value;

use crate::bridge::{CurrentLook, hsla};

/// Set when a file of an agent was changed: whoever shows one reads it again.
pub struct Changed;
impl Global for Changed {}

/// The agent the person asked to talk with, on another page.
pub struct ChatWith(pub String);
impl Global for ChatWith {}

/// The agent that answers a request now, if one does: it is not taken away meanwhile.
pub struct Working(pub Option<String>);
impl Global for Working {}

/// Where the agents are kept: one for the whole app, so that every page reads what another wrote.
pub fn files() -> Arc<dyn Store> {
    static KEPT: OnceLock<Arc<dyn Store>> = OnceLock::new();
    KEPT.get_or_init(open_kept).clone()
}

#[cfg(not(target_family = "wasm"))]
fn open_kept() -> Arc<dyn Store> {
    chat::kept(std::path::Path::new(crate::state::FOLDER).join("chat"))
}

#[cfg(target_family = "wasm")]
fn open_kept() -> Arc<dyn Store> {
    chat::kept()
}

/// Whether no model was ever connected here: someone new.
#[cfg(target_family = "wasm")]
pub fn has_no_model() -> bool {
    chat::settings(&files()).is_ok_and(|settings| settings.model.is_empty())
}

/// The first line that says anything, with `…` when there is more.
pub fn first_line(words: &str) -> String {
    let mut lines = words.lines().map(str::trim).filter(|line| !line.is_empty());
    let first = lines.next().unwrap_or_default();
    if lines.next().is_some() { format!("{first} …") } else { first.to_string() }
}

/// The language the app speaks now.
pub fn language(cx: &App) -> &'static Language {
    cx.global::<CurrentLook>().0.language
}

/// Keep one of the person's picks (a theme, a page) as a press keeps it, by set_preferences, and show it.
pub fn pick(with: Value, cx: &mut App) {
    let picks = ("set_preferences".to_string(), with);
    let kept = crate::with_store(cx, |store| crate::tools::call(store, &picks.0, picks.1.clone())).and_then(|said| said);
    if let Err(problem) = kept.and_then(|_| crate::show_change(&picks, cx)) {
        crate::report(&format!("{}: {problem}", picks.0));
    }
}

/// Work that waits for the model: on this Mac on a background thread, in a browser in the page
/// (it awaits the page's fetch). `done` runs on the page once it is over, and the page is drawn again.
pub fn work<V, T, F>(cx: &mut Context<V>, job: impl FnOnce() -> F + Send + 'static, done: impl FnOnce(&mut V, T, &mut Context<V>) + 'static)
where
    V: 'static,
    T: Send + 'static,
    F: Future<Output = T> + 'static,
{
    #[cfg(not(target_family = "wasm"))]
    let waited = cx.background_spawn(async move { pollster::block_on(job()) });
    #[cfg(target_family = "wasm")]
    let waited = job();
    cx.spawn(async move |page, cx| {
        let result = waited.await;
        // In a browser the page's fetch can wake this while the app is busy drawing; a timer of
        // no length lets that finish, so the page is changed from a turn of its own.
        cx.background_executor().timer(Duration::ZERO).await;
        let _ = page.update(cx, |page, cx| {
            done(page, result, cx);
            cx.notify();
        });
    })
    .detach();
}

/// What the two pages are drawn with, read from the theme at each drawing, so it looks as the rest of
/// the app does; and the language it speaks.
#[derive(Clone)]
pub struct Ink {
    pub say: &'static Language,
    /// The theme's fixed-width font: a browser has none of its own.
    pub mono: SharedString,
    pub code: Pixels,
    pub ink: Hsla,
    pub soft: Hsla,
    pub line: Hsla,
    pub back: Hsla,
    pub panel: Hsla,
    pub accent: Hsla,
    pub on_accent: Hsla,
    pub quiet: Hsla,
    pub warn: Hsla,
    /// What needs the person's attention, and what is done.
    pub attention: Hsla,
    pub done: Hsla,
    /// A panel's own ground, the wash of what the pointer is on, and of what is picked.
    pub surface: Hsla,
    pub hover: Hsla,
    pub picked: Hsla,
    /// Padding, and the space between things, small to large.
    pub inset: [Pixels; 3],
    pub gap: [Pixels; 3],
    pub round: Pixels,
}

impl Ink {
    pub fn of(cx: &App) -> Ink {
        let look = &cx.global::<CurrentLook>().0;
        let colour = |token| hsla(look.color(token));
        let size = |token| px(look.size(token));
        Ink {
            say: look.language,
            mono: cx.theme().mono_font_family.clone(),
            code: size(id::FONT_SIZE_CODE),
            ink: colour(id::COLOR_TEXT_PRIMARY),
            soft: colour(id::COLOR_TEXT_SECONDARY),
            line: colour(id::COLOR_BORDER),
            back: colour(id::COLOR_BACKGROUND_BODY),
            panel: colour(id::COLOR_BACKGROUND_MUTED),
            accent: colour(id::COLOR_ACCENT),
            on_accent: colour(id::COLOR_ON_ACCENT),
            quiet: colour(id::COLOR_BACKGROUND_MUTED),
            warn: colour(id::COLOR_ERROR),
            attention: colour(id::COLOR_WARNING),
            done: colour(id::COLOR_SUCCESS),
            surface: colour(id::COLOR_BACKGROUND_SURFACE),
            hover: colour(id::COLOR_OVERLAY_HOVER),
            picked: colour(id::COLOR_ACCENT_MUTED),
            inset: [size(id::SPACE_INSET_SM), size(id::SPACE_INSET_MD), size(id::SPACE_INSET_LG)],
            gap: [size(id::SPACE_GAP_SM), size(id::SPACE_GAP_MD), size(id::SPACE_GAP_LG)],
            round: size(id::RADIUS_MD),
        }
    }

    pub fn pill(&self, text: impl Into<SharedString>) -> Div {
        div().px(self.inset[0]).rounded_full().bg(self.quiet).text_color(self.accent).text_xs().font_family(self.mono.clone()).truncate().child(text.into())
    }

    pub fn note(&self, text: impl Into<SharedString>) -> Div {
        div().flex_shrink_0().text_xs().text_color(self.soft).child(text.into())
    }

    /// One of the app's words, quietly.
    pub fn hint(&self, word: Word) -> Div {
        self.note(self.say.say(word))
    }

    /// What stands over a group of rows or lines.
    pub fn heading(&self, text: impl Into<SharedString>) -> Div {
        div().flex_shrink_0().text_sm().font_weight(FontWeight::SEMIBOLD).child(text.into())
    }

    pub fn code(&self, text: impl Into<SharedString>) -> Div {
        div().flex_shrink_0().font_family(self.mono.clone()).text_size(self.code).child(text.into())
    }

    pub fn card(&self, title: Word) -> Div {
        v_flex()
            .gap(self.gap[1])
            .p(self.inset[2])
            .rounded(self.round)
            .border_1()
            .border_color(self.line)
            .bg(self.panel)
            .child(div().font_weight(FontWeight::SEMIBOLD).child(self.say.say(title)))
    }

    /// A prompt, one line a row: a section's title in the accent, a hint soft.
    pub fn prompt_lines(&self, text: &str) -> Vec<AnyElement> {
        let line = |line: &str| {
            // (A line with no words still takes a line's height.)
            let row = self.code(if line.is_empty() { " ".to_string() } else { line.to_string() });
            match line {
                line if line.starts_with("# ") => row.text_color(self.accent).font_weight(FontWeight::BOLD),
                line if line.starts_with("<!--") => row.text_color(self.soft),
                _ => row,
            }
            .into_any_element()
        };
        text.lines().map(line).collect()
    }

    pub fn table(&self, rows: Vec<(String, String)>) -> AnyElement {
        let row = |(what, value): (String, String)| {
            h_flex()
                .flex_shrink_0()
                .flex_wrap()
                .gap_x(self.gap[2])
                .py(self.gap[0])
                .border_b_1()
                .border_color(self.line)
                .child(self.code(what).w(relative(0.3)).min_w_0())
                .child(div().flex_1().min_w_0().text_sm().child(value))
        };
        v_flex().flex_shrink_0().children(rows.into_iter().map(row)).into_any_element()
    }

    /// A box as tall as a line of a page's words, so what is in it stands level with the first.
    pub fn level(&self) -> Div {
        h_flex().flex_none().h_6().w_5().justify_center()
    }

    /// A small mark, before or after words, as high as a line of them.
    pub fn icon(&self, icon: IconName, colour: Hsla) -> Div {
        div().flex_none().text_color(colour).child(Icon::new(icon).small())
    }
}
