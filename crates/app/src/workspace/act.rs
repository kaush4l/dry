//! What the workspace's tools do, on the state kept in a store: read the
//! layout, change it (`moves.rs`), keep it, and answer in a sentence.
//! `tools/workspace.rs` is their place in the one table of tools; a
//! press, a chord, a line of the palette, `dry --call` and a model all
//! come through there, so nothing here knows who asked.
//!
//! ```text
//!   a tool ──► change: written::read ──► without_the_gone ──► moves::… ──► written::keep
//!                                                              │ refused: a sentence, nothing kept
//!                                                              ▼
//!                                              "pane 2 of 3 …: row(50 … | 50 *…)"
//! ```
//!
//! A tool that makes one more pane also asks whether it would fit what
//! the window last gave the workspace (`boxes::too_small`). No window:
//! nothing to ask, and the drawing shows what fits when there is one.

use dry_core::Record;
use dry_core::ui::Ui;
use serde_json::json;

use super::moves::{self, Place, Side, Tab, To};
use super::{Kind, Layout, PAGE, Thing, boxes, said, written};
use crate::instances::steered::Steered;
use crate::store::Store;
use crate::{state, tools};

/// Whether `thing` is there to show: a session kept, an instance shown,
/// an artifact's instance, a page the app has (but the workspace's own,
/// which holds the panes and is no tab of itself).
pub fn exists(store: &dyn Store, steered: &dyn Steered, ui: &Ui, thing: &Thing) -> bool {
    match thing.kind {
        Kind::Session => crate::sessions::read(store, &thing.id).is_ok(),
        Kind::Instance => steered.open(&thing.id).is_some(),
        Kind::Artifact => thing.id.split_once('/').is_some_and(|(instance, name)| !name.is_empty() && steered.open(instance).is_some()),
        Kind::Page => thing.id != PAGE && ui.page(&thing.id).is_ok(),
    }
}

/// `layout` without the tabs of things that are gone.
pub fn without_the_gone(layout: &Layout, store: &dyn Store, steered: &dyn Steered, ui: &Ui) -> Layout {
    moves::without(layout, |thing| !exists(store, steered, ui, thing))
}

/// The layout kept in `store`, as it is read everywhere: without what is gone.
pub fn layout(store: &dyn Store, steered: &dyn Steered) -> Layout {
    without_the_gone(&written::read(store).0, store, steered, &state::ui(store, &mut Vec::new()))
}

/// Read the layout, make `change` of it, and keep what it gives. Refused,
/// nothing is kept.
fn change(store: &dyn Store, steered: &dyn Steered, change: impl FnOnce(&Layout) -> Result<Layout, String>) -> Result<Layout, String> {
    let made = change(&layout(store, steered))?;
    written::keep(store, &made)?;
    Ok(made)
}

/// What a tool answers: what it did, and the layout as it is now, in one
/// line (`said`): panes in reading order, the shown tab of each in
/// brackets, the focused pane starred.
fn answer(did: &str, layout: &Layout) -> String {
    format!("{did}. The workspace now: {}", said(layout))
}

/// "pane 2 of 3".
fn pane_of(layout: &Layout) -> String {
    format!("pane {} of {}", layout.focus + 1, layout.count())
}

/// The pane a tool's `to` names: `next`, `previous`, or a number.
fn pane_named(to: &str) -> Result<To, String> {
    match to.trim() {
        "next" => Ok(To::Next),
        "previous" => Ok(To::Previous),
        number => number.parse::<f64>().ok().filter(|number| number.fract() == 0. && *number >= 0.).map(|number| To::Number(number as usize)).ok_or_else(|| format!("{to}: say which pane: next, previous, or its number (1 is the first)")),
    }
}

/// The side a tool's `way` names: `right` or `down`.
fn side_named(way: &str) -> Result<Side, String> {
    match way.trim() {
        "right" => Ok(Side::Right),
        "down" => Ok(Side::Down),
        other => Err(format!("{other}: a pane is split to the right or down")),
    }
}

/// The thing a tool names by its kind and its id, when it is there.
fn thing_named(store: &dyn Store, steered: &dyn Steered, kind: &str, id: &str) -> Result<Thing, String> {
    let thing = Thing::read(&format!("{}:{}", kind.trim(), id.trim()))?;
    if thing.kind == Kind::Page && thing.id == PAGE {
        return Err("The workspace is where the panes are: it is not a tab of itself.".to_string());
    }
    let hint = match thing.kind {
        Kind::Session => "a session's id, as in shell-1",
        Kind::Instance => "an instance's id, as in helper-1",
        Kind::Artifact => "an instance's id, a slash and the artifact's name, as in helper-1/plan",
        Kind::Page => "a page's name, as in settings/keys",
    };
    match exists(store, steered, &state::ui(store, &mut Vec::new()), &thing) {
        true => Ok(thing),
        false => Err(format!("{}: no {} by that id ({hint})", thing.id, thing.kind.word())),
    }
}

/// Open the thing of `kind` with the id `id` in the workspace, and show
/// the workspace: as a tab of the focused pane, or (`place`: `right`,
/// `down`) in a new pane beside it. One open already is shown where it is.
pub fn open(store: &dyn Store, steered: &dyn Steered, kind: &str, id: &str, place: Option<&str>) -> Result<String, String> {
    let thing = thing_named(store, steered, kind, id)?;
    let place = match place.map(str::trim).filter(|place| !place.is_empty()) {
        None | Some("here") => Place::Here,
        Some(side) => Place::Beside(side_named(side).map_err(|_| format!("{side}: it opens here (a tab of the focused pane), or in a new pane at the right or down"))?),
    };
    let made = change(store, steered, |layout| {
        let made = moves::open(layout, &thing, place)?;
        match boxes::too_small(&made, boxes::seen().as_ref()).filter(|_| made.count() > layout.count()) {
            Some(why) => Err(why),
            None => Ok(made),
        }
    })?;
    // The workspace is the page shown; and a session or an instance is
    // also the one its own page has open, so an ended session is started
    // again, as a press on its line always did.
    let mut picks = serde_json::Map::from_iter([("page".to_string(), json!(PAGE))]);
    match thing.kind {
        Kind::Session => _ = picks.insert("session".to_string(), json!(thing.id)),
        Kind::Instance => _ = picks.insert("instance".to_string(), json!(thing.id)),
        Kind::Artifact | Kind::Page => {}
    }
    tools::call_on(store, steered, "set_preferences", picks.into())?;
    Ok(answer(&format!("{}: shown in {}", thing.written(), pane_of(&made)), &made))
}

/// A press on a line of what runs: the thing with the id `id`, whose own
/// page is `own` (the instance page, the server page), becomes a tab
/// of the focused pane, or is shown where it is a tab already. Gives the
/// page that shows it: the workspace.
pub fn listed(store: &dyn Store, steered: &dyn Steered, own: &str, id: &str) -> Result<&'static str, String> {
    let kind = if own == crate::running::INSTANCE_PAGE { Kind::Instance } else { Kind::Session };
    let thing = Thing::new(kind, id);
    change(store, steered, |layout| moves::open(layout, &thing, Place::Here))?;
    Ok(PAGE)
}

/// A session was started: it is a tab of the focused pane from now on,
/// shown, whichever page is. (Started from an empty pane's own buttons,
/// that is where it appears.) A layout that cannot be kept changes
/// nothing about the session, so nothing is said of it here.
pub fn started(store: &dyn Store, steered: &dyn Steered, id: &str) {
    let thing = Thing::new(Kind::Session, id);
    let _ = change(store, steered, |layout| moves::open(layout, &thing, Place::Here));
}

/// The records of `running` as they are while the page `page` is shown:
/// on the workspace's page, the thing its focused pane shows is the one
/// in front, and says so (`open`) by that page's name, as the open
/// instance and session say theirs. On any other page, as they were.
pub fn in_front(store: &dyn Store, steered: &dyn Steered, mut running: Vec<Record>, page: &str) -> Vec<Record> {
    if page != PAGE {
        return running;
    }
    let layout = layout(store, steered);
    let front = super::shown::in_front(&layout);
    for one in running.iter_mut() {
        one.values.retain(|(name, _)| name != "open");
        if Some(one.id.as_str()) == front {
            one.values.push(("open".to_string(), PAGE.to_string()));
        }
    }
    running
}

/// Close a tab: `tab` (written `kind:id`), or the focused pane's shown one.
pub fn close(store: &dyn Store, steered: &dyn Steered, tab: Option<&str>) -> Result<String, String> {
    let tab = tab.map(str::trim).filter(|tab| !tab.is_empty()).map(Thing::read).transpose()?;
    let before = layout(store, steered);
    let closed = tab.clone().or_else(|| before.focused().showing().cloned());
    let made = change(store, steered, |layout| moves::close(layout, tab.as_ref()))?;
    let what = closed.map_or("the empty pane".to_string(), |thing| thing.written());
    let gone = if made.count() < before.count() { ", and its pane with it" } else { "" };
    Ok(answer(&format!("{what}: closed{gone}"), &made))
}

/// Split the focused pane to the `way` named: `right` or `down`.
pub fn split(store: &dyn Store, steered: &dyn Steered, way: &str) -> Result<String, String> {
    let side = side_named(way)?;
    let made = change(store, steered, |layout| {
        let made = moves::split(layout, side)?;
        boxes::too_small(&made, boxes::seen().as_ref()).map_or(Ok(made), Err)
    })?;
    let holds = made.focused().showing().map_or("empty".to_string(), |thing| format!("showing {}", thing.written()));
    Ok(answer(&format!("{} is new, {holds}, and has the focus", pane_of(&made)), &made))
}

/// Give the focus to the pane `to` names.
pub fn focus(store: &dyn Store, steered: &dyn Steered, to: &str) -> Result<String, String> {
    let to = pane_named(to)?;
    let made = change(store, steered, |layout| moves::focus(layout, to))?;
    Ok(answer(&format!("{} has the focus", pane_of(&made)), &made))
}

/// Show the tab `to` names: `next`, `previous`, its place in the focused
/// pane, or a thing written `kind:id`, wherever it is a tab.
pub fn show(store: &dyn Store, steered: &dyn Steered, to: &str) -> Result<String, String> {
    let tab = match to.trim() {
        "next" => Tab::Next,
        "previous" => Tab::Previous,
        thing if thing.contains(':') => Tab::Thing(Thing::read(thing)?),
        number => number.parse::<f64>().ok().filter(|number| number.fract() == 0. && *number >= 0.).map(|number| Tab::Number(number as usize)).ok_or_else(|| format!("{to}: say which tab: next, previous, its number in this pane, or what it shows, as in session:shell-1"))?,
    };
    let made = change(store, steered, |layout| moves::show(layout, &tab))?;
    let shows = made.focused().showing().map_or("nothing".to_string(), Thing::written);
    Ok(answer(&format!("{} shows {shows}", pane_of(&made)), &made))
}

/// Move the focused pane's shown tab to the pane `to` names.
pub fn move_tab(store: &dyn Store, steered: &dyn Steered, to: &str) -> Result<String, String> {
    let to = pane_named(to)?;
    let moved = layout(store, steered).focused().showing().cloned();
    let made = change(store, steered, |layout| moves::move_tab(layout, to))?;
    Ok(answer(&format!("{}: moved to {}", moved.map_or("the tab".to_string(), |thing| thing.written()), pane_of(&made)), &made))
}

/// Move a divider by `by` hundredths of its split: the one beside the
/// focused pane (more is more for that pane), or the one numbered `divider`.
pub fn resize(store: &dyn Store, steered: &dyn Steered, by: &str, divider: Option<&str>) -> Result<String, String> {
    let amount: f32 = by.trim().parse().map_err(|_| format!("{by}: say by how much, as a number of hundredths of the split: 5 gives more, -5 less"))?;
    let divider = match divider.map(str::trim).filter(|divider| !divider.is_empty()) {
        None => None,
        Some(number) => Some(number.parse::<f64>().ok().filter(|number| number.fract() == 0. && *number >= 1.).map(|number| number as usize).ok_or_else(|| format!("{number}: a divider is named by its number (1 is the first)"))?),
    };
    let made = change(store, steered, |layout| {
        // No further than leaves every pane room to be drawn in the window.
        let held = boxes::held_back(layout, amount, divider, boxes::seen().as_ref());
        if held == 0. {
            return Err("It cannot go further: the pane beside it is as small as a pane gets in this window.".to_string());
        }
        moves::resize(layout, held, divider)
    })?;
    Ok(answer(&match divider {
        Some(number) => format!("divider {number}: moved"),
        None => format!("{}: {}", pane_of(&made), if amount > 0. { "has more room" } else { "has less room" }),
    }, &made))
}

/// Make the focused pane the only one: every other pane's tabs become tabs of it.
pub fn only(store: &dyn Store, steered: &dyn Steered) -> Result<String, String> {
    let made = change(store, steered, moves::only)?;
    Ok(answer("This is the only pane now, with every tab in it", &made))
}
