//! The elements: what the skeleton is made of, each drawn by the component
//! library. `ui/elements/` says what each one takes; the build makes
//! `Element` from it, so one added there and not drawn here does not
//! compile. Nothing here has a colour or a measure: the library reads them
//! from our theme (bridge.rs), so every button is the same button.
//!
//! What is done to one (a box ticked, a tab picked, words typed) is kept by
//! its id, in `Typed`, from one frame to the next. It is not saved yet: the
//! next start begins as the page says.

use std::sync::Arc;
use std::time::Duration;

use chrono::Timelike as _;

use dry_core::ui::chart::{self, Chart};
use dry_core::ui::reply::{Picture, cells};
use dry_core::ui::{AlertLook, ButtonLook, Call, CardLook, Change, ChartLook, Element, InputLook, LabelLook, Measure, Node, NotificationLook, PageTitleLook, PickLook, Part, Size, TagLook, TerminalLook, ThemeParts, TileLook, Words, icon, measure, pane, word};
use dry_core::{Region, id as token};
use gpui::prelude::FluentBuilder;
use gpui::{AnyElement, App, AppContext, Context, Div, Entity, InteractiveElement, IntoElement, Keystroke, ParentElement, Pixels, Render, SharedString, StatefulInteractiveElement, Styled, StyledImage as _, Task, Window, div, px, relative};
use gpui_component::accordion::Accordion;
use gpui_component::alert::Alert;
use gpui_component::avatar::Avatar;
use gpui_component::badge::Badge;
use gpui_component::breadcrumb::{Breadcrumb, BreadcrumbItem};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::checkbox::Checkbox;
use gpui_component::clipboard::Clipboard;
use gpui_component::calendar::Date;
use gpui_component::collapsible::Collapsible;
use gpui_component::color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState};
use gpui_component::command::{Command, CommandItem, CommandState};
use gpui_component::ActiveTheme as _;
use gpui_component::date_picker::{DatePicker, DatePickerEvent, DatePickerState};
use gpui_component::description_list::DescriptionList;
use gpui_component::empty::{Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyTitle};
use gpui_component::form::{field, v_form};
use gpui_component::group_box::{GroupBox, GroupBoxVariants};
use gpui_component::hover_card::HoverCard;
use gpui_component::input::{Editor, EditorState, Input, InputEvent, InputState, NumberInput};
use gpui_component::kbd::Kbd;
use gpui_component::label::Label;
use gpui_component::link::Link;
use gpui_component::menu::{DropdownMenu, PopupMenuItem};
use gpui_component::notification::{Notification, NotificationType};
use gpui_component::pagination::Pagination;
use gpui_component::popover::Popover;
use gpui_component::progress::Progress;
use gpui_component::radio::RadioGroup;
use gpui_component::rating::Rating;
use gpui_component::resizable::HandleEdge;
use gpui_component::select::{SearchableVec, Select, SelectEvent, SelectItem, SelectState};
use gpui_component::separator::Separator;
use gpui_component::shimmer::ShimmerText;
use gpui_component::skeleton::Skeleton;
use gpui_component::slider::{Slider, SliderState};
use gpui_component::spinner::Spinner;
use gpui_component::stepper::{Stepper, StepperItem};
use gpui_component::switch::Switch;
use gpui_component::tab::{Tab, TabBar};
use gpui_component::table::{Table, TableBody, TableCell, TableHead, TableHeader, TableRow};
use gpui_component::tag::Tag;
use gpui_component::tooltip::Tooltip;
use gpui_component::{IndexPath, Disableable as _, Selectable as _, Sizable, WindowExt, h_flex, v_flex};

use crate::bridge::{self, CurrentLook, hsla};
use crate::frame;
use crate::glass;
use crate::panes;
use crate::tasks::{map, signs};
use crate::text::{self, InStyle as _, TextStyle, style};
use crate::view::{CurrentSource, CurrentUi, Folded, Probe};
use crate::components::{Typed, arrive};

// The icons the elements below draw, built into the app. (The library's own
// set is not: a browser would fetch each one from another site.) An icon
// left out of this list is a gap on the screen, which the gallery shows.
gpui_kit_assets::icon_assets!(pub Icons, [
    Activity, ArrowLeft, ArrowUp, Bot, Calendar, Cat, Columns2, Cpu, Database, FileText, Keyboard, LayoutDashboard, MessageSquare, Palette, Server, Settings2, ShieldCheck, Smartphone, Sparkles, Terminal, Type,
    Check, ChevronDown, Eye, ChevronLeft, ChevronRight, ChevronUp, CircleCheck, CircleX, Close, Copy, Ear, EarOff, Ellipsis, File, Folder, Inbox, Info, Loader,
    Mic, MicOff, Minus, PanelBottom, PanelBottomOpen, PanelLeftClose, PanelLeftOpen, Plus, RotateCcw, Search, Square, Star, StarFill, TriangleAlert, Volume2, VolumeX,
]);

/// Draw one element of the skeleton. Every element comes through here, so
/// every one arrives the same way.
pub fn draw(node: &Node, kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let mut own = kept.unheard();
    let kept = if dry_core::ui::reply::is_kept(&node.id) { &mut own } else { kept };
    // In a column an element has the column's width to fill; in a row (the
    // header, the footer) it sits beside others, as wide as it makes itself.
    let in_column = !matches!(node.region, Region::Header | Region::Footer);
    // Around it, not on it: arriving moves and fades this box, and the
    // element inside stays the library's own.
    // While the check lays the page out, the box records where it landed.
    let probe = cx.has_global::<Probe>().then(|| {
        let id = probed(node);
        gpui::canvas(move |bounds, _, cx| cx.global_mut::<Probe>().boxes.push((id, bounds)), |_, _, _, _| {}).absolute().inset_0()
    });
    // One that fills is stretched to the height its column gives this box
    // (`view::column`); every other keeps its own, centred.
    let fills = fills(node, cx);
    arrive(h_flex().relative().when(in_column, |whole| whole.w_full()).when(fills, |whole| whole.items_stretch()).child(library(node, kept, window, cx)).children(probe), &node.id, cx)
}

/// Whether `node` takes the height its column has left, where every other
/// element is as high as what it shows: a terminal with the look `fill`,
/// and the workspace, whose panes share that height.
/// The column gives it that height (`view::column`), so this holds only
/// for an element straight in a column; one held by another (in a card)
/// has no height to take, and is its own least.
pub fn fills(node: &Node, cx: &App) -> bool {
    // (In a window with one column the page scrolls as one.)
    if matches!(node.element, Element::Beside { .. }) {
        return !map::is_folded(cx);
    }
    matches!(node.element, Element::Terminal { look: TerminalLook::Fill, .. } | Element::Workspace { .. } | Element::Chat | Element::Agents)
}

/// The library's own element for this one. Each is drawn by a function of
/// its own: elements sit inside elements, so this calls itself, and a
/// browser gives the app little room (its stack) to do that in.
fn library(node: &Node, kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    // A copy is cheap: its words and what it holds are shared.
    let id = shown(node.id.clone());
    match node.element.clone() {
        Element::Accordion { holds } => accordion(id, &holds, kept, window, cx),
        Element::ActionLine { name, about, keys, state, picked, call } => action_line(id, shown(name), about.map(shown), keys.map(shown), state.as_deref(), picked.is_some(), call, kept, cx),
        Element::Alert { text, title, look } => alert(id, shown(text), title.map(shown), themed(look, AlertLook::THEMES, "alert", AlertLook::named, cx)),
        Element::Amount { name, about, number, share, within, look } => signs::amount(id, shown(name), about.map(shown), number.map(shown), share.as_deref().and_then(percent), within.is_some(), look, cx),
        Element::Avatar { name, size } => avatar(shown(name), size),
        Element::Badge { count, holds } => badge(count, &holds, kept, window, cx),
        Element::Beside { holds } => map::beside(&node.id, &holds, kept, window, cx),
        Element::Breadcrumb => breadcrumb(kept, cx),
        Element::Button { label, call, say, look, size } => {
            let presses = Presses { call, say: say.map(shown) };
            button(id, shown(label), presses, themed(look, ButtonLook::THEMES, "button", ButtonLook::named, cx), size, kept, cx)
        }
        Element::Card { title, look, holds } => card(title.map(shown), themed(look, CardLook::THEMES, "card", CardLook::named, cx), &holds, kept, window, cx),
        Element::Change { value } => change(&value, kept, window, cx),
        Element::Checkbox { label, on } => checkbox(id, shown(label), on, kept, cx),
        Element::Clock => clock(id, kept, cx),
        Element::Clipboard { text } => clipboard(id, shown(text)),
        Element::Collapsible { title, open, holds } => collapsible(id, shown(title), open, &holds, kept, window, cx),
        Element::Columns { holds } => columns(&node.id, &holds, kept, window, cx),
        Element::ColorPicker { label, value } => color_picker(id, label.map(shown), value.as_deref(), kept, window, cx),
        Element::Command { hint, holds } => command(id, hint.map(shown), holds, kept, window, cx),
        Element::DescriptionList { holds } => description_list(&holds, kept, window, cx),
        Element::Dialog { text, title, holds } => dialog(id, shown(text.clone()), shown(title.unwrap_or(text)), holds, kept),
        Element::Empty { title, about, holds } => empty(shown(title), about.map(shown), &holds, kept, window, cx),
        Element::ChangedLines { lines, numbers } => changed_lines(&lines, numbers.as_deref(), cx),
        Element::FolderPicker { hint, value } => folder_picker(id, hint.map(shown), value.map(shown), kept, window, cx),
        Element::Form { object, button, holds } => form(id, object, button.map(shown), &holds, kept, window, cx),
        Element::Grid { holds } => grid(&holds, kept, window, cx),
        Element::HoverCard { text, holds } => hover_card(id, shown(text), holds, kept),
        Element::Image { source, about } => image(id, &source, about.map(shown), kept, window, cx),
        Element::Input { hint, value, look: InputLook::Line } => input(id, hint.map(shown), value.map(shown), kept, window, cx),
        Element::Input { hint, value, look: InputLook::Lines } => lines(id, hint.map(shown), value.map(shown), kept, window, cx),
        Element::Input { hint, value, look: InputLook::Number } => number_box(&input_state(&id, hint.map(shown), value.map(shown), kept, window, cx).0),
        Element::Input { hint, value, look: InputLook::Date } => day_box(&day_state(&id, value.map(shown), kept, window, cx).0, hint.map(shown), cx),
        Element::Kbd { keys } => kbd(shown(keys), cx),
        Element::Label { text, about, state, look } => label(&id, shown(text), about.map(shown), state.as_deref(), themed(look, LabelLook::THEMES, "label", LabelLook::named, cx), cx),
        Element::Link { text, address } => link(id, shown(text), shown(address)),
        Element::Map { holds } => map::map(&id, &holds, kept, window, cx),
        Element::Menu { label, holds } => menu(id, shown(label), holds, kept),
        Element::Notification { label, message, title, look } => {
            notification(id, shown(label), shown(message), title.map(shown), themed(look, NotificationLook::THEMES, "notification", NotificationLook::named, cx))
        }
        Element::PageTitle { about, look } => page_title(id, about.map(shown), themed(look, PageTitleLook::THEMES, "page-title", PageTitleLook::named, cx), cx),
        Element::Palette { hint } => palette(id, hint.map(shown), kept, cx),
        Element::Pagination { pages } => pagination(id, pages, kept, cx),
        Element::Pick { text, about, sign, fold, deep, open, call, look } => {
            let deep = deep.and_then(|deep| deep.parse().ok()).unwrap_or_default();
            let said = signs::Said { text: shown(text), about: about.map(shown), sign: sign.as_deref().map(str::to_string), fold: fold.map(|fold| &*fold == "open"), deep, is_open: open.is_some() };
            signs::pick(id, said, look, call, kept, cx)
        }
        // Only a map puts it in its place; anywhere else it is a map of its own.
        Element::Place { .. } => map::map(&id, std::slice::from_ref(node), kept, window, cx),
        Element::Popover { text, holds } => popover(id, shown(text), holds, kept),
        Element::Progress { percent } => progress(id, percent),
        Element::Qr { link } => qr(id, shown(link)),
        Element::Radio { label, value, holds } => radio(id, label.map(shown), value.as_deref(), &holds, kept, cx),
        Element::Rating { stars, label } => rating(id, stars, label.map(shown), kept, cx),
        Element::Row { holds } => row(&holds, kept, window, cx),
        Element::Select { value, label, holds } => select(id, value.map(shown), label.map(shown), &holds, kept, window, cx),
        Element::Separator => separator(),
        Element::Setting { title, about, holds } => setting(&id, shown(title), about.map(shown), &holds, kept, window, cx),
        Element::Sheet { text, title, holds } => sheet(id, shown(text.clone()), shown(title.unwrap_or(text)), holds, kept),
        Element::Shimmer { text } => shimmer(id, shown(text)),
        Element::Skeleton => skeleton(),
        Element::Slider { label, min, max, step, value } => slider(id, shown(label), Range { min, max, step, value }, kept, cx),
        Element::StatusLine { name, about, state, open, call } => status_line(id, shown(name), about.map(shown), &state, open.is_some(), call, kept, cx),
        Element::Spinner { size } => spinner(size),
        Element::Stepper { label, value, holds } => stepper(id, label.map(shown), value.as_deref(), &holds, kept, cx),
        Element::Switch { label, on } => switch(id, label.map(shown), on, kept, cx),
        Element::Tab { holds } => tab(id, &holds, kept, window, cx),
        Element::Chart { columns, look, holds } => chart(id, &columns, themed(look, ChartLook::THEMES, "chart", ChartLook::named, cx), &holds, window, cx),
        Element::Table { columns, holds } => table(id, &columns, &holds, cx),
        Element::Tag { text, look, size } => tag(shown(text), themed(look, TagLook::THEMES, "tag", TagLook::named, cx), size),
        Element::Tile { name, about, icon, state, meter, open, call, look } => {
            let said = Said { name: shown(name), about: about.map(shown), icon, state: state.as_deref().map(str::to_string), meter: meter.as_deref().and_then(percent), open: open.is_some() };
            tile(id, said, themed(look, TileLook::THEMES, "tile", TileLook::named, cx) == TileLook::Figure, call, kept, cx)
        }
        // Not `themed`: how high a terminal is, is its page's to say, not a theme's.
        Element::Terminal { id: which, look } => terminal(id, shown(which), look, kept, cx),
        Element::Tooltip { text, holds } => tooltip(id, shown(text), &holds, kept, window, cx),
        Element::Models => crate::models::page::draw(&id, kept, cx),
        Element::AddModel => crate::models::add::draw(&id, kept, cx),
        Element::ModelChip => crate::models::chip::draw(cx),
        Element::Wallpaper => crate::wallpaper::pick::draw(&id, kept, cx),
        Element::Workspace { layout } => workspace(id, layout.as_deref(), kept, window, cx),
        Element::Chat => crate::chat::draw(&id, kept, window, cx),
        Element::Agents => crate::agents::draw(&id, kept, window, cx),
        Element::QuestBox { hint, quest, item, question, button } => crate::quests::ask::draw(&id, crate::quests::ask::To { hint: hint.map(shown), quest, item, question, button: button.map(shown) }, kept, window, cx),
    }
}

/// One element drawn with no box of its own around it, for a holder that
/// places and measures it itself: the frame, for the lists it shows on
/// every page (`frame.rs`).
pub fn held(node: &Node, kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    library(node, kept, window, cx)
}

/// The look an element takes: the one its page named, or, when the page
/// named its first (the theme's), the one the shown theme's
/// `components.md` picks for it, if it picks one.
fn themed<L: Copy + PartialEq>(look: L, themes: L, element: &str, named: fn(&str) -> Option<L>, cx: &App) -> L {
    if look != themes {
        return look;
    }
    let theme = &cx.global::<bridge::CurrentLook>().0.current().name;
    ThemeParts::look(theme, element).and_then(named).unwrap_or(look)
}

/// Words, as GPUI draws them: the one place the two meet.
fn shown(words: Words) -> SharedString {
    SharedString::new(words)
}

/// Elements held by another, drawn.
pub fn inside(nodes: &[Node], kept: &mut Typed, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    nodes.iter().map(|node| library(node, kept, window, cx)).collect()
}

/// Elements held by another, one under the next, each as wide as it makes
/// itself.
pub fn stack(nodes: &[Node], kept: &mut Typed, window: &mut Window, cx: &mut App) -> Div {
    let drawn = inside(nodes, kept, window, cx);
    let rows = drawn.into_iter().zip(nodes).map(|(drawn, node)| measured(h_flex().w_full().child(drawn), std::slice::from_ref(node), cx));
    v_flex().w_full().gap(gap(cx)).children(rows)
}

/// How the check names a node: its id, and which element it is.
fn probed(node: &Node) -> String {
    let element = format!("{:?}", node.element);
    let kind = element.split([' ', '(', '{']).next().unwrap_or_default().to_lowercase();
    format!("{} ({kind})", node.id)
}

/// `holder`, whose children are `nodes` drawn, in order. While the check
/// lays the page out (`Probe`), each child's box is recorded under its
/// node's id; otherwise `holder` is as it was. Held elements are drawn
/// with no box of their own around them, so their holder reports them.
pub fn measured(holder: Div, nodes: &[Node], cx: &App) -> Div {
    if !cx.has_global::<Probe>() {
        return holder;
    }
    let ids: Vec<String> = nodes.iter().map(probed).collect();
    holder.on_children_prepainted(move |bounds, _, cx| {
        let probe = &mut cx.global_mut::<Probe>().boxes;
        probe.extend(ids.iter().cloned().zip(bounds));
    })
}

/// `holder`, of which the person must see at least `least` px across: while the check lays the page out, less
/// than that is out of place.
fn seen(holder: Div, id: String, least: f32, cx: &App) -> Div {
    let notes = cx.has_global::<Probe>().then(|| {
        gpui::canvas(
            move |bounds, _, cx| {
                let across = f32::from(bounds.size.width);
                if across < least - 0.5 {
                    cx.global_mut::<Probe>().cramped.push(format!("{id} is {across:.0} px wide, and needs {least:.0}"));
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    });
    holder.relative().children(notes)
}

/// The space between elements held by another.
pub fn gap(cx: &App) -> Pixels {
    px(cx.global::<CurrentLook>().0.size(token::SPACE_GAP_MD))
}

/// What holds words over the page (a dialog, a sheet), which are not in the
/// page's own box: all text's style (`view.rs`).
fn body_text(cx: &App) -> Div {
    div().in_style(&style(text::BODY, cx))
}

/// The size of the theme's body text: what a mark beside it is sized from.
pub fn body(cx: &App) -> Pixels {
    px(cx.global::<CurrentLook>().0.size(token::FONT_SIZE_BODY))
}

/// The words of each part.
fn words(parts: &[Part]) -> Vec<SharedString> {
    parts.iter().map(|part| shown(part.words.clone())).collect()
}

/// What is remembered for `id`; `start`, the first time.
fn remember<T: 'static>(kept: &mut Typed, id: &str, cx: &mut App, start: impl FnOnce() -> T) -> Entity<T> {
    kept.get_or_make(id, || cx.new(|_| start()))
}

/// Remember `now` instead, and draw the window again to show it.
fn set<T: 'static>(remembered: &Entity<T>, now: T, window: &mut Window, cx: &mut App) {
    remembered.update(cx, |value, _| *value = now);
    window.refresh();
}

/// Our size as the library's: the one place the two meet.
fn library_size(size: Size) -> gpui_component::Size {
    match size {
        Size::Small => gpui_component::Size::Small,
        Size::Medium => gpui_component::Size::Medium,
        Size::Large => gpui_component::Size::Large,
    }
}

// The elements, in name order.

fn accordion(id: SharedString, holds: &[Part], kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let open = remember(kept, &id, cx, || Some(0));
    let now = *open.read(cx);
    let mut accordion = Accordion::new(id);
    for (index, part) in holds.iter().enumerate() {
        let inside = stack(&part.holds, kept, window, cx);
        accordion = accordion.item(|item| item.title(shown(part.words.clone())).open(now == Some(index)).child(inside));
    }
    accordion
        .on_toggle_click(move |opened, window, cx| set(&open, opened.first().copied(), window, cx))
        .into_any_element()
}

/// One thing to do, in a line of a list: a mark when it has a state
/// (`mark`, as a `status-line` has it), its name, and at the line's other
/// end a few quieter words and the keys that do the same. The name is cut
/// with an ellipsis where the line is too narrow for it; the quieter words
/// are, past half the line; the keys never.
///
/// It is the library's quiet button with these inside it, as a
/// `status-line` is: so the picked one has the fill a picked page has, the
/// pointer's wash is the same, and a screen reader says its name, its kind
/// and its keys. A press calls the tool it was given.
// (`allow`: each value of the element is an argument, as for the others.)
#[allow(clippy::too_many_arguments)]
fn action_line(id: SharedString, name: SharedString, about: Option<SharedString>, keys: Option<SharedString>, state: Option<&str>, picked: bool, call: Option<Call>, kept: &Typed, cx: &App) -> AnyElement {
    let look = &cx.global::<CurrentLook>().0;
    let quiet = hsla(look.color(token::COLOR_TEXT_SECONDARY));
    let inset = px(look.size(token::SPACE_INSET_SM));
    let (between, around) = (px(look.size(token::SPACE_GAP_MD)), px(look.size(token::SPACE_GAP_SM)));
    let across = body(cx) * 0.5;
    let dot = state.map(|state| {
        let (colour, full) = mark(state);
        let colour = hsla(look.color(colour));
        div().flex_none().size(across).rounded_full().map(|dot| if full { dot.bg(colour) } else { dot.border_1().border_color(colour) })
    });
    let said = [Some(name.to_string()), state.map(|state| state.replace('-', " ")), about.as_ref().map(|about| about.to_string()), keys.as_ref().map(|keys| keys.to_string())];
    let said = said.into_iter().flatten().collect::<Vec<String>>().join(", ");
    let named = div().relative().flex_1().min_w_0().truncate().child(name).children(probe(format!("{id}, its name"), cx));
    let kind = about.map(|about| div().relative().flex_none().max_w(relative(0.5)).truncate().in_style(&style(text::SMALL, cx)).text_color(quiet).child(about).children(probe(format!("{id}, its kind"), cx)));
    let chord = keys.map(|keys| div().relative().flex_none().child(kbd(keys, cx)).children(probe(format!("{id}, its keys"), cx)));
    let kept = kept.clone();
    Button::new(id)
        .ghost()
        .selected(picked)
        .accessibility_label(said)
        .w_full()
        .min_w_0()
        .h_auto()
        .px(inset)
        .py(around)
        .justify_start()
        .child(h_flex().w_full().min_w_0().gap(between).children(dot).child(named).children(kind).children(chord))
        .when_some(call, |button, call| button.on_click(move |_, window, cx| crate::press(call.clone(), &kept, window, cx)))
        .into_any_element()
}

fn alert(id: SharedString, text: SharedString, title: Option<SharedString>, look: AlertLook) -> AnyElement {
    let alert = match look {
        AlertLook::Info => Alert::info(id, text),
        AlertLook::Success => Alert::success(id, text),
        AlertLook::Warning => Alert::warning(id, text),
        AlertLook::Error => Alert::error(id, text),
    };
    alert.when_some(title, |alert, title| alert.title(title)).into_any_element()
}

fn avatar(name: SharedString, size: Size) -> AnyElement {
    Avatar::new().name(name).with_size(library_size(size)).into_any_element()
}

fn badge(count: f32, holds: &[Node], kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    Badge::new().count(count as usize).children(inside(holds, kept, window, cx)).into_any_element()
}

/// The way to the page shown, from where its file is: a press on a page
/// above it opens that one.
fn breadcrumb(kept: &Typed, cx: &App) -> AnyElement {
    let name = &cx.global::<CurrentSource>().0.name;
    let way = cx.global::<CurrentUi>().ui.way(name);
    let above = way.len().saturating_sub(1);
    let crumbs = way.into_iter().enumerate().map(|(at, page)| {
        let (kept, call) = (kept.clone(), frame::pick("page", &page.name));
        let crumb = BreadcrumbItem::new(page.title());
        if at == above { crumb } else { crumb.on_click(move |_, window, cx| crate::press(call.clone(), &kept, window, cx)) }
    });
    Breadcrumb::new().children(crumbs.collect::<Vec<_>>()).into_any_element()
}

/// What a button does when it is pressed: it calls a tool or, in a chat's
/// reply, says something back.
struct Presses {
    call: Option<Call>,
    say: Option<SharedString>,
}

/// A press calls the tool the page gives it, or says its words to who
/// hears them (`Typed::hears`); with neither, it does nothing. In a chat's
/// reply a model wrote the button, so what it calls is shown under it,
/// whole: the label is the model's word for it, the call is what happens.
fn button(id: SharedString, label: SharedString, presses: Presses, look: ButtonLook, size: Size, kept: &Typed, cx: &App) -> AnyElement {
    let hears = kept.hears();
    let calls = presses.call.as_ref().filter(|_| hears.is_some()).map(|call| format!("Calls {}", call.written()));
    let kept = kept.clone();
    let button = Button::new(id)
        .label(label)
        .with_size(library_size(size))
        .when_some(presses.call, |button, call| button.on_click(move |_, window, cx| crate::press(call.clone(), &kept, window, cx)))
        .when_some(hears.zip(presses.say), |button, (hears, say)| button.on_click(move |_, window, cx| hears(&say, window, cx)));
    let button = match look {
        ButtonLook::Primary => button.primary(),
        ButtonLook::Quiet => button.ghost(),
        ButtonLook::Danger => button.danger(),
    };
    let Some(calls) = calls else { return button.into_any_element() };
    let quiet = cx.theme().muted_foreground;
    v_flex().min_w_0().items_start().gap(gap(cx)).child(button).child(div().w_full().min_w_0().in_style(&style(text::NOTE, cx)).text_color(quiet).child(calls)).into_any_element()
}

fn card(title: Option<SharedString>, look: CardLook, holds: &[Node], kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    if look == CardLook::Glass {
        return glass_card(title, holds, kept, window, cx);
    }
    if look == CardLook::Asking {
        let theme = &cx.global::<CurrentLook>().0;
        let (inset, radius) = (px(theme.size(token::SPACE_INSET_MD)), px(theme.size(token::RADIUS_MD)));
        let edge = hsla(theme.color(token::COLOR_WARNING));
        let title = title.map(|title| div().in_style(&style(text::HEADING, cx)).child(title));
        let base = v_flex().flex_1().min_w_0().gap(gap(cx)).rounded(radius).p(inset).border_1().border_color(edge).bg(cx.theme().group_box);
        return base.children(title).child(stack(holds, kept, window, cx)).into_any_element();
    }
    // Alone, it fills its place; beside others in a row, they share it.
    let card = GroupBox::new().flex_1().when_some(title, |card, title| card.title(title));
    match look {
        CardLook::Glass | CardLook::Asking => unreachable!("drawn above"),
        CardLook::Filled => card.fill(),
        CardLook::Outlined => card.outline(),
        CardLook::Plain => card.normal(),
    }
    .child(stack(holds, kept, window, cx))
    .into_any_element()
}

/// A card as a layer of glass on the work canvas (glass.rs): a tint of
/// `color-card` the canvas's frost shows through (never a second frost),
/// a rim of `color-glass-edge`, a `color-highlight` line along its top
/// where light catches it, and corners concentric with the canvas's. No
/// shadow: the tint is thin, so one under it would show through and make
/// the card darker than what it lies on. Colour sits on what it holds, never on the tint.
fn glass_card(title: Option<SharedString>, holds: &[Node], kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let look = &cx.global::<bridge::CurrentLook>().0;
    let radius = px(glass::card_radius(look));
    let inset = px(look.size(token::SPACE_INSET_LG));
    let tint = hsla(look.color(token::COLOR_CARD));
    let edge = hsla(look.color(token::COLOR_GLASS_EDGE));
    let highlight = hsla(look.color(token::COLOR_HIGHLIGHT));
    let heading = hsla(look.color(token::COLOR_TEXT_PRIMARY));
    // The highlight runs between the corners' curves, so it never crosses the rim.
    let shine = div().absolute().top_0().left(radius).right(radius).h(px(1.)).bg(highlight);
    v_flex()
        .relative()
        .flex_1()
        .min_w_0()
        .gap(inset)
        .p(inset)
        .rounded(radius)
        .bg(tint)
        .border_1()
        .border_color(edge)
        .child(shine)
        .when_some(title, |card, title| card.child(div().in_style(&style(text::HEADING, cx)).text_color(heading).child(title)))
        .child(stack(holds, kept, window, cx))
        .into_any_element()
}

/// What the value is picked or typed in, or turned on with. It is kept as it is
/// picked or turned, or when Enter is pressed or the box is left with other
/// words in it.
fn change(change: &Change, kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let id = shown(change.control.id.clone());
    let (call, keeps) = (change.call.clone(), kept.clone());
    match &change.control.element {
        Element::Select { value, holds, .. } => {
            let (state, new) = select_state(&id, value.clone().map(shown), holds, kept, window, cx);
            if new {
                window
                    .subscribe(&state, cx, move |_, event: &SelectEvent<SearchableVec<Offer>>, window, cx| {
                        if matches!(event, SelectEvent::Confirm(Some(_))) {
                            crate::change(call.clone(), &keeps, window, cx);
                        }
                    })
                    .detach();
            }
            Select::new(&state).into_any_element()
        }
        Element::Switch { on, .. } => {
            let turned = turned(&id, *on, kept, cx);
            Switch::new(id)
                .checked(*turned.read(cx))
                .on_click(move |&now, window, cx| {
                    set(&turned, now, window, cx);
                    crate::change(call.clone(), &keeps, window, cx);
                })
                .into_any_element()
        }
        Element::Input { hint, value, look: InputLook::Date } => {
            let (state, new) = day_state(&id, value.clone().map(shown), kept, window, cx);
            if new {
                window.subscribe(&state, cx, move |_, _: &DatePickerEvent, window, cx| crate::change(call.clone(), &keeps, window, cx)).detach();
            }
            day_box(&state, hint.clone().map(shown), cx)
        }
        Element::Input { hint, value, look } => {
            let (state, new) = input_state(&id, hint.clone().map(shown), value.clone().map(shown), kept, window, cx);
            if new {
                let began = state.read(cx).value();
                window
                    .subscribe(&state, cx, move |state, event: &InputEvent, window, cx| {
                        let done = matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur);
                        if done && state.read(cx).value() != began {
                            crate::change(call.clone(), &keeps, window, cx);
                        }
                    })
                    .detach();
            }
            if *look == InputLook::Number {
                return number_box(&state);
            }
            // A colour is seen whole, and of any other value enough to know it by.
            let colour = value.as_deref().filter(|value| dry_core::Rgba::parse(value).is_some());
            let least = colour.map_or(f32::from(body(cx)) * 6., |colour| width_of(colour, body(cx), window, cx) + 2. * f32::from(gpui_component::Size::Medium.input_px()) + 4.);
            let typed = div().flex_1().min_w(px(least)).child(crate::keyboard::typed_into(&state, Input::new(&state)));
            let typed = seen(typed, format!("{id}: the box of the value"), least, cx).into_any_element();
            // A value that is a colour has a picker beside its box: a pick
            // is written into the box, then kept as a typed one is.
            let Some(colour) = value.as_deref().and_then(dry_core::Rgba::parse) else { return typed };
            let began = value.as_deref().unwrap_or_default().to_string();
            let mut new = false;
            let picker = kept.get_or_make_from(&format!("{id}, its picker"), &began, || {
                new = true;
                cx.new(|cx| ColorPickerState::new(window, cx).default_value(crate::bridge::hsla(colour)))
            });
            if new {
                let (call, keeps) = (change.call.clone(), kept.clone());
                window
                    .subscribe(&picker, cx, move |_, event: &ColorPickerEvent, window, cx| {
                        let ColorPickerEvent::Change(Some(picked)) = event else { return };
                        let text = colour_text(*picked);
                        if state.read(cx).value() != text {
                            state.update(cx, |state, cx| state.set_value(text, window, cx));
                            crate::change(call.clone(), &keeps, window, cx);
                        }
                    })
                    .detach();
            }
            h_flex().w_full().gap(gap(cx)).child(ColorPicker::new(&picker)).child(typed).into_any_element()
        }
        Element::FolderPicker { hint, value } => folder_picker(id, hint.clone().map(shown), value.clone().map(shown), kept, window, cx),
        other => unreachable!("a value is picked or typed, not {other:?}"),
    }
}

/// A picked colour as theme files write it: `#RRGGBB`, with `AA` when it
/// is not opaque.
fn colour_text(picked: gpui::Hsla) -> String {
    let colour = gpui::Rgba::from(picked);
    let byte = |part: f32| (part.clamp(0.0, 1.0) * 255.0).round() as u32;
    dry_core::Rgba(byte(colour.r) << 24 | byte(colour.g) << 16 | byte(colour.b) << 8 | byte(colour.a)).to_text()
}

fn checkbox(id: SharedString, label: SharedString, on: bool, kept: &mut Typed, cx: &mut App) -> AnyElement {
    let ticked = remember(kept, &id, cx, || on);
    Checkbox::new(id)
        .label(label)
        .checked(*ticked.read(cx))
        .on_click(move |&now, window, cx| set(&ticked, now, window, cx))
        .into_any_element()
}

/// The time and the day. It is a view of its own, so each new minute draws
/// it again by itself.
struct Clock {
    /// The wait for the next minute.
    turn: Option<Task<()>>,
}

impl Render for Clock {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = chrono::Local::now();
        // Drawn again when the minute turns; a draw before then replaces the
        // wait with its own.
        let left = 60 - u64::from(now.second().min(59));
        self.turn = Some(cx.spawn(async move |clock, cx| {
            cx.background_executor().timer(Duration::from_secs(left)).await;
            clock.update(cx, |_, cx| cx.notify()).ok();
        }));
        v_flex()
            .child(Label::new(now.format("%H:%M").to_string()).id("time").in_style(&style(text::CLOCK, cx)))
            .child(Label::new(crate::words::today(&now, crate::chat::ink::language(cx))).id("day").text_color(cx.theme().muted_foreground))
    }
}

fn clock(id: SharedString, kept: &mut Typed, cx: &mut App) -> AnyElement {
    remember(kept, &id, cx, || Clock { turn: None }).into_any_element()
}

fn clipboard(id: SharedString, text: SharedString) -> AnyElement {
    Clipboard::new(id).value(text).into_any_element()
}

fn collapsible(id: SharedString, title: SharedString, open: bool, holds: &[Node], kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let opened = remember(kept, &id, cx, || open);
    let now = *opened.read(cx) || crate::view::opens_all(cx);
    let press = Button::new(id).icon(text::sign(if now { icon::OPEN } else { icon::CLOSED })).label(title).ghost().on_click(move |_, window, cx| set(&opened, !now, window, cx));
    Collapsible::new().w_full().open(now).child(h_flex().child(press)).content(stack(holds, kept, window, cx)).into_any_element()
}

fn color_picker(id: SharedString, label: Option<SharedString>, value: Option<&str>, kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let begins = value.and_then(dry_core::Rgba::parse).map(hsla);
    let state = kept.get_or_make(&id, || cx.new(|cx| begins.into_iter().fold(ColorPickerState::new(window, cx), ColorPickerState::default_value)));
    ColorPicker::new(&state).when_some(label, |picker, label| picker.label(label)).into_any_element()
}

fn command(id: SharedString, hint: Option<SharedString>, holds: Arc<[Part]>, kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let state = kept.get_or_make(&id, || cx.new(|cx| CommandState::new(window, cx)));
    let kept = kept.clone();
    Command::new(&state)
        .items(holds.iter().map(|part| CommandItem::new().label(shown(part.words.clone()))))
        .when_some(hint, |command, hint| command.placeholder(hint))
        .on_confirm(move |picked, window, cx| {
            if let Some(call) = holds.get(picked.row).and_then(|part| part.call.clone()) {
                crate::press(call, &kept, window, cx);
            }
        })
        .into_any_element()
}

/// How wide (px) `words` are on one line, at `size`, in the theme's font.
pub fn width_of(words: &str, size: gpui::Pixels, window: &Window, cx: &App) -> f32 {
    let words = SharedString::from(words.replace('\n', " "));
    let font = gpui::Font { family: cx.theme().font_family.clone(), ..window.text_style().font() };
    let run = gpui::TextRun { len: words.len(), font, color: gpui::black(), background_color: None, underline: None, strikethrough: None };
    window.text_system().shape_line(words, size, &[run], None).width.into()
}

fn description_list(holds: &[Part], kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    // The names' column is as wide as the longest of them, so none breaks in
    // a narrow column, and what they stand for has all the rest. One past
    // `MOST` wraps: it would leave its value no room.
    const MOST: f32 = 160.;
    // Large: its cells are padded 12 across and 6 down, room for values in
    // the body size (the names are smaller), so no word meets a cell's edge.
    const PADDED: f32 = 2. * 12.;
    let small = gpui::rems(0.875).to_pixels(window.rem_size());
    let names = holds.iter().map(|part| width_of(&part.words, small, window, cx)).fold(0., f32::max);
    let mut list = DescriptionList::new().columns(1).label_width(gpui::px(names.min(MOST).ceil() + PADDED + 1.)).large();
    for part in holds {
        list = list.item(shown(part.words.clone()), stack(&part.holds, kept, window, cx).into_any_element(), 1);
    }
    div().w_full().child(list).into_any_element()
}

fn dialog(id: SharedString, text: SharedString, title: SharedString, holds: Arc<[Node]>, kept: &Typed) -> AnyElement {
    let kept = kept.clone();
    Button::new(id.clone())
        .label(text)
        .on_click(move |_, window, cx| {
            let (title, holds, kept) = (title.clone(), holds.clone(), kept.clone());
            // It opens as the page says, whatever was done in it before.
            kept.forget_inside(&id);
            window.open_dialog(cx, move |dialog, window, cx| dialog.title(title.clone()).child(body_text(cx).child(stack(&holds, &mut kept.clone(), window, cx))));
        })
        .into_any_element()
}

fn empty(title: SharedString, about: Option<SharedString>, holds: &[Node], kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let header = EmptyHeader::new()
        .title(EmptyTitle::new().child(title))
        .when_some(about, |header, about| header.description(EmptyDescription::new().child(about)));
    Empty::new().header(header).content(EmptyContent::new().children(inside(holds, kept, window, cx))).into_any_element()
}

/// What changed in a text, a line under a line: each has its mark first,
/// `+` for one added and `-` for one removed (core's `Diff::text`), and the
/// theme's colour for it, so neither sign is the only one.
fn changed_lines(lines: &str, numbers: Option<&str>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (quiet, note) = (theme.muted_foreground, style(text::NOTE_CODE, cx));
    // Two columns of numbers, as wide as the longest of them.
    let numbers: Vec<(&str, &str)> = numbers.unwrap_or_default().lines().map(|line| line.trim().split_once(' ').unwrap_or((".", "."))).collect();
    let letters = numbers.iter().map(|(was, is)| was.len().max(is.len())).max().unwrap_or_default();
    let wide = note.size.unwrap_or(body(cx)) * 0.66 * letters as f32 + px(6.);
    let drawn = lines.lines().enumerate().map(|(at, line)| {
        let colour = match line.as_bytes().first() {
            Some(b'+') => Some(theme.success),
            Some(b'-') => Some(theme.danger),
            _ => None,
        };
        let is_left_out = line.starts_with('…');
        let number = |of: &str| div().flex_none().w(wide).text_right().text_color(quiet.opacity(0.8)).child(if of == "." { String::new() } else { of.to_string() });
        let both = numbers.get(at).filter(|_| !is_left_out).map(|(was, is)| [number(was), number(is)]);
        let words = div().flex_1().min_w_0().when(is_left_out, |words| words.text_center()).text_color(colour.unwrap_or(quiet)).child(SharedString::from(line.to_string()));
        h_flex().w_full().min_w_0().items_start().gap(px(8.)).when_some(colour, |line, colour| line.bg(colour.opacity(0.08))).children(both.into_iter().flatten()).child(words)
    });
    v_flex().w_full().min_w_0().in_style(&note).children(drawn).into_any_element()
}

/// A box for a folder's path and, where the system's folders can be
/// reached, a button that opens its own window to pick one, which puts the
/// path in the box.
fn folder_picker(id: SharedString, hint: Option<SharedString>, value: Option<SharedString>, kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let path = input_state(&id, hint, value, kept, window, cx).0;
    let typed = crate::keyboard::typed_into(&path, Input::new(&path));
    let button = crate::host::CANNOT_CHOOSE_FOLDER.is_none().then(|| {
        Button::new(format!("{id}, its button")).label(crate::chat::ink::language(cx).say(word::ELEMENTS_CHOOSE)).on_click(move |_, window, cx| pick_folder(path.clone(), window, cx))
    });
    h_flex().w_full().gap(gap(cx)).child(div().flex_1().min_w_0().child(typed)).children(button).into_any_element()
}

/// Open the system's window to pick a folder, and put the one picked in the
/// box. Closed without a pick, the box stays as it is.
fn pick_folder(path: Entity<InputState>, window: &mut Window, cx: &mut App) {
    let options = gpui::PathPromptOptions { files: false, directories: true, multiple: false, prompt: None };
    let asked = cx.prompt_for_paths(options);
    // (`spawn`: the wait for the person happens beside the window's own
    // work, which goes on. `let Ok(...) else`: anything but a pick ends it.)
    window
        .spawn(cx, async move |cx| {
            let Ok(Ok(Some(picked))) = asked.await else { return };
            let Some(folder) = picked.first().map(|folder| folder.to_string_lossy().to_string()) else { return };
            // (It fails only when the window was closed meanwhile.)
            let _ = cx.update(|window, cx| path.update(cx, |path, cx| path.set_value(folder, window, cx)));
        })
        .detach();
}

/// What is remembered of the form `id` while its last press was refused: why.
pub fn refusal(form: &str) -> String {
    format!("{form}, refused")
}

/// Its fields, then the button that keeps them, when it fills something in
/// (`keeps`): a press calls the tool with what is in each field. Why the last
/// press was refused stands over it.
fn form(id: SharedString, keeps: Option<Call>, words: Option<SharedString>, holds: &[Part], kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let mut form = v_form();
    for part in holds {
        form = form.child(field().label(shown(part.words.clone())).child(stack(&part.holds, kept, window, cx)));
    }
    // (What it keeps is what its fields show: also in a reply the person presses this one for themselves.)
    let press = keeps.map(|call| {
        let words = words.unwrap_or_else(|| crate::chat::ink::language(cx).say(word::ELEMENTS_SAVE).into());
        h_flex().child(button(format!("{id}, its button").into(), words, Presses { call: Some(call), say: None }, ButtonLook::Primary, Size::Medium, &kept.unheard(), cx))
    });
    let refused = refusal(&id);
    let why = kept.find::<String>(&refused).map(|why| Alert::error(SharedString::from(refused), why.read(cx).clone()));
    v_flex().w_full().gap(gap(cx)).child(form).children(why).children(press).into_any_element()
}

fn hover_card(id: SharedString, text: SharedString, holds: Arc<[Node]>, kept: &Typed) -> AnyElement {
    let kept = kept.clone();
    let words = Label::new(text).id(part(&id, "words"));
    HoverCard::new(id)
        .trigger(words)
        .content(move |_, window, cx| body_text(cx).child(stack(&holds, &mut kept.clone(), window, cx)))
        .into_any_element()
}

/// The most a picture is high, in px: a tall one still leaves the words
/// around it on the screen.
const MOST_PICTURE: f32 = 360.;

/// A picture (`ui/elements/image.md`): drawn when the app has it; a box
/// that names its server and waits to be asked, when it is on the web
/// (`pictures.rs`, which keeps what came of it).
pub fn image(id: SharedString, source: &str, about: Option<SharedString>, kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let state = kept.get_or_make_from(&id, source, || crate::pictures::kept(source, cx));
    let quiet = cx.theme().muted_foreground;
    let missing = match state.read(cx) {
        crate::pictures::Shown::Here(picture) => crate::pictures::missing(picture),
        _ => None,
    };
    let drawn = match state.read(cx) {
        crate::pictures::Shown::Here(picture) => {
            let picture = picture.clone();
            match picture.clone().use_render_image(window, cx) {
                Some(decoded) => {
                    // GPUI draws an SVG at twice its size, so its lines stay smooth.
                    let sharper = if picture.format() == gpui::ImageFormat::Svg { gpui::SMOOTH_SVG_SCALE_FACTOR } else { 1. };
                    picture_box(id, decoded, sharper, about.clone())
                }
                // Being decoded still, or it could not be: `img` alone knows which, and then says so.
                None => {
                    let broken = crate::chat::ink::language(cx).say(word::ELEMENTS_PICTURE_BROKEN);
                    let words = part(&id, "words");
                    let failed = move || Label::new(broken).id(words.clone()).text_color(quiet).into_any_element();
                    gpui::img(picture).id(id).with_fallback(failed).into_any_element()
                }
            }
        }
        crate::pictures::Shown::Waits { problem, loading } => waiting(id, source, problem.clone(), *loading, &state, cx),
        crate::pictures::Shown::Wrong(problem) => Label::new(problem.clone()).id(id).min_w_0().text_color(quiet).into_any_element(),
    };
    let under = about.into_iter().chain(missing.map(SharedString::from)).map(|words| div().w_full().min_w_0().in_style(&style(text::SMALL, cx)).text_color(quiet).child(words));
    v_flex().w_full().min_w_0().items_start().gap(gap(cx)).child(drawn).children(under).into_any_element()
}

/// A decoded picture in a box of its own shape: as wide as the picture, no
/// higher than `MOST_PICTURE`, and narrower where its place is narrower.
/// (Left to size itself, GPUI's `img` gives one that is too high the box
/// of its full height.)
fn picture_box(id: SharedString, decoded: std::sync::Arc<gpui::RenderImage>, sharper: f32, about: Option<SharedString>) -> AnyElement {
    let size = decoded.size(0);
    let (width, height) = (size.width.0 as f32 / sharper, (size.height.0 as f32).max(1.) / sharper);
    let (shape, most) = (width / height, height.min(MOST_PICTURE));
    // (Two boxes, one for the width and one for the shape: one box with
    // both is measured by its shape before its width is bounded, and
    // leaves an empty space under it.)
    let picture = gpui::img(gpui::ImageSource::Render(decoded)).id(format!("{id}, its picture")).size_full().object_fit(gpui::ObjectFit::Contain);
    let picture = picture.when_some(about, |picture, about| picture.aria_label(about));
    let shaped = div().w_full().aspect_ratio(shape).child(picture);
    div().id(id).flex_none().w_full().max_w(px(most * shape)).child(shaped).into_any_element()
}

/// The box of a picture on the web nobody asked for yet: which server has
/// it, its whole address on one line (what the address says is what its
/// server would be told), why it did not come, and the button.
fn waiting(id: SharedString, source: &str, problem: Option<SharedString>, loading: bool, state: &Entity<crate::pictures::Shown>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let look = &cx.global::<CurrentLook>().0;
    let (inset, radius) = (px(look.size(token::SPACE_INSET_SM)), px(look.size(token::RADIUS_SM)));
    let host = match Picture::of(source) {
        Ok(Picture::Web { host, .. }) => crate::chat::ink::language(cx).fill(word::ELEMENTS_PICTURE_ON, &[("host", &host)]),
        _ => "A picture".to_string(),
    };
    let address = SharedString::from(source.to_string());
    let (state, asked) = (state.clone(), address.clone());
    let load = Button::new(format!("{id}, its button"))
        .label(crate::chat::ink::language(cx).say(if loading { word::ELEMENTS_LOADING } else { word::ELEMENTS_LOAD }))
        .small()
        .disabled(loading)
        .on_click(move |_, _, cx| crate::pictures::load(&asked, &state, cx));
    v_flex()
        .w_full()
        .min_w_0()
        .items_start()
        .gap(gap(cx))
        .p(inset)
        .rounded(radius)
        .bg(theme.muted)
        .child(Label::new(host).id(part(&id, "words")).min_w_0())
        .child(div().w_full().min_w_0().truncate().in_style(&style(text::NOTE, cx)).text_color(theme.muted_foreground).child(address))
        .children(problem.map(|problem| div().w_full().min_w_0().in_style(&style(text::SMALL, cx)).text_color(theme.danger).child(problem)))
        .child(load)
        .into_any_element()
}

fn input(id: SharedString, hint: Option<SharedString>, value: Option<SharedString>, kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let state = input_state(&id, hint, value, kept, window, cx).0;
    crate::keyboard::typed_into(&state, Input::new(&state))
}

/// A box for a number, with a button on each side that takes one away or adds one.
fn number_box(state: &Entity<InputState>) -> AnyElement {
    div().relative().w_full().child(NumberInput::new(state)).child(crate::keyboard::answers(state)).into_any_element()
}

/// How a day is written, on the screen and where it is kept.
const DAY: &str = "%Y-%m-%d";

/// A box that opens a calendar. The day picked can be taken away again.
fn day_box(state: &Entity<DatePickerState>, hint: Option<SharedString>, cx: &App) -> AnyElement {
    let hint = hint.unwrap_or_else(|| crate::chat::ink::language(cx).say(word::ELEMENTS_PICK_A_DAY).into());
    DatePicker::new(state).placeholder(hint).cleanable(true).into_any_element()
}

/// What a box for a day keeps, and whether it was made just now.
fn day_state(id: &str, value: Option<SharedString>, kept: &mut Typed, window: &mut Window, cx: &mut App) -> (Entity<DatePickerState>, bool) {
    let value = value.unwrap_or_default();
    let mut new = false;
    let state = kept.get_or_make_from(id, &value, || {
        new = true;
        let state = cx.new(|cx| DatePickerState::new(window, cx).date_format(DAY));
        state.update(cx, |state, cx| state.set_date(Date::Single(value.parse().ok()), window, cx));
        state
    });
    (state, new)
}

/// The day in the box with this id, as it is kept: empty while none is picked. None when it is no such box.
pub fn day_in(id: &str, kept: &Typed, cx: &App) -> Option<String> {
    kept.find::<DatePickerState>(id).map(|day| day.read(cx).date().format(DAY).unwrap_or_default().to_string())
}

/// What a switch with this id keeps: whether it is on.
fn turned(id: &str, on: bool, kept: &mut Typed, cx: &mut App) -> Entity<bool> {
    kept.get_or_make_from(id, &yes(on), || cx.new(|_| on))
}

/// Whether the switch with this id is on, as it is kept. None when it is no switch.
pub fn turned_in(id: &str, kept: &Typed, cx: &App) -> Option<String> {
    kept.find::<bool>(id).map(|on| yes(*on.read(cx)))
}

/// The fewest and the most lines a box of lines shows at once; the rest is scrolled to.
const LINES: (usize, usize) = (6, 24);

/// A box of lines, each with its number: what is wrong with a text names the line it is in.
fn lines(id: SharedString, hint: Option<SharedString>, value: Option<SharedString>, kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let value = value.unwrap_or_default();
    let state = kept.get_or_make_from(&id, &value, || cx.new(|cx| EditorState::new(window, cx).line_number(true).soft_wrap(true).default_value(value.clone())));
    crate::chat::ink::hint!(state, hint.unwrap_or_default(), window, cx);
    let rows = (value.lines().count() + 1).clamp(LINES.0, LINES.1);
    // (A row is one and a half times its letters, as the library draws them.)
    let height = cx.theme().mono_font_size * 1.5 * rows as f32 + px(16.);
    Editor::new(&state).w_full().h(height).into_any_element()
}

/// What an input keeps, and whether it was made just now.
fn input_state(id: &str, hint: Option<SharedString>, value: Option<SharedString>, kept: &mut Typed, window: &mut Window, cx: &mut App) -> (Entity<InputState>, bool) {
    let value = value.unwrap_or_default();
    let mut new = false;
    let state = kept.get_or_make_from(id, &value, || {
        new = true;
        cx.new(|cx| InputState::new(window, cx).default_value(value.clone()))
    });
    crate::chat::ink::hint!(state, hint.unwrap_or_default(), window, cx);
    (state, new)
}

/// The link as a picture a phone's camera opens. A camera needs dark
/// squares on a light ground whatever the theme, so this one element has
/// colours of its own: black and white, with a white border four squares
/// wide, as cameras expect. A link too long for a picture shows as words.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
fn qr(id: SharedString, link: SharedString) -> AnyElement {
    const SIDE: f32 = 200.;
    const BORDER: usize = 4;
    let Ok((width, squares)) = dry_server::qr::squares(&link) else {
        return Label::new(link).id(id).into_any_element();
    };
    let across = (width + 2 * BORDER) as f32;
    // A whole number of pixels per square, so no hairline shows between two
    // dark ones; the picture is then a little under `SIDE`.
    let square = (SIDE / across).floor().max(1.);
    let paint = move |bounds: gpui::Bounds<Pixels>, _: (), window: &mut Window, _: &mut App| {
        window.paint_quad(gpui::fill(bounds, gpui::white()));
        // (`enumerate`: each square with its place in the list, row by row.)
        for (place, dark) in squares.iter().enumerate() {
            if !dark {
                continue;
            }
            let (row, column) = ((place / width + BORDER) as f32, (place % width + BORDER) as f32);
            let corner = bounds.origin + gpui::point(px(column * square), px(row * square));
            window.paint_quad(gpui::fill(gpui::Bounds::new(corner, gpui::size(px(square), px(square))), gpui::black()));
        }
    };
    gpui::canvas(|_, _, _| (), paint).size(px(square * across)).into_any_element()
}

/// The picture is made by the server's part, which a browser and a phone
/// do not have: no pairing card is shown there, and the link shows as words.
#[cfg(any(target_family = "wasm", target_os = "ios"))]
fn qr(id: SharedString, link: SharedString) -> AnyElement {
    Label::new(link).id(id).into_any_element()
}

fn kbd(keys: SharedString, cx: &App) -> AnyElement {
    // Built for a page, the library writes Ctrl and Win on a Mac too.
    #[cfg(target_family = "wasm")]
    if let (true, Ok(pressed)) = (cx.platform_info().is_mac(), Keystroke::parse_with_os(&keys, cx.platform_info().os)) {
        let colors = cx.theme();
        let look = div().px_1().py_0p5().in_style(&style(text::NOTE, cx).times(1., 1.)).rounded(colors.radius * 0.5).text_color(colors.muted_foreground).bg(colors.muted);
        return look.child(crate::web::mac_keys::shown(&pressed)).into_any_element();
    }
    // Not such keys: what was written shows, as words.
    Keystroke::parse_with_os(&keys, cx.platform_info().os)
        .map_or_else(|_| div().child(keys.clone()).into_any_element(), |keystroke| Kbd::new(keystroke).into_any_element())
}

/// The name of one part of an element. Words are told apart by name where a program reads the screen
/// aloud: two of one name end the app while it is tried, and one of them is not read in a finished one.
fn part(id: &str, name: &str) -> SharedString {
    format!("{id}, its {name}").into()
}

fn label(id: &SharedString, text: SharedString, about: Option<SharedString>, state: Option<&str>, look: LabelLook, cx: &App) -> AnyElement {
    match look {
        LabelLook::Code => return written(id, &text, about, cx),
        LabelLook::Line => return written_line(&text, cx),
        LabelLook::Figure => return figure(id, text, about, state, cx),
        LabelLook::Heading => return heading(text, about, cx),
        LabelLook::Name => return name(text, about, cx),
        LabelLook::Under => return under_words(id.clone(), text, about, cx),
        _ => {}
    }
    // Free to narrow below its words' width, so long words wrap in the room
    // it is given instead of pushing past it.
    let label = Label::new(text).id(id.clone()).min_w_0().when_some(about, |label, about| label.secondary(about));
    match look {
        LabelLook::Quiet => label.in_style(&style(text::SMALL, cx)).text_color(cx.theme().muted_foreground),
        _ => label,
    }
    .into_any_element()
}

/// What heads a group on a page. Its quieter words are smaller, beside it while both fit on its line
/// and under it where they do not, so they never read as one sentence with it.
fn heading(text: SharedString, about: Option<SharedString>, cx: &App) -> AnyElement {
    let look = &cx.global::<CurrentLook>().0;
    let (above, between) = (px(look.size(token::SPACE_GAP_LG)), px(look.size(token::SPACE_GAP_MD)));
    let about = about.map(|about| div().min_w_0().in_style(&style(text::SMALL, cx)).text_color(cx.theme().muted_foreground).child(about));
    let named = div().min_w_0().in_style(&style(text::HEADING, cx)).child(text);
    h_flex().w_full().min_w_0().flex_wrap().items_baseline().pt(above).gap_x(between).child(named).children(about).into_any_element()
}

/// What names the things under it: two lines at the most, and its quieter words after it.
fn name(text: SharedString, about: Option<SharedString>, cx: &App) -> AnyElement {
    let quiet = cx.theme().muted_foreground;
    let named = div().min_w_0().line_clamp(2).text_ellipsis().in_style(&style(text::LABEL, cx)).child(text);
    let about = about.map(|about| div().min_w_0().in_style(&style(text::SMALL, cx)).text_color(quiet).child(about));
    h_flex().w_full().min_w_0().flex_wrap().items_baseline().gap_x(gap(cx)).child(named).children(about).into_any_element()
}

/// Words with what they are about over them, near enough to be read as one.
fn under_words(id: SharedString, text: SharedString, about: Option<SharedString>, cx: &App) -> AnyElement {
    let about = about.map(|about| div().w_full().in_style(&style(text::SMALL, cx)).text_color(cx.theme().muted_foreground).child(about));
    v_flex().w_full().min_w_0().gap(gap(cx) * 0.25).children(about).child(Label::new(text).id(id).min_w_0()).into_any_element()
}

/// Words that change from moment to moment, where nothing opens the rest of them: one line, cut where it is too long,
/// and in a narrow window always the height of two. So what stands under them does not move while they change.
fn of_the_moment(words: Div, style: &TextStyle, cx: &App) -> Div {
    const LINE: f32 = 1.5;
    if !cx.try_global::<Folded>().is_some_and(|folded| folded.0) {
        return words.truncate().in_style(style);
    }
    let high = style.size.unwrap_or(body(cx)) * LINE * 2.;
    words.w_full().whitespace_normal().in_style(&style.times(1., LINE)).h(high).line_clamp(2).text_ellipsis()
}

/// Words to read from across the room, with a mark before them where they have a state. Their quieter words
/// are beside them, or under them where both do not fit.
fn figure(id: &SharedString, text: SharedString, about: Option<SharedString>, state: Option<&str>, cx: &App) -> AnyElement {
    let large = Label::new(text).id(id.clone()).min_w_0().in_style(&style(text::FIGURE, cx));
    let named = h_flex().min_w_0().gap(gap(cx)).children(state.map(|state| dot(state, cx))).child(large);
    let about = about.map(|about| of_the_moment(div().min_w_0().max_w_full().text_color(cx.theme().muted_foreground), &style(text::BODY, cx), cx).child(about));
    h_flex().w_full().min_w_0().flex_wrap().items_center().gap_x(gap(cx) * 1.5).child(named).children(about).into_any_element()
}

/// How many letters wide a tab is drawn: the font has no sign for one.
const TAB: &str = "    ";

/// The lines of a text as it was written, each to be drawn on a line of
/// its own: a tab as `TAB`, and an empty line as one space, which gives
/// it a line's height (a line with nothing on it has none).
fn written_lines(text: &str) -> Vec<String> {
    text.lines().map(|line| if line.is_empty() { " ".to_string() } else { line.replace('\t', TAB) }).collect()
}

/// A label with the look `code`: text as it was written, a line under a
/// line in the fixed-width font (the one the app carries, so it is there
/// in a browser page too), on the theme's quiet fill with a small
/// surface's padding and corners. A line too long for the box wraps in
/// it. Its quieter words, when it has any, go under the box.
fn written(id: &SharedString, text: &str, about: Option<SharedString>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let look = &cx.global::<CurrentLook>().0;
    let (inset, radius) = (px(look.size(token::SPACE_INSET_SM)), px(look.size(token::RADIUS_SM)));
    let lines = written_lines(text).into_iter().map(|line| div().w_full().child(SharedString::from(line)));
    let boxed = v_flex().w_full().min_w_0().p(inset).rounded(radius).bg(theme.muted).in_style(&text::code(cx)).children(lines);
    let about = about.map(|about| Label::new(about).id(id.clone()).min_w_0().text_color(theme.muted_foreground));
    v_flex().w_full().min_w_0().gap(gap(cx)).child(boxed).children(about).into_any_element()
}

fn link(id: SharedString, text: SharedString, address: SharedString) -> AnyElement {
    Link::new(id).href(address).child(text).into_any_element()
}

fn menu(id: SharedString, label: SharedString, holds: Arc<[Part]>, kept: &Typed) -> AnyElement {
    let kept = kept.clone();
    let item = move |part: &Part| {
        let kept = kept.clone();
        PopupMenuItem::new(shown(part.words.clone())).when_some(part.call.clone(), |item, call| item.on_click(move |_, window, cx| crate::press(call.clone(), &kept, window, cx)))
    };
    Button::new(id)
        .label(label)
        .dropdown_menu(move |menu, _, _| holds.iter().fold(menu, |menu, part| menu.item(item(part))))
        .into_any_element()
}

fn notification(id: SharedString, label: SharedString, message: SharedString, title: Option<SharedString>, look: NotificationLook) -> AnyElement {
    let kind = match look {
        NotificationLook::Info => NotificationType::Info,
        NotificationLook::Success => NotificationType::Success,
        NotificationLook::Warning => NotificationType::Warning,
        NotificationLook::Error => NotificationType::Error,
    };
    Button::new(id)
        .label(label)
        .on_click(move |_, window, cx| {
            let note = Notification::new().with_type(kind).message(message.clone());
            window.push_notification(note.when_some(title.clone(), |note, title| note.title(title)), cx);
        })
        .into_any_element()
}

/// The same on one line, whatever it says: cut at its end, never wrapped.
fn written_line(text: &str, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let look = &cx.global::<CurrentLook>().0;
    let (inset, radius) = (px(look.size(token::SPACE_INSET_SM)), px(look.size(token::RADIUS_SM)));
    let line = div().w_full().min_w_0().truncate().child(SharedString::from(text.replace(['\n', '\t'], " ")));
    div().w_full().min_w_0().p(inset).rounded(radius).bg(theme.muted).in_style(&text::code(cx)).child(line).into_any_element()
}

/// The name of the page shown, from where its file is.
fn page_title(id: SharedString, about: Option<SharedString>, look: PageTitleLook, cx: &App) -> AnyElement {
    /// How much larger the name is at the head of a page that is one box.
    const HERO: f32 = 1.4;
    let source = &cx.global::<CurrentSource>().0;
    let (picture, name) = (crate::icons::of_page(&source.name), source.title());
    let quiet = cx.theme().muted_foreground;
    let titled = style(text::TITLE, cx);
    let is_hero = look == PageTitleLook::Hero;
    let about = about.map(|about| div().min_w_0().text_color(cx.theme().muted_foreground).child(about));
    let name = Label::new(name).id(id).min_w_0().in_style(&if is_hero { titled.times(HERO, 1.25) } else { titled });
    let look = &cx.global::<CurrentLook>().0;
    let (within, around) = (px(look.size(token::SPACE_GAP_SM)), px(look.size(token::SPACE_INSET_LG)));
    v_flex()
        .w_full()
        .min_w_0()
        .gap(within)
        .when(is_hero, |title| title.items_center().text_center().gap(within * 2.).py(around).child(text::sign(picture).size(body(cx) * 2.).text_color(quiet)))
        .child(name)
        .children(about)
        .into_any_element()
}

/// The small button that opens the command palette (`palette/overlay.rs`):
/// its words, and the keys bound to the same in the keys file, when a
/// chord is. A press calls `open_palette`, as that chord does, so the
/// window opens the one palette there is.
fn palette(id: SharedString, hint: Option<SharedString>, kept: &Typed, cx: &App) -> AnyElement {
    let words = hint.unwrap_or_else(|| crate::chat::ink::language(cx).say(word::PALETTE_HINT).into());
    let keys = cx.try_global::<crate::keys::CurrentKeys>().and_then(|keys| crate::keys::chord_for(&keys.0, crate::palette::OPEN, crate::keys::on_a_mac()));
    let chord = keys.map(|keys| kbd(keys.into(), cx));
    let call = Call { tool: crate::palette::OPEN.into(), with: Arc::from([]) };
    let kept = kept.clone();
    Button::new(id)
        .small()
        .outline()
        .accessibility_label(words.clone())
        .child(h_flex().gap(gap(cx)).child(words).children(chord))
        .on_click(move |_, window, cx| crate::press(call.clone(), &kept, window, cx))
        .into_any_element()
}

fn pagination(id: SharedString, pages: f32, kept: &mut Typed, cx: &mut App) -> AnyElement {
    let page = remember(kept, &id, cx, || 1);
    // Arrows instead of words, and three numbers at most: it fits a phone's card.
    Pagination::new(id)
        .compact()
        .visible_pages(3)
        .total_pages(pages as usize)
        .current_page(*page.read(cx))
        .on_click(move |&now, window, cx| set(&page, now, window, cx))
        .into_any_element()
}

fn popover(id: SharedString, text: SharedString, holds: Arc<[Node]>, kept: &Typed) -> AnyElement {
    let kept = kept.clone();
    Popover::new(id.clone())
        .trigger(Button::new(id).label(text))
        .content(move |_, window, cx| stack(&holds, &mut kept.clone(), window, cx))
        .into_any_element()
}

fn progress(id: SharedString, percent: f32) -> AnyElement {
    Progress::new(id).value(percent).into_any_element()
}

/// Which option is picked, by its place.
struct Picks(usize);

/// The place of the part with these words; the first when none has them.
fn begins_at(holds: &[Part], value: Option<&str>) -> usize {
    holds.iter().position(|part| Some(&*part.words) == value).unwrap_or_default()
}

fn radio(id: SharedString, label: Option<SharedString>, value: Option<&str>, holds: &[Part], kept: &mut Typed, cx: &mut App) -> AnyElement {
    let picked = remember(kept, &id, cx, || Picks(begins_at(holds, value)));
    let options = RadioGroup::vertical(id.clone())
        .children(words(holds))
        .selected_index(Some(picked.read(cx).0))
        .on_click(move |&now, window, cx| set(&picked, Picks(now), window, cx));
    under(&id, label, options.into_any_element(), cx)
}

/// A control under its label, when it has one.
fn under(id: &SharedString, label: Option<SharedString>, control: AnyElement, cx: &App) -> AnyElement {
    let Some(label) = label else { return control };
    v_flex().w_full().min_w_0().gap(gap(cx)).child(Label::new(label).id(part(id, "label")).min_w_0()).child(control).into_any_element()
}

fn rating(id: SharedString, stars: f32, label: Option<SharedString>, kept: &mut Typed, cx: &mut App) -> AnyElement {
    let given = remember(kept, &id, cx, || stars as usize);
    let stars = Rating::new(id.clone()).value(*given.read(cx)).on_click(move |&now, window, cx| set(&given, now, window, cx));
    under(&id, label, stars.into_any_element(), cx)
}

/// The least room a name has beside others in a row; with less it has a line of its own.
const NAMED: f32 = 160.;

fn row(holds: &[Node], kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    // Cards side by side share the row and line up at the top, as tiles do,
    // whatever each holds; small things (a name beside its picture) centre.
    let tiles = holds.iter().any(|node| matches!(node.element, Element::Card { .. }));
    let row = h_flex().flex_wrap().w_full().gap(gap(cx)).when(tiles, |row| row.items_start());
    // What is named beside others takes the room they leave, so they stand at the end of the line.
    let words = holds.iter().filter(|node| matches!(node.element, Element::Label { .. })).count();
    let place = |drawn: AnyElement, node: &Node| match &node.element {
        Element::Label { look, .. } if holds.len() > 1 && matches!(look, LabelLook::Name | LabelLook::Heading | LabelLook::Figure) => {
            // (A figure beside a name has its own width: the name says more.)
            let is_own = *look == LabelLook::Figure && words > 1;
            div().when_else(is_own, |place| place.flex_none().max_w_full(), |place| place.flex_1().min_w(px(NAMED))).child(drawn).into_any_element()
        }
        Element::Pick { look: PickLook::Line | PickLook::Code, .. } if holds.len() > 1 => div().flex_1().min_w(px(NAMED)).child(drawn).into_any_element(),
        _ => drawn,
    };
    let drawn: Vec<AnyElement> = inside(holds, kept, window, cx).into_iter().zip(holds).map(|(drawn, node)| place(drawn, node)).collect();
    measured(row, holds, cx).children(drawn).into_any_element()
}

/// What a select keeps: what it offers, and the one picked.
pub type Picked = SelectState<SearchableVec<Offer>>;

/// More to pick from than this, and the list has a box to look for one in.
const MANY: usize = 20;

/// One a select offers: what is kept when it is picked, and what the person reads for it.
#[derive(Clone)]
pub struct Offer {
    value: SharedString,
    title: SharedString,
}

impl SelectItem for Offer {
    type Value = SharedString;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn value(&self) -> &SharedString {
        &self.value
    }
}

fn select(id: SharedString, value: Option<SharedString>, label: Option<SharedString>, holds: &[Part], kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let list = Select::new(&select_state(&id, value, holds, kept, window, cx).0).into_any_element();
    under(&id, label, list, cx)
}

/// What a select keeps, and whether it was made just now.
fn select_state(id: &str, value: Option<SharedString>, holds: &[Part], kept: &mut Typed, window: &mut Window, cx: &mut App) -> (Entity<Picked>, bool) {
    let offers = words(holds);
    let language = cx.global::<CurrentLook>().0.language;
    let at = value.as_ref().and_then(|value| offers.iter().position(|offer| offer == value)).unwrap_or_default();
    // Made again when what it offers or what is picked elsewhere changes.
    let began = format!("{}\n{}\n{}", language.code, value.unwrap_or_default(), offers.join("\n"));
    let is_long = offers.len() > MANY;
    let offers: Vec<Offer> = offers.into_iter().map(|value| Offer { title: frame::said(&value, language).unwrap_or_else(|| value.clone()), value }).collect();
    let mut new = false;
    let state = kept.get_or_make_from(id, &began, || {
        new = true;
        cx.new(|cx| Picked::new(SearchableVec::new(offers), Some(IndexPath::default().row(at)), window, cx).searchable(is_long))
    });
    (state, new)
}

/// A measure of the element's own (`## measures` in its file), as the shown
/// theme has it.
pub fn measured_px(measure: Measure, cx: &App) -> Pixels {
    px(measure.px(&cx.global::<CurrentLook>().0.current().name))
}

/// How many places with nothing in them close a grid: as many as a line
/// can ever hold, so the last line's tiles share it with empty places
/// instead of growing to fill it, and are as wide as those above them.
const EMPTY_PLACES: usize = 16;

/// Tiles of one width, as many in a line as fit (`ui/elements/grid.md`).
/// A line is a wrapping row in which every place wants the measure `tile` and
/// grows by the same share; the empty places after the last tile have no
/// height, so the lines they fill past the last take none. The gap
/// between two lines is under each tile, not between the lines, for the
/// same reason. What says a list is empty (`empty`) takes a whole line,
/// and is said quietly there (`nothing_here`): a grid with no tile is a
/// line of words, not a box as high as the tiles would have been.
fn grid(holds: &[Node], kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let gap = gap(cx);
    // Two fit a phone's column beside one another, one a narrow column of
    // the frame. A tile is as wide as its line lets it be, never narrower
    // than this while there is room.
    // Figures need less, and fill their last line: they are read one by one,
    // not compared down a column, and a wide one has room for its words.
    let is_figures = holds.iter().all(|node| matches!(&node.element, Element::Tile { look: TileLook::Figure, .. }));
    let least = measured_px(measure::GRID_TILE, cx) * if is_figures { 0.8 } else { 1. };
    let place = || div().flex_grow(1.).flex_shrink(1.).flex_basis(least).min_w_0();
    let mut drawn = Vec::with_capacity(holds.len());
    for node in holds {
        let held = match &node.element {
            Element::Empty { title, about, holds } => div().w_full().flex_none().child(nothing_here(shown(title.clone()), about.clone().map(shown), holds, kept, window, cx)),
            _ => place().flex().items_stretch().child(library(node, kept, window, cx)),
        };
        drawn.push(measured(held.pb(gap), std::slice::from_ref(node), cx));
    }
    let empty = (0..if is_figures { 0 } else { EMPTY_PLACES }).map(|_| place().h(px(0.)));
    div().w_full().flex().flex_row().flex_wrap().items_stretch().gap_x(gap).children(drawn).children(empty).into_any_element()
}

/// What a grid says while it has no tile: the words of its `empty` in
/// one quiet line, what they are about quieter after them, then whatever
/// the `empty` holds (a button that leads to where one is added).
fn nothing_here(title: SharedString, about: Option<SharedString>, holds: &[Node], kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let quiet = hsla(cx.global::<CurrentLook>().0.color(token::COLOR_TEXT_SECONDARY));
    let words = [Some(title), about].into_iter().flatten().map(|words| div().min_w_0().text_color(quiet).child(words));
    let row = h_flex().w_full().min_w_0().flex_wrap().gap(gap(cx)).children(words);
    // What is named beside others takes the room they leave, so they stand at the end of the line.
    let words = holds.iter().filter(|node| matches!(node.element, Element::Label { .. })).count();
    let place = |drawn: AnyElement, node: &Node| match &node.element {
        Element::Label { look, .. } if holds.len() > 1 && matches!(look, LabelLook::Name | LabelLook::Heading | LabelLook::Figure) => {
            // (A figure beside a name has its own width: the name says more.)
            let is_own = *look == LabelLook::Figure && words > 1;
            div().when_else(is_own, |place| place.flex_none().max_w_full(), |place| place.flex_1().min_w(px(NAMED))).child(drawn).into_any_element()
        }
        _ => drawn,
    };
    let drawn: Vec<AnyElement> = inside(holds, kept, window, cx).into_iter().zip(holds).map(|(drawn, node)| place(drawn, node)).collect();
    measured(row, holds, cx).children(drawn).into_any_element()
}

/// Columns inside a page's column (`ui/elements/columns.md`): a wrapping
/// row in which a narrow column wants the measure `narrow-column` and barely
/// grows, and a wide one wants `wide-column` and takes nearly all that is
/// left. Each alone on its line takes the line whole, so where they do not
/// fit side by side they follow one another at the full width. (A narrow
/// one holds two tiles side by side; a wide one two as well, and a little
/// more, so both fit beside the frame's own in a laptop's window.)
fn columns(id: &str, holds: &[Part], kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let between = px(cx.global::<CurrentLook>().0.size(token::SPACE_GAP_LG)) * 2.;
    let drawn: Vec<Div> = holds
        .iter()
        .map(|part| {
            let (least, share) = if &*part.words == "narrow" { (measure::COLUMNS_NARROW_COLUMN, 1.) } else { (measure::COLUMNS_WIDE_COLUMN, 1000.) };
            let least = measured_px(least, cx);
            div().flex_grow(share).flex_shrink(1.).flex_basis(least).min_w_0().child(stack(&part.holds, kept, window, cx))
        })
        .collect();
    let row = div().w_full().flex().flex_row().flex_wrap().items_start().gap(between);
    // One of each: as wide as they were drawn last, the narrow one is as
    // the person left it, with its edge to drag.
    let is_narrow: Vec<bool> = holds.iter().map(|part| &*part.words == "narrow").collect();
    let edge = match is_narrow[..] {
        [true, false] => HandleEdge::Trailing,
        [false, true] => HandleEdge::Leading,
        _ => return row.children(drawn).into_any_element(),
    };
    let across = window.use_keyed_state(SharedString::from(format!("{id}, how wide")), cx, |_, _| Pixels::ZERO);
    let seen = across.clone();
    let sees = panes::sees_size(move |size, cx| seen.update(cx, |seen, _| std::mem::replace(seen, size.width) != size.width));
    // The edge is in the middle of the gap: the narrow one has the half before it.
    let half = between / 2.;
    let room = f32::from(*across.read(cx) - half);
    let row = row.relative().child(sees);
    let Some(fitted) = panes::fit(room, &[pane::COLUMNS_NARROW], cx) else { return row.children(drawn).into_any_element() };
    // (Still a row that wraps: `room` is of the drawing before, and the
    // window may be narrower now.)
    let drawn = drawn.into_iter().zip(is_narrow).map(|(column, is_narrow)| match is_narrow {
        true => {
            let column = column.flex_basis(px(fitted[0].size));
            let column = if matches!(edge, HandleEdge::Trailing) { column.pr(half) } else { column.pl(half) };
            // (By its own id: the workspace may show two pages with columns.)
            panes::with_own_handle(SharedString::from(format!("{id}, its edge")), fitted[0], edge, column, window, cx)
        }
        false => column,
    });
    let drawn: Vec<Div> = drawn.collect();
    row.items_stretch().gap(half).children(drawn).into_any_element()
}

/// What a tile says: its name, the line under it, how its thing stands,
/// its measure out of 100, and whether it is the one shown.
struct Said {
    name: SharedString,
    about: Option<SharedString>,
    icon: Option<Words>,
    state: Option<String>,
    meter: Option<f32>,
    open: bool,
}

/// A tile's `meter` as a number from 0 to 100; none for words that are no number.
fn percent(words: &str) -> Option<f32> {
    words.trim().parse::<f32>().ok().filter(|number| number.is_finite()).map(|number| number.clamp(0., 100.))
}

/// How strongly a tile is tinted with its state's colour: enough to read
/// apart from a tile at rest, and little enough that its words keep their
/// contrast on it.
const TILE_TINT: f32 = 0.14;

/// One thing as a tile (`ui/elements/tile.md`): its mark top left, its
/// name under the mark, and quieter words under the name: one line of
/// them, or two where the thing does not run; as a figure, no mark and the name large. A tile whose thing
/// needs the person, works or failed is tinted with that state's colour,
/// the one its mark has (`mark`); one at rest has the theme's quiet fill,
/// and one that ended says its words quieter still. So no state is told
/// by colour alone: the mark's shape and the words say it too.
///
/// It is the library's quiet button inside a filled box, as a line of
/// what runs is (`status_line`): the keyboard reaches and presses it, the
/// pointer's wash is the same, and the one that is open has the fill a
/// picked page has. A screen reader says its name, how it stands and its
/// line. A press calls the tool the component gives it.
fn tile(id: SharedString, said: Said, figure: bool, call: Option<Call>, kept: &Typed, cx: &App) -> AnyElement {
    let look = &cx.global::<CurrentLook>().0;
    let theme = cx.theme();
    let state = said.state.as_deref();
    let marked = state.map(mark);
    let ended = state == Some("ended");
    let quiet = hsla(look.color(if ended { token::COLOR_TEXT_DISABLED } else { token::COLOR_TEXT_SECONDARY }));
    let inset = px(look.size(token::SPACE_INSET_MD));
    let within = px(look.size(token::SPACE_GAP_SM));
    let radius = px(look.size(token::RADIUS_MD));
    // Tinted while its mark is a full dot: something goes on, or is wrong.
    let fill = match marked {
        Some((colour, true)) => hsla(look.color(colour)).opacity(TILE_TINT),
        _ => hsla(look.color(token::COLOR_CARD)),
    };
    let edge = match marked {
        Some((colour, true)) => hsla(look.color(colour)).opacity(TILE_TINT * 2.),
        _ => theme.border,
    };
    let across = body(cx) * 0.6;
    let dot = marked.map(|(colour, full)| {
        let (place, colour) = (div().flex_none().size(across).rounded_full(), hsla(look.color(colour)));
        if full { place.bg(colour) } else { place.border_1().border_color(colour) }
    });
    // The picture stands in a small well of its own, so pictures of any
    // form line up down a grid. The well's height holds on a tile with a
    // mark alone, so every tile of a grid is as high as the next.
    let well = body(cx) * 2.;
    let picture = said.icon.as_deref().map(|icon| {
        let corners = px(look.size(token::RADIUS_SM));
        h_flex().flex_none().size(well).justify_center().rounded(corners).border_1().border_color(theme.border).bg(theme.muted).child(text::picture(icon).size(well * 0.55).text_color(quiet))
    });
    let signs = (!figure && (picture.is_some() || dot.is_some())).then(|| h_flex().w_full().h(well).items_start().justify_between().mb(within).child(div().children(picture)).children(dot));
    let spoken = match (state, &said.about) {
        (Some(state), Some(about)) => format!("{}, {}: {about}", said.name, state.replace('-', " ")),
        (Some(state), None) => format!("{}, {}", said.name, state.replace('-', " ")),
        (None, Some(about)) => format!("{}: {about}", said.name),
        (None, None) => said.name.to_string(),
    };
    // (`min_w_0`, `truncate`: each line is cut with an ellipsis where it is
    // longer than the tile, so every tile of a grid is as high as the next.)
    let name = div().relative().w_full().min_w_0().truncate().map(|name| if figure { name.in_style(&style(text::STAT, cx)) } else { name.in_style(&style(text::LABEL, cx)) });
    let name = name.when(ended, |name| name.text_color(quiet)).child(said.name).children(probe(format!("{id}, its name"), cx));
    // What does not run says its words in up to two lines. The words of what
    // runs change as it goes on, and a line that came and went would move
    // every tile under it, so those keep to one.
    let is_still = state.is_none() && !figure;
    let about = said.about.map(|about| div().relative().w_full().min_w_0().map(|line| if is_still { line.whitespace_normal().line_clamp(2).text_ellipsis() } else { line.truncate() }).in_style(&style(text::SMALL, cx)).text_color(quiet).child(about).children(probe(format!("{id}, its words"), cx)));
    // A small bar at the tile's foot: how much of the most is in use.
    let meter = said.meter.map(|percent| {
        let colour = hsla(look.color(token::COLOR_ACCENT));
        div().w_full().h(px(4.)).rounded_full().bg(colour.opacity(0.2)).child(div().h_full().w(relative(percent / 100.)).rounded_full().bg(colour))
    });
    // (`self_start`: the library centres what a button holds, and a tile beside a higher one is as high.)
    let words = v_flex().w_full().min_w_0().self_start().items_start().gap(within * 0.5).children(signs).child(name).children(about).children(meter);
    let kept = kept.clone();
    let press = Button::new(id)
        .ghost()
        .selected(said.open)
        .accessibility_label(spoken)
        // As wide and as high as the tile, its words at the start: the
        // library makes a button one line high and centres what it holds.
        .w_full()
        .flex_grow(1.)
        .h_auto()
        .min_w_0()
        .rounded(radius)
        .p(inset)
        .justify_start()
        .items_start()
        .child(words)
        .when_some(call, |button, call| button.on_click(move |_, window, cx| crate::press(call.clone(), &kept, window, cx)));
    // (A column, so the button grows to the height its line of the grid has.)
    v_flex().w_full().min_w_0().rounded(radius).border_1().border_color(edge).bg(fill).child(press).into_any_element()
}

fn separator() -> AnyElement {
    Separator::horizontal().w_full().into_any_element()
}

/// The mark of a `status-line`, by the word for how its thing stands: the
/// theme's colour for it, and whether the mark is a full dot or a ring. A
/// full dot is for what is going on or needs someone (it needs the
/// person, it works, it failed); a ring for what is at rest (it waits, it
/// ended). Of what is kept, a full dot is the person's own. So no state is told by its colour alone: the ring, and the
/// words beside it, say it too. A word that is no state is at rest.
fn mark(state: &str) -> (dry_core::ColourToken, bool) {
    match state {
        "needs-you" => (token::COLOR_WARNING, true),
        "working" => (token::COLOR_GLOW, true),
        "failed" => (token::COLOR_ERROR, true),
        "ended" | "shipped" => (token::COLOR_TEXT_DISABLED, false),
        "yours" | "changed" => (token::COLOR_ACCENT, true),
        _ => (token::COLOR_TEXT_SECONDARY, false),
    }
}

/// The mark of what has this state (`mark`), half as large as the body's
/// words, so that it grows with them.
fn dot(state: &str, cx: &App) -> Div {
    let look = &cx.global::<CurrentLook>().0;
    let (colour, full) = mark(state);
    let colour = hsla(look.color(colour));
    div().flex_none().size(body(cx) * 0.5).rounded_full().map(|dot| if full { dot.bg(colour) } else { dot.border_1().border_color(colour) })
}

/// While `dry --check` lays the page out (`Probe`), a layer recording its
/// parent's box under `id`; nothing otherwise. The parent is `relative`.
pub fn probe(id: String, cx: &App) -> Option<impl IntoElement + use<>> {
    cx.has_global::<Probe>().then(|| gpui::canvas(move |bounds, _, cx| cx.global_mut::<Probe>().boxes.push((id, bounds)), |_, _, _, _| {}).absolute().inset_0())
}

/// One thing that runs, in a line of a list: its mark (`mark`), its name
/// beside it, and under the name what it is doing, quieter. Each is cut
/// with an ellipsis where it is longer than the line, so a line is as
/// high whatever it says.
///
/// It is the library's quiet button with these inside it, as a line of
/// the page list is (`frame.rs`): so the one that is open has the fill a
/// picked page has, the pointer's wash is the same, and the keyboard
/// reaches it and presses it as it does any button. A screen reader says
/// its name, how it stands and what it is doing. A press calls the tool
/// the component gives it.
// (`allow`: each value of the element is an argument, as for the others.)
#[allow(clippy::too_many_arguments)]
fn status_line(id: SharedString, name: SharedString, about: Option<SharedString>, state: &str, open: bool, call: Option<Call>, kept: &Typed, cx: &App) -> AnyElement {
    let look = &cx.global::<CurrentLook>().0;
    let quiet = hsla(look.color(token::COLOR_TEXT_SECONDARY));
    let inset = px(look.size(token::SPACE_INSET_SM));
    let (between, around) = (px(look.size(token::SPACE_GAP_MD)), px(look.size(token::SPACE_GAP_SM)));
    let across = body(cx) * 0.5;
    let dot = dot(state, cx);
    let stands = crate::chat::ink::language(cx).say(match state {
        "needs-you" => word::PANES_STATE_NEEDS_YOU,
        "working" => word::PANES_STATE_WORKING,
        "failed" => word::PANES_STATE_FAILED,
        "ended" => word::PANES_STATE_ENDED,
        _ => word::PANES_STATE_WAITING,
    });
    let said = match &about {
        Some(about) => format!("{name}, {stands}: {about}"),
        None => format!("{name}, {stands}"),
    };
    // (`min_w_0`: free to be narrower than its words, which `truncate`
    // then cuts to one line with an ellipsis instead of pushing past.)
    let named = div().relative().flex_1().min_w_0().truncate().child(name).children(probe(format!("{id}, its name"), cx));
    let first = h_flex().w_full().min_w_0().gap(between).child(dot).child(named);
    // Under the name, not under the mark; a size below a button's own
    // words, which the name has, so the two are told apart by more than
    // their colour.
    let second = about.map(|about| div().relative().w_full().min_w_0().pl(across + between).truncate().in_style(&style(text::NOTE, cx)).text_color(quiet).child(about).children(probe(format!("{id}, its words"), cx)));
    let kept = kept.clone();
    Button::new(id)
        .ghost()
        .selected(open)
        .accessibility_label(said)
        // As wide as its place, as high as its two lines, its words at the
        // start: the library makes a button one line high and centres it.
        .w_full()
        .min_w_0()
        .h_auto()
        .px(inset)
        .py(around)
        .justify_start()
        .child(v_flex().w_full().min_w_0().items_start().child(first).children(second))
        .when_some(call, |button, call| button.on_click(move |_, window, cx| crate::press(call.clone(), &kept, window, cx)))
        .into_any_element()
}

/// Its words take the room the control leaves. A control that fills what it
/// is given (a list, a box to type in) gets a third, and never less than it
/// needs; others, their own width. Where that leaves the words less than
/// `WORDS`, the control goes on a line of its own under them, all of it wide.
fn setting(id: &SharedString, title: SharedString, about: Option<SharedString>, holds: &[Node], kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let fills = holds.iter().any(|node| match &node.element {
        Element::Select { .. } | Element::Input { .. } | Element::FolderPicker { .. } => true,
        Element::Change { value } => !matches!(value.control.element, Element::Switch { .. }),
        _ => false,
    });
    let quiet = cx.theme().muted_foreground;
    const WORDS: f32 = 130.;
    // (They grow a thousand to one: beside the words the control stays as wide as it wants, and alone it takes the line.)
    let words = v_flex().flex_grow(1000.).flex_shrink(1.).flex_basis(px(WORDS)).min_w_0().child(Label::new(title).id(part(id, "title"))).children(about.map(|about| Label::new(about).id(part(id, "about")).text_color(quiet)));
    let control = h_flex().flex_none().justify_end().gap(gap(cx)).when(fills, |control| control.flex_grow(1.).flex_basis(relative(1. / 3.)));
    let control = measured(control, holds, cx).children(inside(holds, kept, window, cx));
    let row = h_flex().flex_wrap().w_full().gap(gap(cx)).child(words).child(control);
    let row = match (cx.has_global::<Probe>(), holds.len()) {
        // The control's boxes were recorded just before: none lies over the words.
        (true, held @ 1..) => row.on_children_prepainted(move |bounds, _, cx| {
            let probe = cx.global_mut::<Probe>();
            let last = probe.boxes.len().saturating_sub(held);
            let over = probe.boxes[last..].iter().filter(|(_, one)| {
                let shared = one.intersect(&bounds[0]);
                shared.size.width > px(0.5) && shared.size.height > px(0.5)
            });
            probe.cramped.extend(over.map(|(id, _)| format!("{id} lies over the words beside it")).collect::<Vec<_>>());
        }),
        _ => row,
    };
    row.into_any_element()
}

fn sheet(id: SharedString, text: SharedString, title: SharedString, holds: Arc<[Node]>, kept: &Typed) -> AnyElement {
    let kept = kept.clone();
    Button::new(id)
        .label(text)
        .on_click(move |_, window, cx| {
            let (title, holds, kept) = (title.clone(), holds.clone(), kept.clone());
            window.open_sheet(cx, move |sheet, window, cx| sheet.title(title.clone()).child(body_text(cx).child(stack(&holds, &mut kept.clone(), window, cx))));
        })
        .into_any_element()
}

fn shimmer(id: SharedString, text: SharedString) -> AnyElement {
    ShimmerText::new(text).id(id).into_any_element()
}

fn skeleton() -> AnyElement {
    Skeleton::new().w_full().into_any_element()
}

/// The numbers a slider goes between, as its page gives them.
struct Range {
    min: Option<f32>,
    max: Option<f32>,
    step: Option<f32>,
    value: Option<f32>,
}

fn slider(id: SharedString, label: SharedString, range: Range, kept: &mut Typed, cx: &mut App) -> AnyElement {
    let (min, max) = (range.min.unwrap_or(0.), range.max.unwrap_or(100.));
    let step = range.step.filter(|step| *step > 0.).unwrap_or(1.);
    let state = kept.get_or_make(&id, || cx.new(|_| SliderState::new().min(min).max(max).step(step).default_value(range.value.unwrap_or(min))));
    let now = number(state.read(cx));
    let words = h_flex().w_full().gap(gap(cx)).child(div().flex_1().min_w_0().child(Label::new(label.clone()).id(part(&id, "label")))).child(Label::new(now).id(part(&id, "number")).flex_none());
    v_flex().w_full().gap(gap(cx)).child(words).child(Slider::new(&state).accessibility_label(label)).into_any_element()
}

/// The number a slider is at, with as many decimals as its step has: 20.5,
/// never 20.500002.
fn number(slider: &SliderState) -> String {
    in_steps(slider.value().end(), slider.step_value())
}

fn in_steps(value: f32, step: f32) -> String {
    let step = step.to_string();
    let decimals = step.split_once('.').map_or(0, |(_, decimals)| decimals.len());
    format!("{value:.decimals$}")
}

/// What stands in the control `node`, in words: what the person set, or
/// what it begins with while it was not drawn yet (it is in a tab nobody
/// opened). None when it is no control.
pub fn value_of(node: &Node, kept: &Typed, cx: &App) -> Option<String> {
    set_in(node, kept, cx).or_else(|| begins_with(node))
}

fn set_in(node: &Node, kept: &Typed, cx: &App) -> Option<String> {
    let id = &*node.id;
    let of = |parts: &[Part], at: usize| parts.get(at).map(|part| part.words.to_string());
    match &node.element {
        Element::Slider { .. } => kept.find::<SliderState>(id).map(|slider| number(slider.read(cx))),
        Element::Input { look: InputLook::Lines, .. } => kept.find::<EditorState>(id).map(|lines| lines.read(cx).value().to_string()),
        Element::Input { look: InputLook::Date, .. } => day_in(id, kept, cx),
        Element::Input { .. } => kept.find::<InputState>(id).map(|input| input.read(cx).value().to_string()),
        Element::Select { .. } => kept.find::<Picked>(id)?.read(cx).selected_value().map(|picked| picked.to_string()),
        Element::Radio { holds, .. } => of(holds, kept.find::<Picks>(id)?.read(cx).0),
        Element::Stepper { holds, .. } => of(holds, *kept.find::<usize>(id)?.read(cx)),
        Element::Switch { .. } | Element::Checkbox { .. } => turned_in(id, kept, cx),
        Element::Rating { .. } => kept.find::<usize>(id).map(|stars| stars.read(cx).to_string()),
        Element::ColorPicker { .. } => kept.find::<ColorPickerState>(id)?.read(cx).value().map(colour_text),
        _ => None,
    }
}

/// What a control has in it before the person sets anything.
pub fn begins_with(node: &Node) -> Option<String> {
    let of = |parts: &[Part], value: Option<&str>| parts.get(begins_at(parts, value)).map(|part| part.words.to_string()).unwrap_or_default();
    match &node.element {
        Element::Slider { min, step, value, .. } => Some(in_steps(value.or(*min).unwrap_or(0.), step.unwrap_or(1.))),
        Element::Input { value, .. } => Some(value.as_deref().unwrap_or_default().to_string()),
        Element::Select { value, holds, .. } | Element::Radio { value, holds, .. } | Element::Stepper { value, holds, .. } => Some(of(holds, value.as_deref())),
        Element::Switch { on, .. } | Element::Checkbox { on, .. } => Some(yes(*on)),
        Element::Rating { stars, .. } => Some((*stars as usize).to_string()),
        // Written as one the person picks is (`colour_text`), or it would count as theirs.
        Element::ColorPicker { value, .. } => Some(value.as_deref().and_then(dry_core::Rgba::parse).map_or("none".to_string(), dry_core::Rgba::to_text)),
        _ => None,
    }
}

fn yes(on: bool) -> String {
    if on { "yes" } else { "no" }.to_string()
}

fn spinner(size: Size) -> AnyElement {
    Spinner::new().with_size(library_size(size)).into_any_element()
}

fn stepper(id: SharedString, label: Option<SharedString>, value: Option<&str>, holds: &[Part], kept: &mut Typed, cx: &mut App) -> AnyElement {
    let step = remember(kept, &id, cx, || begins_at(holds, value));
    let steps = Stepper::new(id.clone())
        .w_full()
        .items(holds.iter().map(|part| StepperItem::new().child(shown(part.words.clone()))))
        .selected_index(*step.read(cx))
        .on_click(move |&now, window, cx| set(&step, now, window, cx));
    under(&id, label, steps.into_any_element(), cx)
}

fn switch(id: SharedString, label: Option<SharedString>, on: bool, kept: &mut Typed, cx: &mut App) -> AnyElement {
    let turned = turned(&id, on, kept, cx);
    Switch::new(id)
        .when_some(label, |switch, label| switch.label(label))
        .checked(*turned.read(cx))
        .on_click(move |&now, window, cx| set(&turned, now, window, cx))
        .into_any_element()
}

fn tab(id: SharedString, holds: &[Part], kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let picked = remember(kept, &id, cx, || 0);
    // A live piece may have fewer tabs than when this one was picked.
    let now = (*picked.read(cx)).min(holds.len().saturating_sub(1));
    let bar = TabBar::new(id)
        .children(holds.iter().map(|part| Tab::new().label(shown(part.words.clone()))))
        .selected_index(now)
        .on_click(move |&now, window, cx| set(&picked, now, window, cx));
    let shown = holds.get(now).map(|part| stack(&part.holds, kept, window, cx));
    v_flex().w_full().gap(gap(cx)).child(bar).children(shown).into_any_element()
}

/// The least width of a table's column, in px: a few words to a line. A
/// table with more columns than its place has room for scrolls sideways.
const LEAST_COLUMN: f32 = 96.;

/// Things compared (`ui/elements/table.md`): the columns' names, then a
/// row for each, every column as wide as the next, long words wrapped.
/// One name is no column's but the table's: its title.
fn table(id: SharedString, columns: &str, holds: &[Part], cx: &App) -> AnyElement {
    let names = cells(columns);
    let titled = names.len() == 1;
    let columns = if titled { holds.first().map_or(1, |part| cells(&part.words).len()) } else { names.len() };
    let least = px(LEAST_COLUMN * columns as f32);
    let title = titled.then(|| SharedString::from(names[0].to_string()));
    let names = names.iter().map(|name| TableHead::new().child(SharedString::from(name.to_string())));
    let head = (!titled).then(|| TableHeader::new().child(TableRow::new().children(names)));
    // A page's row may have fewer cells than there are columns, or more.
    let row = |part: &Part| {
        let given = cells(&part.words);
        let cell = |at: usize| TableCell::new().child(SharedString::from(given.get(at).copied().unwrap_or_default().to_string()));
        TableRow::new().children((0..columns).map(cell).collect::<Vec<_>>())
    };
    let table = Table::new().id(format!("{id}, its table")).children(head).child(TableBody::new().children(holds.iter().map(row)));
    let table = div().id(id.clone()).w_full().overflow_x_scroll().child(div().w_full().min_w(least).child(table));
    under(&id, title, table.into_any_element(), cx)
}

/// How high a line chart is, how thick its lines are, and how large the dot of a number.
const CHART_HIGH: f32 = 180.;
const CHART_LINE: f32 = 2.;
const CHART_DOT: f32 = 7.;
/// More rows than this, and a line has no dots: they would hide it.
const MOST_DOTS: usize = 31;
/// The most names under a line chart.
const MOST_NAMES: usize = 6;

/// The colour of each column of a chart: the theme's own, told apart by how light they are, not by their hue
/// alone.
fn series(cx: &App) -> [gpui::Hsla; chart::MOST_SERIES] {
    let look = &cx.global::<CurrentLook>().0;
    let accent = hsla(look.color(token::COLOR_ACCENT));
    [accent, hsla(look.color(token::COLOR_TEXT_SECONDARY)), accent.opacity(0.45), hsla(look.color(token::COLOR_TEXT_PRIMARY))]
}

/// Numbers drawn: the scale, the names and the colours are made here (`chart::Chart` reads the rows).
fn chart(id: SharedString, columns: &str, look: ChartLook, holds: &[Part], window: &mut Window, cx: &mut App) -> AnyElement {
    // (A page and a reply are checked before they are drawn.)
    let read = match Chart::read(columns, holds.iter().map(|part| &*part.words)) {
        Ok(read) => read,
        Err(why) => return Label::new(why).id(id).into_any_element(),
    };
    let colours = series(cx);
    let dot = |colour: gpui::Hsla| div().flex_none().size(px(CHART_DOT)).rounded_full().bg(colour);
    let named = |(name, colour): (&String, gpui::Hsla)| h_flex().gap(px(6.)).child(dot(colour)).child(SharedString::from(name.clone()));
    // One column needs no dot to be told by: its name heads the chart.
    let title = read.title.clone().or_else(|| (read.names.len() == 1).then(|| read.names[0].clone())).map(SharedString::from);
    let legend = (read.names.len() > 1).then(|| h_flex().flex_wrap().gap_x(gap(cx)).in_style(&style(text::SMALL, cx)).children(read.names.iter().zip(colours).map(named)));
    let said = SharedString::from(read.said().join(". "));
    let drawn = match look {
        ChartLook::Bars => drawn_bars(&id, &read, colours, window, cx),
        ChartLook::Lines => drawn_lines(&id, &read, colours, window, cx),
    };
    let chart = v_flex().id(id.clone()).w_full().min_w_0().gap(gap(cx)).role(gpui::Role::Image).aria_label(said).children(legend).child(drawn);
    under(&id, title, chart.into_any_element(), cx)
}

/// A line for each number: the row's name, its bar from zero, and the number as it was written. So a long
/// name and many rows have their place in a narrow window too.
fn drawn_bars(id: &str, read: &Chart, colours: [gpui::Hsla; chart::MOST_SERIES], window: &mut Window, cx: &mut App) -> AnyElement {
    const HIGH: f32 = 10.;
    let small = style(text::SMALL, cx);
    let size = small.size.unwrap_or_else(|| body(cx));
    let widest = |words: &mut dyn Iterator<Item = &str>| words.map(|words| width_of(words, size, window, cx)).fold(0., f32::max).ceil() + 1.;
    let names = widest(&mut read.rows.iter().map(|row| row.label.as_str())).min(140.);
    let numbers = widest(&mut read.rows.iter().flat_map(|row| &row.cells).map(|cell| cell.words.as_str())).min(110.);
    let (least, most) = read.from_zero();
    let across = if most > least { most - least } else { 1. };
    let quiet = hsla(cx.global::<CurrentLook>().0.color(token::COLOR_TEXT_SECONDARY));
    let track = hsla(cx.global::<CurrentLook>().0.color(token::COLOR_OVERLAY_HOVER));
    let bar = |cell: &chart::Cell, colour: gpui::Hsla| {
        let part = cell.number.map(|number| (((number.min(0.) - least) / across) as f32, (number.abs() / across) as f32));
        let bar = part.map(|(from, long)| div().absolute().top_0().bottom_0().left(relative(from)).w(relative(long)).rounded(px(2.)).bg(colour));
        h_flex()
            .w_full()
            .gap(px(8.))
            .child(div().relative().flex_1().min_w_0().h(px(HIGH)).rounded(px(2.)).bg(track).children(bar))
            .child(div().flex_none().w(px(numbers)).truncate().text_right().child(SharedString::from(cell.words.clone())))
    };
    let row = |(at, row): (usize, &chart::Row)| {
        h_flex()
            .id(SharedString::from(format!("{id}, row {at}")))
            .w_full()
            .gap(px(12.))
            .child(div().flex_none().w(px(names)).truncate().text_color(quiet).child(SharedString::from(row.label.clone())))
            .child(v_flex().flex_1().min_w_0().gap(px(2.)).children(row.cells.iter().zip(colours).map(|(cell, colour)| bar(cell, colour))))
    };
    v_flex().w_full().gap(px(if read.across() > 1 { 12. } else { 6. })).in_style(&small).children(read.rows.iter().enumerate().map(row)).into_any_element()
}

/// A line for each column, over steps a person counts in. What a row says is told where the pointer is over it.
fn drawn_lines(id: &str, read: &Chart, colours: [gpui::Hsla; chart::MOST_SERIES], window: &mut Window, cx: &mut App) -> AnyElement {
    let small = style(text::SMALL, cx);
    let size = small.size.unwrap_or_else(|| body(cx));
    let steps = read.steps();
    let (least, most, step) = (steps[0], steps[steps.len() - 1], steps[1] - steps[0]);
    let part = move |number: f64| ((number - least) / (most - least)) as f32;
    let words: Vec<String> = steps.iter().map(|number| chart::short(*number, step)).collect();
    let beside = words.iter().map(|words| width_of(words, size, window, cx)).fold(0., f32::max).ceil() + 1.;
    let look = &cx.global::<CurrentLook>().0;
    let (quiet, rule) = (hsla(look.color(token::COLOR_TEXT_SECONDARY)), hsla(look.color(token::COLOR_BORDER)));
    let count = read.rows.len();
    // A row stands in the middle of its share of the width.
    let place = move |at: usize| (at as f32 + 0.5) / count as f32;

    let line_high = size * 1.4;
    let numbers = steps.iter().zip(words).map(|(number, words)| div().absolute().right_0().bottom(relative(part(*number))).mb(-line_high / 2.).h(line_high).flex().items_center().child(SharedString::from(words)));
    let rules = steps.iter().map(|number| div().absolute().left_0().right_0().bottom(relative(part(*number))).h(px(1.)).bg(rule));
    let points: Vec<Vec<Option<f32>>> = (0..read.across()).map(|series| read.rows.iter().map(|row| row.cells[series].number.map(part)).collect()).collect();
    let dots = points.iter().zip(colours).filter(|_| count <= MOST_DOTS).flat_map(|(series, colour)| {
        let dot = move |(at, high): (usize, &Option<f32>)| high.map(|high| div().absolute().left(relative(place(at))).bottom(relative(high)).ml(px(-CHART_DOT / 2.)).mb(px(-CHART_DOT / 2.)).size(px(CHART_DOT)).rounded_full().bg(colour));
        series.iter().enumerate().filter_map(dot).collect::<Vec<_>>()
    });
    let drawn = points.clone();
    let paint = move |bounds: gpui::Bounds<Pixels>, _: (), window: &mut Window, _: &mut App| {
        for (series, colour) in drawn.iter().zip(colours) {
            // (Where a number is not known the line is broken, and goes on after it.)
            for piece in series.iter().enumerate().collect::<Vec<_>>().split(|(_, high)| high.is_none()).filter(|piece| piece.len() > 1) {
                let mut path = gpui::PathBuilder::stroke(px(CHART_LINE));
                for (index, (at, high)) in piece.iter().enumerate() {
                    let to = bounds.origin + gpui::point(bounds.size.width * place(*at), bounds.size.height * (1. - high.unwrap_or_default()));
                    if index == 0 { path.move_to(to) } else { path.line_to(to) }
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, colour);
                }
            }
        }
    };
    let told = |at: usize| {
        let row = &read.rows[at];
        let words = SharedString::from(chart::said(&row.label, &read.names, row.cells.iter().map(|cell| cell.words.as_str())));
        div().id(SharedString::from(format!("{id}, row {at}"))).flex_1().h_full().tooltip(move |window, cx| Tooltip::new(words.clone()).build(window, cx))
    };
    let plot = div()
        .relative()
        .flex_1()
        .min_w_0()
        .h_full()
        .children(rules)
        .child(gpui::canvas(|_, _, _| (), paint).absolute().inset_0())
        .children(dots)
        .child(h_flex().absolute().inset_0().children((0..count).map(told)));
    // As many names as there is room for, the first among them, each under its row.
    let each = count.div_ceil(MOST_NAMES);
    let name = |at: usize| {
        let wide = each as f32 / count as f32;
        div().absolute().left(relative(place(at) - wide / 2.)).w(relative(wide)).truncate().text_center().child(SharedString::from(read.rows[at].label.clone()))
    };
    let names = div().relative().w_full().h(line_high).children((0..count).step_by(each).map(name));
    let side = div().relative().flex_none().w(px(beside)).h_full().children(numbers);
    v_flex()
        .w_full()
        .gap(px(6.))
        .pt(line_high / 2.)
        .in_style(&small)
        .text_color(quiet)
        .child(h_flex().w_full().h(px(CHART_HIGH)).gap(px(8.)).child(side).child(plot))
        .child(div().w_full().pl(px(beside + 8.)).child(names))
        .into_any_element()
}

fn tag(text: SharedString, look: TagLook, size: Size) -> AnyElement {
    let tag = match look {
        TagLook::Primary => Tag::primary(),
        TagLook::Quiet => Tag::secondary(),
        TagLook::Success => Tag::success(),
        TagLook::Warning => Tag::warning(),
        TagLook::Danger => Tag::danger(),
    };
    tag.with_size(library_size(size)).child(text).into_any_element()
}

/// The screen of the terminal `which`, and the keyboard for its program:
/// drawn by `terminal/`, which keeps its own state by this element's id.
fn terminal(id: SharedString, which: SharedString, look: TerminalLook, kept: &mut Typed, cx: &mut App) -> AnyElement {
    crate::terminal::draw(&id, &which, look == TerminalLook::Fill, kept, cx)
}

fn tooltip(id: SharedString, text: SharedString, holds: &[Node], kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    h_flex()
        .id(id)
        .tooltip(move |window, cx| Tooltip::new(text.clone()).build(window, cx))
        .children(inside(holds, kept, window, cx))
        .into_any_element()
}

/// The panes of the workspace (`workspace/drawn.rs`): the layout the app
/// keeps, or, asked for `sample`, the gallery's fixed one.
fn workspace(id: SharedString, layout: Option<&str>, kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    crate::workspace::drawn::draw(&id, layout == Some(crate::terminal::sample::ID), kept, window, cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only a terminal that fills takes its column's height: the fixed
    /// one, and every other element, is as high as what it shows.
    #[cfg(not(target_family = "wasm"))]
    #[gpui::test]
    fn only_a_terminal_with_the_look_fill_takes_the_height_its_column_has_left(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            let node = |element: Element| Node { id: "sessions/content/2".into(), region: Region::Content, element };
            assert!(fills(&node(Element::Terminal { id: "shell-1".into(), look: TerminalLook::Fill }), cx));
            assert!(!fills(&node(Element::Terminal { id: "sample".into(), look: TerminalLook::Fixed }), cx));
            assert!(!fills(&node(Element::Separator), cx));
            // And the workspace, which shares that height among its panes.
            assert!(fills(&node(Element::Workspace { layout: None }), cx));
        });
    }

    /// Each state has a mark of its own: what is going on or needs
    /// someone is a full dot, what is at rest a ring, and the three
    /// colours that ask for a look are the theme's for them.
    #[test]
    fn each_state_of_a_status_line_has_its_mark() {
        assert_eq!(mark("needs-you"), (token::COLOR_WARNING, true));
        assert_eq!(mark("working"), (token::COLOR_GLOW, true));
        assert_eq!(mark("failed"), (token::COLOR_ERROR, true));
        assert_eq!(mark("waiting"), (token::COLOR_TEXT_SECONDARY, false));
        assert_eq!(mark("ended"), (token::COLOR_TEXT_DISABLED, false));
        // A word that is no state is drawn as one that waits.
        assert_eq!(mark("asleep"), mark("waiting"));
        // The words the app fills the list with are the ones drawn.
        use crate::running::State;
        let marks: Vec<(dry_core::ColourToken, bool)> = [State::NeedsYou, State::Working, State::Waiting, State::Failed, State::Ended].iter().map(|state| mark(state.word())).collect();
        for (at, one) in marks.iter().enumerate() {
            assert!(!marks[..at].contains(one), "two states are drawn alike: {marks:?}");
        }
    }

    /// Text shown as written keeps every line, the empty ones too, and
    /// its indents: a plan's check boxes stay under one another.
    #[test]
    fn text_shown_as_written_keeps_its_lines_its_indents_and_its_empty_lines() {
        let plan = "- [x] Read notes.txt\n  - [ ] Count its lines\n\n\tProof: wc -l says 20\n";
        assert_eq!(written_lines(plan), ["- [x] Read notes.txt", "  - [ ] Count its lines", " ", "    Proof: wc -l says 20"]);
        assert!(written_lines("").is_empty());
    }
}
