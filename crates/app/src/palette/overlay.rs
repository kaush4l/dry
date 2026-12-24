//! The palette as the window shows it: a box over the page, a box to type
//! in at its top, and under it the lines that match, a line each as
//! `ui/components/palette-line.md` lays one out. The window draws this
//! itself, because the UI language has no word for something over the page;
//! what is in it is Markdown's and the records': this file only places the
//! box (`palette::place`), keeps what is typed and which line the keys are
//! on, and makes a press on a line the record's call.
//!
//! ```text
//!   a chord, the button ─► press(open_palette) ─► toggle ─► open: the box, the keyboard in it
//!   typing ─► matching ─► the lines shown, the first picked
//!   up, down, tab ─► the picked line moves        (keys.rs hears every key first, and asks `key`)
//!   enter, a press on a line ─► press(the line's call) ─► close, then the tool is called
//!   escape, a press beside the box ─► close: the keyboard goes back to what had it
//! ```
//!
//! The same in a window and in a browser page: both are drawn by this code.

use std::rc::Rc;

use dry_core::ui::{Call, Data, Element, Node, Ui, word};
use dry_core::{Record, id as token};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext as _, BoxShadow, Context, Entity, FocusHandle, Global, InteractiveElement, IntoElement, Keystroke, MouseButton, ParentElement, Render, ScrollHandle, StatefulInteractiveElement, Styled,
    Subscription, Window, div, point, px,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::{ActiveTheme as _, v_flex};

use super::{PALETTE, Step};
use crate::bridge::{CurrentLook, hsla};
use crate::components::Typed;
use crate::view::Probe;

/// What the palette lists now: the records of the object `palette`, and
/// for each the elements its component makes of it. Made again whenever
/// state is read (`of`), so an open palette shows what runs as it changes.
pub struct CurrentPalette {
    pub records: Rc<[Record]>,
    /// For each record, in the same order, what `palette-line` lays out.
    pub lines: Rc<[Vec<Node>]>,
}

impl Global for CurrentPalette {}

impl CurrentPalette {
    /// The palette as `data` has it now.
    pub fn of(ui: &Ui, data: &Data) -> CurrentPalette {
        let records: Vec<Record> = data.records(PALETTE).to_vec();
        let nodes = ui.frame_list(PALETTE, data);
        // An element's id says the record it was made from (`check::frame_list`).
        let of = |record: &Record| {
            let within = format!("frame/{PALETTE}/1/{}/", record.id);
            nodes.iter().filter(|node| node.id.starts_with(&within)).cloned().collect::<Vec<Node>>()
        };
        CurrentPalette { lines: records.iter().map(of).collect(), records: records.into() }
    }
}

/// The open palette: what is typed, and which of the lines shown the
/// keys are on.
pub struct Open {
    query: Entity<InputState>,
    /// The place, among the lines shown, of the one Enter runs.
    picked: usize,
    /// What had the keyboard before, to give it back on closing.
    back: Option<FocusHandle>,
    /// How far the lines are scrolled.
    lines: ScrollHandle,
    /// Kept so that typing is heard for as long as the palette is open.
    _typed: Subscription,
}

/// The palette, while it is open; absent otherwise.
struct OpenPalette(Entity<Open>);

impl Global for OpenPalette {}

/// The open palette, for the window's stage to draw over the page.
pub fn open_one(cx: &App) -> Option<Entity<Open>> {
    cx.try_global::<OpenPalette>().map(|open| open.0.clone())
}

/// Open the palette, or close it when it is open: what its chord and its
/// button do.
pub fn toggle(window: &mut Window, cx: &mut App) {
    match open_one(cx) {
        Some(_) => close(window, cx),
        None => open(window, cx),
    }
}

/// Open the palette, empty, with the keyboard in its box.
pub fn open(window: &mut Window, cx: &mut App) {
    if open_one(cx).is_some() {
        return;
    }
    let back = window.focused(cx);
    let query = cx.new(|cx| InputState::new(window, cx).placeholder(crate::chat::ink::language(cx).say(word::PALETTE_HINT)));
    let palette = cx.new(|cx| {
        // What is typed changes the lines shown: the keys go to the first.
        let typed = cx.subscribe(&query, |open: &mut Open, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                open.picked = 0;
                open.lines.scroll_to_item(0);
                cx.notify();
            }
        });
        Open { query: query.clone(), picked: 0, back, lines: ScrollHandle::new(), _typed: typed }
    });
    query.update(cx, |query, cx| query.focus(window, cx));
    cx.set_global(OpenPalette(palette));
    window.refresh();
}

/// Close the palette, if it is open: the keyboard goes back to what had it.
pub fn close(window: &mut Window, cx: &mut App) {
    if !cx.has_global::<OpenPalette>() {
        return;
    }
    let open = cx.remove_global::<OpenPalette>().0;
    if let Some(back) = open.read(cx).back.clone() {
        window.focus(&back, cx);
    }
    window.refresh();
}

/// What the key just pressed does in the open palette. True when it was
/// the palette's: up, down and tab move, Enter runs the picked line, Escape
/// closes. False for every other key, and while the palette is closed.
pub fn key(keystroke: &Keystroke, window: &mut Window, cx: &mut App) -> bool {
    let Some(open) = open_one(cx) else { return false };
    let held = keystroke.modifiers;
    if held.platform || held.control || held.alt {
        return false;
    }
    let Some(step) = super::key(&keystroke.key, held.shift) else { return false };
    match step {
        Step::Close => close(window, cx),
        Step::Run => {
            if let Some(call) = open.read(cx).picked_call(cx) {
                // Once this key is done with: the call reads the state again.
                window.defer(cx, move |window, cx| crate::press(call, &Typed::default(), window, cx));
            }
        }
        moved => open.update(cx, |open, cx| {
            open.picked = super::moved(open.picked, open.shown(cx).len(), moved);
            open.lines.scroll_to_item(open.picked);
            cx.notify();
        }),
    }
    true
}

impl Open {
    /// What is typed in the box now.
    pub fn typed(&self, cx: &App) -> String {
        self.query.read(cx).value().to_string()
    }

    /// The lines shown for what is typed, by their place among the records.
    fn shown(&self, cx: &App) -> Vec<usize> {
        match cx.try_global::<CurrentPalette>() {
            Some(current) => super::matching(&self.typed(cx), &current.records),
            None => Vec::new(),
        }
    }

    /// The names of the lines shown, in order: what a test reads.
    #[cfg(all(test, target_family = "wasm"))]
    pub fn names(&self, cx: &App) -> Vec<String> {
        let records = cx.global::<CurrentPalette>().records.clone();
        self.shown(cx).into_iter().map(|at| records[at].words("name").to_string()).collect()
    }

    /// The call Enter makes: the picked line's; none while nothing matches.
    fn picked_call(&self, cx: &App) -> Option<Call> {
        let shown = self.shown(cx);
        let at = *shown.get(self.picked.min(shown.len().saturating_sub(1)))?;
        cx.try_global::<CurrentPalette>().map(|current| super::call(&current.records[at]))
    }
}

/// A line's element as the palette draws it: a press makes the record's
/// call, and the line the keys are on is marked. Any other element a
/// component may lay out is as it was.
fn in_palette(node: &Node, call: &Call, picked: bool) -> Node {
    let mut line = node.clone();
    if let Element::ActionLine { call: pressed, picked: marked, .. } = &mut line.element {
        *pressed = Some(call.clone());
        *marked = picked.then(|| "yes".into());
    }
    line
}

/// While `dry --check` lays the page out (`Probe`), a layer recording its
/// parent's box under `id`; nothing otherwise. The parent is `relative`.
fn probe(id: String, cx: &App) -> Option<impl IntoElement + use<>> {
    cx.has_global::<Probe>().then(|| gpui::canvas(move |bounds, _, cx| cx.global_mut::<Probe>().boxes.push((id, bounds)), |_, _, _, _| {}).absolute().inset_0())
}

impl Render for Open {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = &cx.global::<CurrentLook>().0;
        let margin = look.size(token::SPACE_MARGIN);
        let (inset, gap) = (px(look.size(token::SPACE_INSET_SM)), px(look.size(token::SPACE_GAP_SM)));
        let (surface, hairline, quiet) = (hsla(look.color(token::COLOR_BACKGROUND_SURFACE)), hsla(look.color(token::COLOR_BORDER)), hsla(look.color(token::COLOR_TEXT_SECONDARY)));
        let radius = px(look.size(token::RADIUS_MD));
        let shadow = BoxShadow { color: hsla(look.color(token::COLOR_SHADOW)), offset: point(px(0.), px(8.)), blur_radius: px(24.), spread_radius: px(0.), inset: false };
        let (across, down) = crate::view::room(window, cx);
        let place = super::place(across.into(), down.into(), margin);
        let (records, lines) = match cx.try_global::<CurrentPalette>() {
            Some(current) => (current.records.clone(), current.lines.clone()),
            None => (Rc::from([]), Rc::from([])),
        };
        let shown = super::matching(&self.typed(cx), &records);
        let picked = self.picked.min(shown.len().saturating_sub(1));
        // Nothing a line draws is kept between frames: it is a button.
        let mut kept = Typed::default();
        let mut drawn = Vec::with_capacity(shown.len());
        for (row, at) in shown.iter().enumerate() {
            let call = super::call(&records[*at]);
            let made = lines[*at].iter().map(|node| {
                let line = crate::elements::held(&in_palette(node, &call, row == picked), &mut kept, window, cx);
                div().relative().w_full().min_w_0().child(line).children(probe(format!("{} (actionline)", node.id), cx))
            });
            drawn.push(v_flex().w_full().min_w_0().children(made.collect::<Vec<_>>()));
        }
        let nothing = shown.is_empty().then(|| div().p(inset).text_color(quiet).child(crate::chat::ink::language(cx).say(word::PALETTE_NOTHING_MATCHES)));
        // (No `cx.listener`: that holds the palette while it runs, and `close` reads it, which ends the app.)
        let beside = |_: &gpui::MouseDownEvent, window: &mut Window, cx: &mut App| close(window, cx);
        let query = self.query.clone();
        let into_the_box = cx.listener(|open: &mut Open, _: &gpui::MouseDownEvent, window, cx| open.query.update(cx, |query, cx| query.focus(window, cx)));
        // The whole window under it: no press reaches the page while it is open.
        div()
            .size_full()
            .relative()
            .occlude()
            .child(div().id("palette-beside").absolute().inset_0().bg(cx.theme().overlay).on_mouse_down(MouseButton::Left, beside))
            .child(
                v_flex()
                    .id(PALETTE)
                    .absolute()
                    .left(px(place.left))
                    .top(px(place.top))
                    .w(px(place.width))
                    .max_h(px(place.most_height))
                    .occlude()
                    .p(inset)
                    .gap(gap)
                    .bg(surface)
                    .border_1()
                    .border_color(hairline)
                    .rounded(radius)
                    .shadow(vec![shadow])
                    // A press on the box that is on no line keeps the keyboard in it.
                    .on_mouse_down(MouseButton::Left, into_the_box)
                    .child(div().flex_none().w_full().child(crate::keyboard::typed_into(&query, Input::new(&query))))
                    .child(v_flex().id("palette-lines").w_full().min_h_0().flex_1().overflow_y_scroll().track_scroll(&self.lines).gap(gap).children(drawn).children(nothing))
                    .children(probe("the palette".to_string(), cx))
                    .when(cx.has_global::<Probe>(), |palette| palette.child(gpui::canvas(|bounds, _, cx| cx.global_mut::<Probe>().over.push(bounds), |_, _, _, _| {}).absolute().inset_0())),
            )
    }
}
