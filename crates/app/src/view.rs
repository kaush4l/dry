//! The window's view: the main page. Back to front:
//! - the **background**: the body colour, and the theme's picture over it
//!   (later a camera feed, a moving wallpaper, a wider view);
//! - the **work canvas**: one glass card, `space-margin` in from the
//!   window's edges, so the background shows all round it. It is the one
//!   surface we design, and the only glass;
//! - inside it, the page, in the frame's five regions: a header row (room
//!   for the window's buttons), then the left, content and right columns
//!   side by side, then a footer row. Each component sits in the region it
//!   names, in order; a region with none takes no room. Each column scrolls
//!   on its own. A component sits on the glass as a tint, never glass again.
//!   Everything in a column is as high as what it shows, but an element
//!   that fills (`elements::fills`: a terminal with the look `fill`): it
//!   takes the height the column has left, so a tall window is used and
//!   the column does not scroll for it.
//!   Between the glass and the page a pet may walk; one with a lane has it
//!   under the footer (`Stage`).
//!   How tall the rows are, how wide the columns, how far the person may
//!   drag them and which float over the content: `ui/layout.md` (`LAYOUT`), or
//!   the shown theme's own `layout.md` (`frame`).
//!
//! Two things make the page. The **skeleton** (a file in `ui/pages/`; `home`
//! unless the app was started on another) is built into the app, with the
//! records kept for it put in, and shows at once. After it, in each region, come the
//! components of `state/page.md`: the tool `place_component` writes it, and
//! the app reads it at every start (state.rs).

use std::rc::Rc;
use std::sync::Arc;

use dry_core::ui::{Fit, Layout, Skeleton, Source, ThemeParts, Ui, Words};
use dry_core::{Look, Page, Region, id};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, BoxShadow, Bounds, Context, Corners, Div, Edges, Entity, Global, InteractiveElement, IntoElement, ParentElement, Pixels, Render, ScrollHandle,
    Stateful, StatefulInteractiveElement, StyleRefinement, Styled, Window, div, point, px,
};
use gpui_component::resizable::HandleEdge;
use gpui_component::{h_flex, v_flex};

use crate::background::CurrentBackground;
use crate::bridge::{self, hsla};
use crate::components::{self, Typed};
use crate::elements;
use crate::glass::Glass;
use crate::events;
use crate::panes::{self, Fitted};
use crate::pet::{CurrentPet, CurrentReactions, PetView, Place};
use crate::text::{self, InStyle as _, style};

/// The least the columns keep beside a pet's lane, in px: enough to read and
/// click a few rows. With less than this left, the lane is not shown: what
/// the page is for comes before what keeps it company.
const PAGE_LEAST: Pixels = px(240.);

/// How tall the left, content and right columns are in a window `viewport`
/// tall, while the rows keep their least height (one that wraps takes more):
/// the canvas (the window less a margin above and below), less the header,
/// the lane a pet wants (`lane`) if it is shown, the footer when the
/// skeleton or the page has one, and the columns' bottom inset. Never below
/// zero.
pub fn column_height(viewport: Pixels, look: &Look, skeleton: &Skeleton, page: &Page, lane: Option<f32>) -> Pixels {
    let margin = px(look.size(id::SPACE_MARGIN));
    let inset = px(look.size(id::SPACE_INSET_LG));
    let layout = ThemeParts::layout(&look.current().name);
    let footer = if skeleton.in_region(Region::Footer).next().is_some() || page.in_region(Region::Footer).next().is_some() { px(layout.footer.size) } else { px(0.) };
    let whole = (viewport - margin * 2. - px(layout.header.size) - footer - inset).max(px(0.));
    match lane.map(|lane| whole - px(lane)) {
        Some(left) if left >= PAGE_LEAST => left,
        _ => whole,
    }
}

/// The height of the picked pet's lane, while the page has room beside it;
/// `None` when there is no lane to show. The page and the lane both ask
/// here, so one never covers the other.
fn lane(window: &Window, cx: &App) -> Option<f32> {
    let height = cx.global::<CurrentPet>().0.as_ref()?.lane()?;
    let (look, skeleton, page) = (&cx.global::<bridge::CurrentLook>().0, &cx.global::<CurrentSkeleton>().0, &cx.global::<CurrentPage>().0);
    let (_, down) = room(window, cx);
    let shown = |lane| column_height(down, look, skeleton, page, lane);
    (shown(Some(height)) < shown(None)).then_some(height)
}

/// How far the window goes across and down, less what the phone's own bars
/// cover (`covered`); what `Probe` says while the layouts are checked.
pub fn room(window: &Window, cx: &App) -> (Pixels, Pixels) {
    let size = window.viewport_size();
    let covered = covered(window);
    let across = (size.width - covered.left - covered.right).max(px(0.));
    let down = (size.height - covered.top - covered.bottom).max(px(0.));
    cx.try_global::<Probe>().map_or((across, down), |probe| (px(probe.width), px(probe.height)))
}

/// What the phone itself draws over the window, at each edge: the clock and
/// battery at the top, the bar that goes home at the bottom. The canvas and
/// a pet's lane start inside it, so nothing the person reads or presses is
/// under them; the background still fills the whole screen. A Mac window and
/// a browser page have nothing drawn over them, so there it is nothing.
#[cfg(target_os = "ios")]
fn covered(window: &Window) -> Edges<Pixels> {
    window.insets().safe_area
}

#[cfg(not(target_os = "ios"))]
fn covered(_window: &Window) -> Edges<Pixels> {
    Edges::default()
}

/// The frame the shown theme lays pages in: its own `layout.md`, or
/// `ui/layout.md`.
pub fn frame(cx: &App) -> &'static Layout {
    ThemeParts::layout(&cx.global::<bridge::CurrentLook>().0.current().name)
}

/// One thing drawn in a region, and whether it takes the height its
/// column has left (`elements::fills`). In a row nothing fills: a row is
/// as high as what it holds.
struct Drawn {
    element: AnyElement,
    fills: bool,
}

impl From<AnyElement> for Drawn {
    /// As high as what it shows, as nearly everything is.
    fn from(element: AnyElement) -> Drawn {
        Drawn { element, fills: false }
    }
}

/// One column of the page, named `name`: its components, each in a row of
/// its own as wide as it makes itself, scrolling on its own. One that
/// fills has a row that grows into the height the others leave, and is
/// stretched to it; it keeps its own least height, so a column too short
/// for that scrolls as any other does.
/// While the check lays the page out, it records the column's box as a
/// holder: what is drawn in it must stay inside it.
/// While a whole page is laid out for its picture (`Probe::whole`), it
/// scrolls by a handle of its own, from its top, which also says how much
/// of it did not fit; the person's own place in it stays as it was.
fn column(name: &'static str, gap: Pixels, drawn: Vec<Drawn>, scroll: &ScrollHandle, cx: &mut App) -> Stateful<Div> {
    let whole = cx.try_global::<Probe>().is_some_and(|probe| probe.whole).then(ScrollHandle::new);
    if let Some(whole) = &whole {
        cx.global_mut::<Probe>().columns.push(whole.clone());
    }
    // (`flex_grow(1.)`: it takes the room left over; `items_stretch`: what is
    // in the row is made as high as the row, where `h_flex` centres it.)
    let place = |drawn: Drawn| h_flex().w_full().min_w_0().when(drawn.fills, |place| place.flex_grow(1.).items_stretch()).child(drawn.element);
    v_flex()
        .id(name)
        .relative()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(whole.as_ref().unwrap_or(scroll))
        .gap(gap)
        .children(drawn.into_iter().map(place))
        // Room under the last row for a pet behind the page, so what is
        // read there can be scrolled clear of it.
        .children(cx.global::<CurrentPet>().0.as_ref().and_then(|pet| pet.stands()).map(|height| div().flex_none().h(px(height))))
        .children(holder(cx))
}

/// While `dry --check` runs (`Probe`), a layer recording its parent's box
/// as one that holds elements; nothing otherwise.
pub fn holder(cx: &App) -> Option<impl IntoElement + use<>> {
    cx.has_global::<Probe>()
        .then(|| gpui::canvas(|bounds, _, cx| cx.global_mut::<Probe>().holders.push(bounds), |_, _, _, _| {}).absolute().inset_0())
}

/// A row of the page, at least `height` tall: its components side by side,
/// at its end, wrapping onto more lines when the window is too narrow for
/// them; it grows to hold them, and the columns take what is left. The
/// header's left end holds the window's buttons.
fn row(height: f32, inset: Pixels, gap: Pixels, drawn: Vec<Drawn>, cx: &App) -> Div {
    h_flex().relative().flex_none().flex_wrap().min_h(px(height)).px(inset).gap(gap).justify_end().children(drawn.into_iter().map(|drawn| drawn.element)).children(holder(cx))
}

/// What a column floating over the content sits on: a surface of its own,
/// raised, so the content under it stays apart.
struct Floating {
    fill: gpui::Hsla,
    radius: Pixels,
    shadow: BoxShadow,
}

impl Main {
    /// The left, content and right columns, between the rows, as `frame`
    /// says, in the `room` the canvas gives them across. An empty left or
    /// right takes no room. One that floats sits over the content at its edge,
    /// never wider than the room; the rest sit side by side, as wide as
    /// `Layout::fit` leaves them: narrower, or folded into the content, when
    /// the window is too narrow for all three. One that is resizable has a
    /// handle on its inner edge, and keeps the width the person drags it to,
    /// within its bounds, at the next start too (`panes.rs`).
    fn columns(&self, drawn: [Vec<Drawn>; 3], room: f32, inset: Pixels, gap: Pixels, floating: &Floating, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let [left, mut content, right] = drawn;
        let layout = frame(cx);
        let hairline = hsla(cx.global::<bridge::CurrentLook>().0.color(id::COLOR_BORDER));
        // Where a pet with no lane lives. Its place ends where the columns
        // do, so its floor is their bottom edge, over the footer when there
        // is one. The pet itself is painted behind the page (`Stage`).
        let place = self.pet_place.clone();
        let columns = place.columns.clone();
        columns.borrow_mut().clear();
        let place = gpui::canvas(move |bounds, _, _| place.bounds.set(bounds), |_, _, _, _| {}).absolute().inset_0().bottom(inset);
        let middle = h_flex().relative().flex_1().min_h_0().items_stretch().px(inset).pb(inset).gap(gap).child(place);
        let beside = |region: Region, drawn: &[Drawn], cx: &App| (!drawn.is_empty() && !layout.area(region).overlay).then(|| own_width(layout, region, cx));
        let wanted = (beside(Region::Left, &left, cx), beside(Region::Right, &right, cx));
        let (left_fit, right_fit) = layout.fit(room, f32::from(gap), wanted.0, wanted.1);
        // How wide a column could be here: as it is laid out when it asks
        // for all its bounds allow.
        let most = |region: Region| {
            let asked = Some(layout.area(region).max);
            let fits = match region {
                Region::Left => layout.fit(room, f32::from(gap), asked, wanted.1).0,
                _ => layout.fit(room, f32::from(gap), wanted.0, asked).1,
            };
            if let Some(Fit::Beside(width)) = fits { width } else { layout.area(region).min }
        };
        let mut floats = Vec::new();
        let mut side = |region: Region, drawn: Vec<Drawn>, fit: Option<Fit>, window: &mut Window, cx: &mut Context<Self>| -> Option<Div> {
            let area = layout.area(region);
            if drawn.is_empty() {
                return None;
            }
            let name = region.name();
            let scroll = self.sides[usize::from(region == Region::Right)].clone();
            if area.overlay {
                floats.push(
                    div()
                        .absolute()
                        .top_0()
                        .bottom(inset)
                        .when(region == Region::Left, |this| this.left(inset))
                        .when(region == Region::Right, |this| this.right(inset))
                        .w(px(own_width(layout, region, cx).min(room)))
                        .p(inset)
                        .bg(floating.fill)
                        .rounded(floating.radius)
                        .shadow(vec![floating.shadow.clone()])
                        .child(column(name, gap, drawn, &scroll, cx).size_full()),
                );
                return None;
            }
            let Some(Fit::Beside(width)) = fit else { return None };
            columns.borrow_mut().push(scroll.clone());
            let edge = if region == Region::Left { HandleEdge::Trailing } else { HandleEdge::Leading };
            let drawn = div()
                .flex_none()
                .w(px(width))
                // The left column, like the header, sits on the canvas;
                // a hairline on its inner edge sets it apart.
                .when(region == Region::Left, |column| column.pr(gap).border_r_1().border_color(hairline))
                .when(region == Region::Right, |column| column.pl(gap).border_l_1().border_color(hairline))
                .child(column(name, gap, drawn, &scroll, cx).size_full());
            Some(match area.resizable {
                true => panes::with_handle(Fitted { pane: panes::of_the_frame(region, area), size: width, most: most(region) }, edge, drawn, window, cx),
                false => drawn,
            })
        };
        // A folded column's components join the content's: the left's
        // before them, the right's after.
        let left = match left_fit {
            Some(Fit::Folded) => {
                content.splice(0..0, left);
                None
            }
            fit => side(Region::Left, left, fit, window, cx),
        };
        let right = match right_fit {
            Some(Fit::Folded) => {
                content.extend(right);
                None
            }
            fit => side(Region::Right, right, fit, window, cx),
        };
        self.pet_place.columns.borrow_mut().push(self.content.clone());
        middle
            .children(left)
            .child(column("content", gap, content, &self.content, cx).flex_1().min_w_0())
            .children(right)
            .children(floats)
    }

    /// Another loop was opened: it stands at the top, so the page is shown from there.
    fn show_the_opened(&mut self, cx: &App) {
        let opened = crate::follow::opened(cx);
        if opened.is_some() && opened != self.opened {
            self.content.set_offset(point(px(0.), px(0.)));
        }
        self.opened = opened;
    }

    /// On the page of a run, keep the content at its end when the person left
    /// it there, so what comes next is seen as it is written. Scrolled up, it
    /// stays where it is. Asked before each drawing: the handle still holds
    /// the place, and the length, of the drawing before.
    fn stay_at_the_end(&mut self, cx: &App) {
        let page = cx.global::<CurrentSource>().0.name.clone();
        let was_drawn = self.drawn == page;
        let on_a_run = *page == *RUN_PAGE;
        self.drawn = page;
        // (`offset` goes from 0 at the top down to minus `max_offset` at the end.)
        let left_below = self.content.max_offset().y + self.content.offset().y;
        if was_drawn && on_a_run && left_below < AT_THE_END {
            self.content.scroll_to_bottom();
        }
    }
}

/// How wide the column in `region` wants to be: as the person dragged it,
/// or as laid out. A width dragged in another theme's frame is held to this
/// one's bounds.
fn own_width(layout: &Layout, region: Region, cx: &App) -> f32 {
    let area = layout.area(region);
    match area.resizable {
        true => panes::of_the_frame(region, area).wants(panes::own_size(region.name(), cx), 0.),
        false => area.size,
    }
}

/// While `dry --check` lays a page out at a size, or a picture of it is
/// taken (`picture.rs`): the window is taken to be `width` across and
/// `height` down, and every element drawn records its box here, so the check
/// can see what leaves the canvas. Absent otherwise.
#[derive(Default)]
pub struct Probe {
    pub width: f32,
    pub height: f32,
    /// Each element's id, and its box in the window.
    pub boxes: Vec<(String, Bounds<Pixels>)>,
    /// The boxes of the columns and rows elements are drawn in: each
    /// element must lie inside one of them.
    pub holders: Vec<Bounds<Pixels>>,
    /// The box of the pet's lane, when it is shown: no holder reaches it.
    pub lane: Option<Bounds<Pixels>>,
    /// The boxes of what is drawn over the page (the command palette):
    /// what is in one must lie inside it, and it may lie over a lane.
    pub over: Vec<Bounds<Pixels>>,
    /// How far up the page is drawn, in px: a page longer than the window
    /// is pictured a window's height at a time.
    pub up: f32,
    /// Every column is laid out from its top, however far it is scrolled.
    pub whole: bool,
    /// What a press opens is drawn open, so the check sees what is in it.
    pub opens: bool,
    /// What has too little room, in words: a box to type in too narrow for its value, a control over the words
    /// beside it.
    pub cramped: Vec<String>,
    /// How far each column scrolls, while `whole`.
    pub columns: Vec<ScrollHandle>,
}

impl Probe {
    /// The window taken to be `width` by `height`.
    pub fn of(width: f32, height: f32) -> Probe {
        Probe { width, height, ..Probe::default() }
    }
}

impl Global for Probe {}

/// Whether what a press opens is drawn open now, pressed or not: only for `dry --check`.
pub fn opens_all(cx: &App) -> bool {
    cx.try_global::<Probe>().is_some_and(|probe| probe.opens)
}

/// How far up the page is drawn: nothing, but for a picture of a long one.
fn up(cx: &App) -> Pixels {
    cx.try_global::<Probe>().map_or(px(0.), |probe| px(probe.up))
}

/// Whether the frame folded a column into the content in the drawing
/// under way: the window is too narrow for the columns side by side
/// (`Layout::fit`). Set by the main view before it draws its columns.
pub struct Folded(pub bool);

impl Global for Folded {}

/// The page as one GPUI global, as the look is: every view reads it.
pub struct CurrentPage(pub Page);

impl Global for CurrentPage {}

/// The page shown: the preferences pick it, and each reload reads it.
pub struct CurrentSource(pub Arc<Source>);

impl Global for CurrentSource {}

/// Every object, component and page there is, and the names of the saved
/// pages with a change waiting to be confirmed. Each reload reads them.
pub struct CurrentUi {
    pub ui: Ui,
    pub pending: Vec<crate::state::Pending>,
}

impl Global for CurrentUi {}

/// The page asked for at the start (`--page`, `?page=`), shown instead of
/// the one the preferences pick; `None` once a page is picked.
pub struct Asked(pub Option<Arc<Source>>);

impl Global for Asked {}

/// That page with the records in it, made again whenever state is read.
pub struct CurrentSkeleton(pub Rc<Skeleton>);

impl Global for CurrentSkeleton {}

/// The main page's view. It keeps what components keep between frames (an
/// input's text, cursor and selection), by id.
#[derive(Default)]
pub struct Main {
    kept: Typed,
    /// Where a pet that walks behind the page lives: written as the page is
    /// laid out.
    pet_place: Place,
    /// How far the content column is scrolled.
    // (`ScrollHandle`: the column writes its place in it, and reads it back.)
    content: ScrollHandle,
    /// And the left column's and the right one's.
    sides: [ScrollHandle; 2],
    /// The loop that was open on the super agent's page in the drawing before.
    opened: Option<String>,
    /// The page drawn last, by name.
    drawn: Words,
}

/// The page that shows an instance's run, which grows at its end.
const RUN_PAGE: &str = "instance";

/// How near its end a column counts as at it: less than a line.
const AT_THE_END: Pixels = px(8.);

/// All the window shows, back to front: the glass, a pet with no lane, the
/// page, a pet's lane in the room the page leaves at the canvas's foot, and
/// the command palette. They sit side by side because a pet moves all the
/// time: the glass and the page are drawn again only when something in them
/// changes, not at every step of the cat or the train.
pub struct Stage {
    glass: Entity<Backdrop>,
    main: Entity<Main>,
    pet: Option<Entity<PetView>>,
    /// Where the page has room for a pet that walks behind it.
    place: Place,
}

impl Stage {
    pub fn new(cx: &mut Context<Stage>) -> Stage {
        let place = Place::default();
        let main = cx.new(|cx| {
            // The frame says what the chats do, at each moment.
            cx.observe_global::<crate::chat::ink::Working>(|_, cx| cx.notify()).detach();
            Main { pet_place: place.clone(), ..Main::default() }
        });
        cx.observe_global::<crate::voice::Listening>(|_, cx| cx.notify()).detach();
        Stage { glass: cx.new(|_| Backdrop), main, pet: None, place }
    }

    /// Keep the picked pet alive: through a change of anything else, and of
    /// its own file, it goes on from where it is. One no longer picked is
    /// let go of, and its hooks with it.
    fn keep_pet(&mut self, cx: &mut Context<Self>) {
        let Some(picked) = cx.global::<CurrentPet>().0.clone() else {
            self.pet = None;
            return;
        };
        // A cat and a land share nothing to go on from.
        let has_lane = picked.lane().is_some();
        if self.pet.as_ref().is_some_and(|pet| pet.read(cx).pet().lane().is_some() != has_lane) {
            self.pet = None;
        }
        let place = (!has_lane).then(|| self.place.clone());
        let pet = self.pet.get_or_insert_with(|| cx.new(|_| PetView::new(picked.clone(), place))).clone();
        let reactions = cx.global::<CurrentReactions>().0;
        pet.update(cx, |pet, cx| {
            if !Arc::ptr_eq(pet.pet(), &picked) {
                pet.become_pet(picked);
            }
            pet.attach(reactions, cx);
        });
    }
}

impl Render for Stage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::motion::keep_up(cx);
        self.keep_pet(cx);
        let look = &cx.global::<bridge::CurrentLook>().0;
        // Inside the canvas's rim, in its corners.
        let inside = px(look.size(id::SPACE_MARGIN)) + px(1.);
        let round = px(look.size(id::RADIUS_LG)) - px(1.);
        let (across, down) = self::room(window, cx);
        let has_lane = cx.global::<CurrentPet>().0.as_ref().is_some_and(|pet| pet.lane().is_some());
        // (Its canvas covers the window, and it paints in its place there.)
        let behind = self.pet.clone().filter(|_| !has_lane).map(|pet| div().absolute().inset_0().child(pet));
        let lane = self.pet.clone().zip(lane(window, cx)).map(|(pet, height)| {
            pet.update(cx, |pet, _| pet.round = round);
            let probe = cx.has_global::<Probe>().then(|| gpui::canvas(|bounds, _, cx| cx.global_mut::<Probe>().lane = Some(bounds), |_, _, _, _| {}).absolute().inset_0());
            let covered = covered(window);
            let top = covered.top + down - inside - px(height) - up(cx);
            div().absolute().left(covered.left + inside).top(top).w((across - inside * 2.).max(px(0.))).h(px(height)).child(pet).children(probe)
        });
        // The command palette, while it is open: over everything, in the
        // room the window has (`room`), so it is placed as the page is.
        let covered = covered(window);
        let palette = crate::palette::overlay::open_one(cx).map(|palette| div().absolute().left(covered.left).top(covered.top).w(across).h(down).child(palette));
        let margin = px(look_margin(cx));
        let listening = crate::voice::mark(cx).map(|mark| div().absolute().bottom(margin * 2.).right(margin * 2.).child(mark));
        // A move of the pointer anywhere is the person's, while anyone asks.
        let moves = events::is_heard(cx).then(|| {
            gpui::canvas(
                |_, _, _| {},
                |_, _, window, _| {
                    window.on_mouse_event(|_: &gpui::MouseMoveEvent, phase, _, cx| {
                        if phase == gpui::DispatchPhase::Capture {
                            events::person(false, cx);
                        }
                    });
                },
            )
            .absolute()
            .size_0()
        });
        let whole = || StyleRefinement::default().absolute().inset_0().size_full();
        let stage = div().size_full().relative().child(self.glass.clone().cached(whole())).children(behind).child(self.main.clone().cached(whole())).children(lane);
        // The live preview of a chat's app is a page of its own over this one, where its pane was drawn.
        #[cfg(target_family = "wasm")]
        let stage = stage.child(crate::web::preview::laid(palette.is_some()));
        stage.children(listening).children(palette).children(moves)
    }
}

/// How far the canvas is in from the window.
fn look_margin(cx: &App) -> f32 {
    cx.global::<bridge::CurrentLook>().0.size(id::SPACE_MARGIN)
}

/// The work canvas's place in the window: in from its edges by a margin.
fn work_canvas(across: Pixels, down: Pixels, margin: Pixels, window: &Window, cx: &App) -> Div {
    let covered = covered(window);
    v_flex()
        .absolute()
        .top(covered.top + margin - up(cx))
        .left(covered.left + margin)
        .w((across - margin * 2.).max(px(0.)))
        .h((down - margin * 2.).max(px(0.)))
}

/// The shadow under what floats.
fn shadow(look: &Look) -> BoxShadow {
    BoxShadow {
        color: hsla(look.color(id::COLOR_SHADOW)),
        offset: point(px(0.), px(8.)),
        blur_radius: px(24.),
        spread_radius: px(0.),
        inset: false,
    }
}

/// How strong the light round the canvas is, and the light that falls on it:
/// enough to lift it off the ground, too little to colour what is read on it.
const HALO: f32 = 0.85;
const FALLS: f32 = 0.16;

/// The light on the canvas: a sheen down from its top edge, and a wide soft
/// pool of `glow` in its top left corner. (The toolkit has no round gradient;
/// the shadow of a small box, blurred far wider than the box, is one.)
fn light(glow: gpui::Hsla, highlight: gpui::Hsla, radius: Pixels) -> Div {
    let sheen = gpui::linear_gradient(180., gpui::linear_color_stop(highlight.opacity(0.2), 0.), gpui::linear_color_stop(highlight.opacity(0.), 1.));
    // The edge the light comes over: brightest near the left, gone at both ends.
    let fades = |from: f32, to: f32| div().h_full().bg(gpui::linear_gradient(90., gpui::linear_color_stop(glow.opacity(from), 0.), gpui::linear_color_stop(glow.opacity(to), 1.)));
    let rim = div().flex().absolute().top_0().left(radius).right(radius).h(px(1.)).child(fades(0., 0.8).w(gpui::relative(0.3))).child(fades(0.8, 0.).w(gpui::relative(0.7)));
    let pool = BoxShadow { color: glow.opacity(FALLS), offset: point(px(0.), px(0.)), blur_radius: px(220.), spread_radius: px(120.), inset: false };
    div()
        .absolute()
        .inset(px(1.))
        .rounded(radius)
        .overflow_hidden()
        .child(div().absolute().top_0().left_0().right_0().h(gpui::relative(0.45)).rounded_t(radius).bg(sheen))
        .child(rim)
        .child(div().absolute().top(px(-60.)).left(px(80.)).w(px(240.)).h(px(40.)).rounded_full().shadow(vec![pool]))
}

/// What lies behind the page and a pet: the body colour, the theme's
/// picture, and the work canvas's glass.
struct Backdrop;

impl Render for Backdrop {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let background = cx.try_global::<CurrentBackground>().and_then(|current| current.0.clone());
        let look = &cx.global::<bridge::CurrentLook>().0;
        let body = hsla(look.color(id::COLOR_BACKGROUND_BODY));
        let margin = px(look.size(id::SPACE_MARGIN));
        let glass = Glass {
            background: background.clone(),
            body,
            tint: hsla(look.color(id::COLOR_GLASS)),
            edge: hsla(look.color(id::COLOR_GLASS_EDGE)),
            radius: px(look.size(id::RADIUS_LG)),
        };
        // The canvas floats: one soft shadow under it, nothing under what sits on it.
        let shadow = shadow(look);
        // With no picture behind it there is light instead: a thin halo
        // round the canvas, and the same light falling on its top corner.
        let glow = background.is_none().then(|| hsla(look.color(id::COLOR_GLOW)));
        let halo = glow.map(|glow| BoxShadow { color: glow.opacity(HALO), offset: point(px(0.), px(-2.)), blur_radius: margin * 2., spread_radius: px(0.), inset: false });
        let falls = glow.map(|glow| light(glow, hsla(look.color(id::COLOR_HIGHLIGHT)), glass.radius));
        // The picture, filling the window. No picture (none made yet, or the
        // look has none): no layer, and the body colour shows.
        let picture = background.map(|background| {
            gpui::canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let fitted = background.bounds(window.viewport_size());
                    if let Err(problem) = window.paint_image(bounds, fitted, Corners::default(), background.sharp.clone(), 0, false) {
                        crate::report(&format!("picture {}: not drawn: {problem}", background.picture));
                    }
                },
            )
            .absolute()
            .inset_0()
        });
        let (across, down) = self::room(window, cx);
        let canvas = work_canvas(across, down, margin, window, cx)
            .rounded(glass.radius)
            .shadow([shadow].into_iter().chain(halo).collect())
            .child(gpui::canvas(|_, _, _| {}, move |bounds, _, window, _| glass.paint(bounds, window)).absolute().inset_0())
            .children(falls);
        div().size_full().relative().bg(body).children(picture).child(canvas)
    }
}

impl Render for Main {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(target_family = "wasm")]
        crate::web::preview::forget(cx);
        self.stay_at_the_end(cx);
        self.show_the_opened(cx);
        let page = cx.global::<CurrentPage>().0.clone();
        let look = &cx.global::<bridge::CurrentLook>().0;
        let margin = px(look.size(id::SPACE_MARGIN));
        // The content's inset and the canvas's corners also set a card's
        // corners (`glass::card_radius`), so the two stay concentric.
        let inset = px(look.size(id::SPACE_INSET_LG));
        let gap = px(look.size(id::SPACE_GAP_LG));
        // What a column that floats over the content sits on.
        let floating = Floating {
            fill: hsla(look.color(id::COLOR_BACKGROUND_SURFACE)),
            radius: px(look.size(id::RADIUS_MD)),
            shadow: shadow(look),
        };

        // What the columns have across: the window, less the canvas's
        // margins and the columns' insets. Read every frame, so the frame
        // follows the window as it is resized.
        let (across, down) = self::room(window, cx);
        let room = f32::from(across - margin * 2. - inset * 2.).max(0.);

        let layout = frame(cx);
        // Whether each column folds into the content decides how what the
        // frame shows there is laid out: down the column, or across.
        let skeleton = cx.global::<CurrentSkeleton>().0.clone();
        let has = |region: Region| !layout.area(region).shows.is_empty() || skeleton.in_region(region).next().is_some() || page.in_region(region).next().is_some();
        let beside = |region: Region| (has(region) && !layout.area(region).overlay).then(|| own_width(layout, region, cx));
        let folded = layout.fit(room, f32::from(gap), beside(Region::Left), beside(Region::Right));
        // What sits in the content is told, before it is drawn: the
        // workspace shows one pane at a time in a window this narrow.
        cx.set_global(Folded(folded.0 == Some(Fit::Folded) || folded.1 == Some(Fit::Folded)));
        let header = self.draw(&page, Region::Header, true, window, cx);
        let left = self.draw(&page, Region::Left, folded.0 == Some(Fit::Folded), window, cx);
        let content = self.draw(&page, Region::Content, false, window, cx);
        let right = self.draw(&page, Region::Right, folded.1 == Some(Fit::Folded), window, cx);
        let footer = self.draw(&page, Region::Footer, true, window, cx);
        self.kept.keep_only(&page);

        let lane = lane(window, cx);
        let canvas = work_canvas(across, down, margin, window, cx)
            .child(row(layout.header.size, inset, gap, header, cx))
            // The header sits straight on the canvas, and nothing but room
            // sets it apart: the columns' hairlines are lines enough.
            .child(div().flex_none().h(gap))
            .child(self.columns([left, content, right], room, inset, gap, &floating, window, cx))
            .children((!footer.is_empty()).then(|| row(layout.footer.size, inset, gap, footer, cx)))
            // Room for a pet's lane, inside the rim: the stage draws it there.
            .children(lane.map(|height| div().flex_none().h(px(height + 1.))));

        div().size_full().relative().in_style(&style(text::BODY, cx)).child(canvas)
    }
}

impl Main {
    /// What sits in `region`, drawn, in order: the skeleton's elements, then
    /// the components placed there. A component the app cannot draw was noted when the page was read, and is left out.
    /// What the frame shows of the app's own there (`frame`) comes first in
    /// a column and last in a row (the header's right end). `across`: it is
    /// laid side by side (a row, or a column folded into the content).
    fn draw(&mut self, page: &Page, region: Region, across: bool, window: &mut Window, cx: &mut Context<Self>) -> Vec<Drawn> {
        let skeleton = cx.global::<CurrentSkeleton>().0.clone();
        let mut drawn: Vec<Drawn> =
            skeleton.in_region(region).map(|node| Drawn { element: elements::draw(node, &mut self.kept, window, cx), fills: elements::fills(node, cx) }).collect();
        // A placed component arrives as an element does: in a column it fills
        // the width it is given, and may narrow so its words wrap.
        let in_column = !matches!(region, Region::Header | Region::Footer);
        drawn.extend(page.in_region(region).filter_map(|placed| {
            let component = components::find(&placed.component).ok()?.draw(placed, &mut self.kept, window, cx).ok()?;
            let probe = cx.has_global::<Probe>().then(|| {
                let id = format!("{} ({})", placed.id, placed.component);
                gpui::canvas(move |bounds, _, cx| cx.global_mut::<Probe>().boxes.push((id, bounds)), |_, _, _, _| {}).absolute().inset_0()
            });
            Some(Drawn::from(div().relative().when(in_column, |whole| whole.w_full().min_w_0()).child(component).children(probe).into_any_element()))
        }));
        let own = crate::frame::draw(frame(cx).area(region).shows, across, &mut self.kept, window, cx).into_iter().map(Drawn::from);
        match region {
            Region::Header | Region::Footer => drawn.extend(own),
            _ => drop(drawn.splice(0..0, own)),
        }
        drawn
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_columns_are_as_tall_as_the_canvas_leaves() {
        let look = dry_core::Look::new(vec![dry_core::Theme::default_theme()]);
        let empty = Page::default();
        let bare = Skeleton { name: "bare".into(), nodes: Vec::new() };
        // 860 less 12 above and below, less the 44 header, less 16 at the bottom.
        assert_eq!(column_height(px(860.), &look, &bare, &empty, None), px(776.));
        // A window shorter than all that: nothing, not a negative height.
        assert_eq!(column_height(px(50.), &look, &bare, &empty, None), px(0.));
        // A footer takes its row from the columns; an empty one takes none.
        let footed = Page {
            components: vec![dry_core::Placed {
                id: "status".to_string(),
                component: "tag".to_string(),
                data: Vec::new(),
                region: dry_core::Region::Footer,
            }],
            notes: Vec::new(),
        };
        assert_eq!(column_height(px(860.), &look, &bare, &footed, None), px(732.));
        // So does a pet's lane.
        assert_eq!(column_height(px(860.), &look, &bare, &empty, Some(80.)), px(696.));
        // The lane gives way before the columns have less than they need:
        // 404 leaves them 240 beside it, 403 does not, so they get it all.
        assert_eq!(column_height(px(404.), &look, &bare, &empty, Some(80.)), px(240.));
        assert_eq!(column_height(px(403.), &look, &bare, &empty, Some(80.)), px(319.));
    }
}
