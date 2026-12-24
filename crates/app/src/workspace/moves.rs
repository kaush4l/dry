//! Every change to a layout, as a function from one layout to the next.
//! None draws, reads or keeps anything, and none can fail badly: a change
//! that cannot be made is a sentence saying why, and the layout it was
//! asked of is as it was.
//!
//! | change        | what it does                                                                 |
//! |---------------|------------------------------------------------------------------------------|
//! | `open`        | a thing as a new tab of the focused pane, after the one shown; one that is a tab already, anywhere, is shown there instead, and that pane has the focus |
//! | `close`       | a tab away: the one after it shows (the one before, when it was last); a pane left empty goes, and its share goes to the part beside it; the last pane stays, empty |
//! | `split`       | the focused pane in two, the new one at its right or under it, with half its room and the focus; it takes the tab beside the shown one when the pane has more than one, and is empty otherwise |
//! | `move_tab`    | the shown tab of the focused pane to another pane, where it shows, with the focus |
//! | `focus`       | the focus to the next pane, the one before, or the one with a number         |
//! | `show`        | another tab of the focused pane, or a thing wherever it is a tab             |
//! | `resize`      | a divider along its split: the one beside the focused pane, or one by number |
//! | `only`        | one pane holding every tab, the focused pane's first                         |
//! | `without`     | the tabs of things that are gone, and the panes that leaves empty            |
//!
//! Why a split takes the neighbour of the shown tab: what the person
//! looks at stays where it is, and the thing next to it comes up beside
//! it, which is what two tabs in one pane are mostly split for. With one
//! tab or none there is nothing to take, and the new pane says what can
//! be opened in it.

use super::{LEAST_SHARE, Layout, MOST_DEEP, MOST_PANES, Node, Pane, Split, Thing, Way};

/// Where a thing opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// As a tab of the focused pane.
    Here,
    /// In a new pane at the focused pane's right, or under it.
    Beside(Side),
}

/// Which side of a pane a new one goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Right,
    Down,
}

impl Side {
    /// The way a split with a pane on this side lays out its parts.
    fn way(self) -> Way {
        match self {
            Side::Right => Way::Row,
            Side::Down => Way::Column,
        }
    }
}

/// Which pane is meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    /// The one after the focused pane in reading order; after the last, the first.
    Next,
    /// The one before it; before the first, the last.
    Previous,
    /// The pane with this number, counted from 1.
    Number(usize),
}

/// Which tab is meant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tab {
    /// The one after the shown tab of the focused pane; after the last, the first.
    Next,
    Previous,
    /// The tab at this place in the focused pane, counted from 1.
    Number(usize),
    /// This thing, in whichever pane it is a tab.
    Thing(Thing),
}

/// The steps down the tree to the pane at `index` in reading order: at
/// each split, which part.
fn path_to(layout: &Layout, index: usize) -> Vec<usize> {
    fn walk(node: &Node, index: usize, at: &mut usize, path: &mut Vec<usize>) -> bool {
        match node {
            Node::Pane(_) => {
                *at += 1;
                *at - 1 == index
            }
            Node::Split(split) => split.parts.iter().enumerate().any(|(part, (_, inner))| {
                path.push(part);
                let found = walk(inner, index, at, path);
                if !found {
                    path.pop();
                }
                found
            }),
        }
    }
    let mut path = Vec::new();
    walk(&layout.root, index, &mut 0, &mut path);
    path
}

/// The node `path` leads to.
fn at_mut<'a>(node: &'a mut Node, path: &[usize]) -> &'a mut Node {
    let Some((first, rest)) = path.split_first() else { return node };
    // A step that leads nowhere ends here, at the node it was asked of.
    if !matches!(&*node, Node::Split(split) if *first < split.parts.len()) {
        return node;
    }
    match node {
        Node::Split(split) => at_mut(&mut split.parts[*first].1, rest),
        Node::Pane(_) => unreachable!("it was a split a line ago"),
    }
}

/// The layout without the pane at `index`: its share goes to the part
/// before it in its split (the one after, when it was the first), and
/// the focus stays on the pane that had it, or goes to the one before the
/// pane taken away. The last pane is not taken away: it is left empty.
fn without_pane(mut layout: Layout, index: usize) -> Layout {
    let path = path_to(&layout, index);
    let Some((&part, above)) = path.split_last() else {
        return Layout::default();
    };
    if let Node::Split(split) = at_mut(&mut layout.root, above) {
        let (share, _) = split.parts.remove(part);
        if let Some((beside, _)) = split.parts.get_mut(part.saturating_sub(1)) {
            *beside += share;
        }
    }
    if layout.focus >= index {
        layout.focus = layout.focus.saturating_sub(1);
    }
    layout.tidied()
}

/// "is 1", "are 3": how many panes, in a sentence.
fn there(count: usize) -> String {
    if count == 1 { "is 1".to_string() } else { format!("are {count}") }
}

/// The pane `to` means, from 0, or why there is none.
fn pane_meant(layout: &Layout, to: To) -> Result<usize, String> {
    let count = layout.count();
    match to {
        To::Next | To::Previous if count == 1 => Err("There is only one pane.".to_string()),
        To::Next => Ok((layout.focus + 1) % count),
        To::Previous => Ok((layout.focus + count - 1) % count),
        To::Number(number) if (1..=count).contains(&number) => Ok(number - 1),
        To::Number(number) => Err(format!("There is no pane {number}: there {}.", there(count))),
    }
}

/// Take the tab at `place` out of `pane`: the one after it shows when it
/// was the shown one, or the one before when it was last.
fn take_tab(pane: &mut Pane, place: usize) -> Thing {
    let taken = pane.tabs.remove(place);
    if place < pane.shown {
        pane.shown -= 1;
    }
    pane.shown = pane.shown.min(pane.tabs.len().saturating_sub(1));
    taken
}

/// Open `thing`. Shown already as a tab, anywhere: that tab shows and its
/// pane has the focus, wherever it was asked to open, so a thing is never
/// shown twice. Otherwise it is a new tab of the focused pane, after the
/// one shown; or of a new pane beside it, which the limits may refuse.
pub fn open(layout: &Layout, thing: &Thing, place: Place) -> Result<Layout, String> {
    if layout.find(thing).is_some() {
        return show(layout, &Tab::Thing(thing.clone()));
    }
    let mut layout = match place {
        Place::Here => layout.clone(),
        Place::Beside(side) => split_into(layout, side, false)?,
    };
    let focus = layout.focus;
    let pane = layout.pane_mut(focus);
    let place = if pane.tabs.is_empty() { 0 } else { pane.shown + 1 };
    pane.tabs.insert(place, thing.clone());
    pane.shown = place;
    Ok(layout.tidied())
}

/// Close a tab: `tab`, wherever it is, or the shown tab of the focused
/// pane. A pane it leaves empty goes too, unless it is the last. With no
/// tab named and none shown, the empty focused pane itself is closed.
pub fn close(layout: &Layout, tab: Option<&Thing>) -> Result<Layout, String> {
    let (pane, place) = match tab {
        Some(thing) => layout.find(thing).ok_or_else(|| format!("{}: not a tab of the workspace.", thing.written()))?,
        None => match (layout.focused().tabs.is_empty(), layout.count()) {
            (false, _) => (layout.focus, layout.focused().shown),
            (true, 1) => return Err("Nothing is open here to close.".to_string()),
            (true, _) => return Ok(without_pane(layout.clone(), layout.focus)),
        },
    };
    let mut layout = layout.clone();
    take_tab(layout.pane_mut(pane), place);
    let emptied = layout.panes()[pane].tabs.is_empty() && layout.count() > 1;
    Ok(if emptied { without_pane(layout, pane) } else { layout.tidied() })
}

/// Split the focused pane: a new pane at its `side`, with half its room
/// and the focus. It takes the tab beside the shown one (the one after
/// it; the one before, when the shown one is last) when the pane has
/// more than one tab, and is empty otherwise.
pub fn split(layout: &Layout, side: Side) -> Result<Layout, String> {
    split_into(layout, side, true)
}

/// As `split`; `takes`: whether the new pane takes a tab of the old one.
fn split_into(layout: &Layout, side: Side, takes: bool) -> Result<Layout, String> {
    if layout.count() >= MOST_PANES {
        return Err(format!("There are {MOST_PANES} panes already, the most there can be: close one first."));
    }
    let mut made = layout.clone();
    let path = path_to(&made, made.focus);
    let focus = made.focus;
    // The tab the new pane takes: the shown one's neighbour.
    let old = made.pane_mut(focus);
    let beside = if old.shown + 1 < old.tabs.len() { old.shown + 1 } else { old.shown.saturating_sub(1) };
    let moved = (takes && old.tabs.len() > 1).then(|| take_tab(old, beside));
    let new = Node::Pane(Pane::of(moved.into_iter().collect()));
    // In a split of the same way, the new pane is one more part of it,
    // right after this one; else this pane becomes a split of the two.
    let beside = match path.split_last() {
        Some((&part, above)) => match at_mut(&mut made.root, above) {
            Node::Split(split) if split.way == side.way() => {
                let half = split.parts[part].0 / 2.;
                split.parts[part].0 = half;
                split.parts.insert(part + 1, (half, new.clone()));
                true
            }
            _ => false,
        },
        None => false,
    };
    if !beside {
        let here = at_mut(&mut made.root, &path);
        let old = std::mem::replace(here, Node::Pane(Pane::default()));
        *here = Node::Split(Split { way: side.way(), parts: vec![(0.5, old), (0.5, new)] });
    }
    if made.deep() > MOST_DEEP {
        return Err(format!("Splits go {MOST_DEEP} deep at most, and this pane is that deep already: split another pane, or close one."));
    }
    made.focus = focus + 1;
    Ok(made.tidied())
}

/// Move the shown tab of the focused pane to the pane `to`: it is the
/// last tab there, it shows, and that pane has the focus. The pane it
/// left shows its next tab, or goes when it had no other.
pub fn move_tab(layout: &Layout, to: To) -> Result<Layout, String> {
    if layout.focused().showing().is_none() {
        return Err("No tab shows in this pane, so there is none to move.".to_string());
    }
    if layout.count() == 1 && matches!(to, To::Next | To::Previous) {
        return Err("There is only one pane: split it first, and the tab has somewhere to go.".to_string());
    }
    let target = pane_meant(layout, to)?;
    let source = layout.focus;
    if target == source {
        return Err(format!("It is in pane {} already.", source + 1));
    }
    let mut layout = layout.clone();
    let from = layout.pane_mut(source);
    let shown = from.shown;
    let tab = take_tab(from, shown);
    let into = layout.pane_mut(target);
    into.tabs.push(tab);
    into.shown = into.tabs.len() - 1;
    layout.focus = target;
    Ok(if layout.panes()[source].tabs.is_empty() { without_pane(layout, source) } else { layout.tidied() })
}

/// Give the focus to the pane `to`.
pub fn focus(layout: &Layout, to: To) -> Result<Layout, String> {
    let focus = pane_meant(layout, to)?;
    Ok(Layout { focus, ..layout.clone() })
}

/// Show the tab `tab`: another of the focused pane, or a thing wherever
/// it is a tab, and then its pane has the focus.
pub fn show(layout: &Layout, tab: &Tab) -> Result<Layout, String> {
    let (pane, place) = match tab {
        Tab::Thing(thing) => layout.find(thing).ok_or_else(|| format!("{}: not a tab of the workspace; open_in_workspace opens it.", thing.written()))?,
        other => {
            let (tabs, shown) = (layout.focused().tabs.len(), layout.focused().shown);
            let place = match other {
                Tab::Next | Tab::Previous if tabs < 2 => return Err("There is no other tab in this pane.".to_string()),
                Tab::Next => (shown + 1) % tabs,
                Tab::Previous => (shown + tabs - 1) % tabs,
                Tab::Number(number) if (1..=tabs).contains(number) => number - 1,
                Tab::Number(number) => return Err(format!("There is no tab {number} in this pane: it has {tabs}.")),
                Tab::Thing(_) => unreachable!("matched above"),
            };
            (layout.focus, place)
        }
    };
    let mut layout = layout.clone();
    layout.pane_mut(pane).shown = place;
    layout.focus = pane;
    Ok(layout)
}

/// Every divider, in the order they are numbered from 1: a split's own,
/// first to last, then those of each of its parts in turn. Each is the
/// steps to its split, and the part it comes after.
pub fn dividers(layout: &Layout) -> Vec<(Vec<usize>, usize)> {
    fn walk(node: &Node, path: &mut Vec<usize>, found: &mut Vec<(Vec<usize>, usize)>) {
        let Node::Split(split) = node else { return };
        found.extend((0..split.parts.len() - 1).map(|after| (path.clone(), after)));
        for (part, (_, inner)) in split.parts.iter().enumerate() {
            path.push(part);
            walk(inner, path, found);
            path.pop();
        }
    }
    let mut found = Vec::new();
    walk(&layout.root, &mut Vec::new(), &mut found);
    found
}

/// Move a divider by `by` hundredths of its split's room: more for the
/// part before it, less for the part after, each keeping `LEAST_SHARE`.
/// `divider` is its number (`dividers`); with none, it is the one beside
/// the focused pane, moved so that `by` above 0 gives that pane more:
/// the divider after it, or, for the last part of a split, the one before.
pub fn resize(layout: &Layout, by: f32, divider: Option<usize>) -> Result<Layout, String> {
    if !by.is_finite() || by == 0. {
        return Err("Say by how much, in hundredths of the split: 5 gives more, -5 less.".to_string());
    }
    let all = dividers(layout);
    if all.is_empty() {
        return Err("There is only one pane, so there is no divider to move.".to_string());
    }
    let (path, after, by) = match divider {
        Some(number) => {
            let (path, after) = all.get(number.wrapping_sub(1)).ok_or_else(|| format!("There is no divider {number}: there {}.", there(all.len())))?;
            (path.clone(), *after, by)
        }
        None => {
            let path = path_to(layout, layout.focus);
            let (&part, above) = path.split_last().expect("more than one pane, so the focused one is in a split");
            let parts = all.iter().filter(|(split, _)| split.as_slice() == above).count() + 1;
            // The last part grows by its divider moving back.
            if part + 1 < parts { (above.to_vec(), part, by) } else { (above.to_vec(), part - 1, -by) }
        }
    };
    let mut layout = layout.clone();
    let Node::Split(split) = at_mut(&mut layout.root, &path) else { return Err("That divider is gone.".to_string()) };
    let (before, behind) = (split.parts[after].0, split.parts[after + 1].0);
    let both = before + behind;
    let least = LEAST_SHARE.min(both / 2.);
    let moved = (before + by / 100.).clamp(least, both - least);
    if (moved - before).abs() < 0.0005 {
        return Err("It cannot go further: the pane beside it is as small as a pane gets.".to_string());
    }
    split.parts[after].0 = moved;
    split.parts[after + 1].0 = both - moved;
    Ok(layout)
}

/// How far, in hundredths, `resize` moves the divider `number` to give the
/// parts beside it the same room: how a split begins. Nothing when they
/// have it already.
pub fn to_the_middle(layout: &Layout, number: usize) -> Option<f32> {
    let mut layout = layout.clone();
    let (path, after) = dividers(&layout).get(number.checked_sub(1)?)?.clone();
    let Node::Split(split) = at_mut(&mut layout.root, &path) else { return None };
    let by = (split.parts[after + 1].0 - split.parts[after].0) / 2. * 100.;
    (by.abs() >= 0.05).then_some(by)
}

/// One pane only: the focused pane, with every other pane's tabs after
/// its own, in reading order. Nothing is closed by it: the other panes'
/// things are tabs here.
pub fn only(layout: &Layout) -> Result<Layout, String> {
    if layout.count() == 1 {
        return Err("This is the only pane.".to_string());
    }
    let mut kept = layout.focused().clone();
    let others = layout.panes().into_iter().enumerate().filter(|(pane, _)| *pane != layout.focus).flat_map(|(_, pane)| pane.tabs.clone());
    kept.tabs.extend(others);
    Ok(Layout { root: Node::Pane(kept), focus: 0 }.tidied())
}

/// The layout without the tabs of things that are `gone` (a session
/// removed, an instance taken away): what a layout is read through, so
/// no tab outlives its thing. A pane that leaves empty goes, as when its
/// last tab is closed; one the person left empty stays.
pub fn without(layout: &Layout, gone: impl Fn(&Thing) -> bool) -> Layout {
    let mut layout = layout.clone();
    let mut emptied = Vec::new();
    for (index, pane) in layout.panes_mut().into_iter().enumerate() {
        let had = pane.tabs.len();
        for place in (0..pane.tabs.len()).rev().filter(|place| gone(&pane.tabs[*place])).collect::<Vec<_>>() {
            take_tab(pane, place);
        }
        if had > 0 && pane.tabs.is_empty() {
            emptied.push(index);
        }
    }
    // The last first, so the numbers of those before it stay as they are.
    for index in emptied.into_iter().rev() {
        if layout.count() > 1 {
            layout = without_pane(layout, index);
        }
    }
    layout.tidied()
}

#[cfg(test)]
mod tests {
    use super::super::{said, sample};
    use super::*;

    fn thing(written: &str) -> Thing {
        Thing::read(written).unwrap()
    }

    /// A layout made by opening these in one pane, the last shown.
    fn one_pane(tabs: &[&str]) -> Layout {
        tabs.iter().fold(Layout::default(), |layout, tab| open(&layout, &thing(tab), Place::Here).unwrap())
    }

    // ---- open ----

    #[test]
    fn a_thing_opens_as_a_new_tab_of_the_focused_pane_after_the_one_shown() {
        let layout = one_pane(&["session:a", "session:b"]);
        assert_eq!(said(&layout), "*session:a [session:b]");
        // After the shown one, not at the end.
        let first = show(&layout, &Tab::Number(1)).unwrap();
        assert_eq!(said(&open(&first, &thing("instance:h"), Place::Here).unwrap()), "*session:a [instance:h] session:b");
        // In the pane that has the focus.
        let two = split(&layout, Side::Right).unwrap();
        assert_eq!(said(&two), "row(50 [session:b] | 50 *[session:a])");
        assert_eq!(said(&open(&two, &thing("page:home"), Place::Here).unwrap()), "row(50 [session:b] | 50 *session:a [page:home])");
    }

    #[test]
    fn a_thing_that_is_a_tab_already_is_shown_where_it_is_and_never_twice() {
        let two = split(&one_pane(&["session:a", "session:b", "session:c"]), Side::Right).unwrap();
        assert_eq!(said(&two), "row(50 session:a [session:c] | 50 *[session:b])");
        // Opened again from the other pane, even into a new pane: its own pane shows it and has the focus.
        for place in [Place::Here, Place::Beside(Side::Down)] {
            let again = open(&two, &thing("session:a"), place).unwrap();
            assert_eq!(said(&again), "row(50 *[session:a] session:c | 50 [session:b])");
            assert_eq!(again.things().iter().filter(|tab| ***tab == thing("session:a")).count(), 1);
        }
    }

    #[test]
    fn a_thing_opens_in_a_new_pane_beside_the_focused_one_which_keeps_its_tabs() {
        let layout = one_pane(&["session:a", "session:b"]);
        assert_eq!(said(&open(&layout, &thing("instance:h"), Place::Beside(Side::Right)).unwrap()), "row(50 session:a [session:b] | 50 *[instance:h])");
        assert_eq!(said(&open(&layout, &thing("instance:h"), Place::Beside(Side::Down)).unwrap()), "column(50 session:a [session:b] | 50 *[instance:h])");
    }

    // ---- close ----

    #[test]
    fn closing_a_tab_shows_the_one_after_it_or_the_one_before_when_it_was_last() {
        let layout = show(&one_pane(&["session:a", "session:b", "session:c"]), &Tab::Number(2)).unwrap();
        assert_eq!(said(&close(&layout, None).unwrap()), "*session:a [session:c]");
        let last = show(&layout, &Tab::Number(3)).unwrap();
        assert_eq!(said(&close(&last, None).unwrap()), "*session:a [session:b]");
        // A tab that is not the shown one: the shown one stays shown.
        assert_eq!(said(&close(&last, Some(&thing("session:a"))).unwrap()), "*session:b [session:c]");
        assert_eq!(close(&last, Some(&thing("session:z"))).unwrap_err(), "session:z: not a tab of the workspace.");
    }

    #[test]
    fn closing_the_last_tab_of_a_pane_takes_the_pane_away_and_gives_its_share_back() {
        let three = open(&open(&one_pane(&["session:a"]), &thing("session:b"), Place::Beside(Side::Right)).unwrap(), &thing("session:c"), Place::Beside(Side::Right)).unwrap();
        assert_eq!(said(&three), "row(50 [session:a] | 25 [session:b] | 25 *[session:c])");
        // The last part's share goes to the one before it, which has the focus now.
        assert_eq!(said(&close(&three, None).unwrap()), "row(50 [session:a] | 50 *[session:b])");
        // The first part's goes to the one after it; the focus stays on its pane.
        assert_eq!(said(&close(&three, Some(&thing("session:a"))).unwrap()), "row(75 [session:b] | 25 *[session:c])");
        // Down to one pane, the split is gone.
        let one = close(&close(&three, None).unwrap(), None).unwrap();
        assert_eq!(said(&one), "*[session:a]");
    }

    #[test]
    fn the_last_pane_stays_empty_and_closing_nothing_is_a_sentence() {
        let empty = close(&one_pane(&["session:a"]), None).unwrap();
        assert_eq!(empty, Layout::default());
        assert_eq!(close(&empty, None).unwrap_err(), "Nothing is open here to close.");
        // An empty pane beside another is closed itself.
        let two = open(&one_pane(&["session:a"]), &thing("session:b"), Place::Beside(Side::Down)).unwrap();
        let with_empty = split(&two, Side::Down).unwrap();
        assert_eq!(said(&with_empty), "column(50 [session:a] | 25 [session:b] | 25 *-)");
        assert_eq!(said(&close(&with_empty, None).unwrap()), "column(50 [session:a] | 50 *[session:b])");
    }

    // ---- split ----

    #[test]
    fn a_split_takes_the_neighbour_of_the_shown_tab_or_starts_empty() {
        let three = show(&one_pane(&["session:a", "session:b", "session:c"]), &Tab::Number(2)).unwrap();
        // The one after the shown one; the shown one stays where it is.
        assert_eq!(said(&split(&three, Side::Right).unwrap()), "row(50 session:a [session:b] | 50 *[session:c])");
        // The shown one is last: the one before it.
        let last = show(&three, &Tab::Number(3)).unwrap();
        assert_eq!(said(&split(&last, Side::Down).unwrap()), "column(50 session:a [session:c] | 50 *[session:b])");
        // One tab, or none: the new pane is empty, and has the focus.
        assert_eq!(said(&split(&one_pane(&["session:a"]), Side::Right).unwrap()), "row(50 [session:a] | 50 *-)");
        assert_eq!(said(&split(&Layout::default(), Side::Down).unwrap()), "column(50 - | 50 *-)");
    }

    #[test]
    fn a_split_the_same_way_adds_a_part_and_another_way_goes_one_deeper() {
        let row = split(&Layout::default(), Side::Right).unwrap();
        let wider = split(&row, Side::Right).unwrap();
        assert_eq!((said(&wider), wider.deep()), ("row(50 - | 25 - | 25 *-)".to_string(), 1));
        let deeper = split(&row, Side::Down).unwrap();
        assert_eq!((said(&deeper), deeper.deep()), ("row(50 - | 50 column(50 - | 50 *-))".to_string(), 2));
    }

    #[test]
    fn the_seventh_pane_and_the_fourth_level_are_refused_with_a_sentence() {
        let six = (0..5).fold(Layout::default(), |layout, _| split(&layout, Side::Right).unwrap());
        assert_eq!(six.count(), MOST_PANES);
        assert_eq!(split(&six, Side::Right).unwrap_err(), "There are 6 panes already, the most there can be: close one first.");
        assert_eq!(open(&six, &thing("session:a"), Place::Beside(Side::Down)).unwrap_err(), "There are 6 panes already, the most there can be: close one first.");
        // Refused, the layout asked is as it was (it is not changed in place).
        assert_eq!(six.count(), 6);
        // A row in a column in a row is three deep: the next way down is refused.
        let deep = [Side::Right, Side::Down, Side::Right].iter().fold(Layout::default(), |layout, side| split(&layout, *side).unwrap());
        assert_eq!(deep.deep(), MOST_DEEP);
        assert_eq!(split(&deep, Side::Down).unwrap_err(), "Splits go 3 deep at most, and this pane is that deep already: split another pane, or close one.");
        // The same way is no deeper, so it is taken.
        assert!(split(&deep, Side::Right).is_ok());
    }

    // ---- move a tab ----

    #[test]
    fn a_tab_moves_to_another_pane_where_it_shows_with_the_focus() {
        let two = split(&one_pane(&["session:a", "session:b", "session:c"]), Side::Right).unwrap();
        assert_eq!(said(&two), "row(50 session:a [session:c] | 50 *[session:b])");
        let back = focus(&two, To::Number(1)).unwrap();
        assert_eq!(said(&move_tab(&back, To::Next).unwrap()), "row(50 [session:a] | 50 *session:b [session:c])");
        assert_eq!(said(&move_tab(&back, To::Number(2)).unwrap()), "row(50 [session:a] | 50 *session:b [session:c])");
        // The pane it leaves with no tab goes, and the focus follows the tab.
        assert_eq!(said(&move_tab(&two, To::Previous).unwrap()), "*session:a session:c [session:b]");
    }

    #[test]
    fn a_tab_cannot_move_to_a_pane_that_is_not_there_nor_to_its_own() {
        let two = split(&one_pane(&["session:a", "session:b"]), Side::Right).unwrap();
        assert_eq!(move_tab(&two, To::Number(7)).unwrap_err(), "There is no pane 7: there are 2.");
        assert_eq!(move_tab(&two, To::Number(0)).unwrap_err(), "There is no pane 0: there are 2.");
        assert_eq!(move_tab(&two, To::Number(2)).unwrap_err(), "It is in pane 2 already.");
        let one = one_pane(&["session:a"]);
        assert_eq!(move_tab(&one, To::Next).unwrap_err(), "There is only one pane: split it first, and the tab has somewhere to go.");
        assert_eq!(move_tab(&one, To::Number(2)).unwrap_err(), "There is no pane 2: there is 1.");
        assert_eq!(move_tab(&split(&one, Side::Right).unwrap(), To::Next).unwrap_err(), "No tab shows in this pane, so there is none to move.");
    }

    // ---- focus, and which tab shows ----

    #[test]
    fn the_focus_goes_round_the_panes_and_to_one_by_its_number() {
        let layout = sample(4);
        let at = |layout: &Layout| layout.focus + 1;
        assert_eq!(at(&layout), 1);
        assert_eq!(at(&focus(&layout, To::Next).unwrap()), 2);
        assert_eq!(at(&focus(&layout, To::Previous).unwrap()), 4);
        assert_eq!(at(&focus(&focus(&layout, To::Number(4)).unwrap(), To::Next).unwrap()), 1);
        assert_eq!(focus(&layout, To::Number(5)).unwrap_err(), "There is no pane 5: there are 4.");
        assert_eq!(focus(&Layout::default(), To::Next).unwrap_err(), "There is only one pane.");
        assert_eq!(focus(&Layout::default(), To::Number(1)).unwrap(), Layout::default());
    }

    #[test]
    fn the_tabs_of_a_pane_go_round_and_a_thing_is_shown_wherever_it_is() {
        let layout = one_pane(&["session:a", "session:b", "session:c"]);
        assert_eq!(said(&show(&layout, &Tab::Next).unwrap()), "*[session:a] session:b session:c");
        assert_eq!(said(&show(&layout, &Tab::Previous).unwrap()), "*session:a [session:b] session:c");
        assert_eq!(show(&layout, &Tab::Number(4)).unwrap_err(), "There is no tab 4 in this pane: it has 3.");
        assert_eq!(show(&one_pane(&["session:a"]), &Tab::Next).unwrap_err(), "There is no other tab in this pane.");
        // A thing in another pane: shown there, and that pane has the focus.
        let two = split(&layout, Side::Right).unwrap();
        assert_eq!(said(&two), "row(50 session:a [session:c] | 50 *[session:b])");
        assert_eq!(said(&show(&two, &Tab::Thing(thing("session:a"))).unwrap()), "row(50 *[session:a] session:c | 50 [session:b])");
        assert_eq!(show(&two, &Tab::Thing(thing("page:home"))).unwrap_err(), "page:home: not a tab of the workspace; open_in_workspace opens it.");
    }

    // ---- resize ----

    #[test]
    fn the_divider_beside_the_focused_pane_moves_so_that_more_is_more_for_it() {
        let two = split(&Layout::default(), Side::Right).unwrap();
        // The focus is on the last part: its divider is the one before it.
        assert_eq!(said(&resize(&two, 5., None).unwrap()), "row(45 - | 55 *-)");
        assert_eq!(said(&resize(&two, -5., None).unwrap()), "row(55 - | 45 *-)");
        let first = focus(&two, To::Number(1)).unwrap();
        assert_eq!(said(&resize(&first, 5., None).unwrap()), "row(55 *- | 45 -)");
        // By number, more is more for the part before it.
        assert_eq!(said(&resize(&two, 20., Some(1)).unwrap()), "row(70 - | 30 *-)");
        // And back to where the split began.
        let moved = resize(&two, 20., Some(1)).unwrap();
        assert_eq!(said(&resize(&moved, to_the_middle(&moved, 1).unwrap(), Some(1)).unwrap()), "row(50 - | 50 *-)");
        assert_eq!((to_the_middle(&two, 1), to_the_middle(&two, 2), to_the_middle(&two, 0)), (None, None, None));
        // Inside another split, a pane's own split is the one resized.
        let nested = split(&two, Side::Down).unwrap();
        assert_eq!(said(&resize(&nested, 10., None).unwrap()), "row(50 - | 50 column(40 - | 60 *-))");
        assert_eq!(dividers(&nested), [(vec![], 0), (vec![1], 0)]);
        assert_eq!(said(&resize(&nested, 10., Some(2)).unwrap()), "row(50 - | 50 column(60 - | 40 *-))");
    }

    #[test]
    fn a_divider_stops_where_a_pane_would_get_too_small_and_then_says_so() {
        let two = split(&Layout::default(), Side::Right).unwrap();
        let most = resize(&two, 80., Some(1)).unwrap();
        assert_eq!(said(&most), "row(90 - | 10 *-)");
        assert_eq!(resize(&most, 5., Some(1)).unwrap_err(), "It cannot go further: the pane beside it is as small as a pane gets.");
        assert_eq!(said(&resize(&most, -5., Some(1)).unwrap()), "row(85 - | 15 *-)");
        assert_eq!(resize(&two, 5., Some(3)).unwrap_err(), "There is no divider 3: there is 1.");
        assert_eq!(resize(&two, 0., None).unwrap_err(), "Say by how much, in hundredths of the split: 5 gives more, -5 less.");
        assert_eq!(resize(&two, f32::NAN, None).unwrap_err(), "Say by how much, in hundredths of the split: 5 gives more, -5 less.");
        assert_eq!(resize(&Layout::default(), 5., None).unwrap_err(), "There is only one pane, so there is no divider to move.");
    }

    // ---- only this pane ----

    #[test]
    fn only_this_pane_keeps_every_tab_in_the_focused_pane() {
        let layout = focus(&sample(4), To::Number(3)).unwrap();
        let one = only(&layout).unwrap();
        assert_eq!(said(&one), "*[instance:helper-1] session:claude-2 session:shell-1 artifact:helper-1/plan page:settings/keys");
        assert_eq!(one.things().len(), layout.things().len());
        assert_eq!(only(&one).unwrap_err(), "This is the only pane.");
    }

    // ---- things that are gone ----

    #[test]
    fn the_tabs_of_things_that_are_gone_drop_out_and_the_panes_they_leave_empty_go() {
        let layout = sample(4);
        let gone = |ids: &'static [&'static str]| move |thing: &Thing| ids.contains(&thing.id.as_str());
        // A tab beside others: only it goes, and the pane shows what is left.
        assert_eq!(said(&without(&layout, gone(&["helper-1"]))), "row(50 column(60 *[session:shell-1] | 40 [artifact:helper-1/plan] page:settings/keys) | 50 column(50 [session:claude-2] | 50 -))");
        // A pane's only tab: the pane goes, and the pane the person left empty stays.
        let left = without(&layout, gone(&["shell-1"]));
        assert_eq!(said(&left), "row(50 *[artifact:helper-1/plan] page:settings/keys | 50 column(50 [instance:helper-1] session:claude-2 | 50 -))");
        // Everything gone: one empty pane, never none.
        assert_eq!(without(&sample(2), |_| true), Layout::default());
        // Nothing gone: as it was.
        assert_eq!(without(&layout, |_| false), layout);
    }

    /// Whatever is done to it, in any order, a layout stays a sound one:
    /// between 1 and 6 panes, no thing twice, each pane showing a tab it
    /// has, the focus on a pane there is, and every split's shares adding
    /// up to the whole. A refusal leaves it as it was.
    #[test]
    fn no_run_of_changes_leaves_a_layout_that_breaks_a_rule() {
        fn shares_add_up(node: &Node) -> bool {
            match node {
                Node::Pane(_) => true,
                Node::Split(split) => {
                    let all: f32 = split.parts.iter().map(|(share, _)| share).sum();
                    split.parts.len() >= 2 && (all - 1.).abs() < 0.001 && split.parts.iter().all(|(share, part)| *share > 0. && shares_add_up(part))
                }
            }
        }
        let things: Vec<Thing> = (0..9).map(|number| thing(&format!("session:s{number}"))).collect();
        // A fixed run of numbers, so a failure is the same one every time.
        let mut seed: u32 = 7;
        let mut next = |below: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % below
        };
        let mut layout = Layout::default();
        for _ in 0..4000 {
            let one = &things[next(9) as usize];
            let pane = To::Number(next(8) as usize);
            let made = match next(12) {
                0 | 1 => open(&layout, one, Place::Here),
                2 => open(&layout, one, Place::Beside(if next(2) == 0 { Side::Right } else { Side::Down })),
                3 => close(&layout, None),
                4 => close(&layout, Some(one)),
                5 => split(&layout, if next(2) == 0 { Side::Right } else { Side::Down }),
                6 => move_tab(&layout, if next(2) == 0 { To::Next } else { pane }),
                7 => focus(&layout, if next(2) == 0 { To::Previous } else { pane }),
                8 => show(&layout, &[Tab::Next, Tab::Previous, Tab::Number(next(4) as usize), Tab::Thing(one.clone())][next(4) as usize]),
                9 => resize(&layout, next(60) as f32 - 30., (next(2) == 0).then(|| next(7) as usize)),
                10 => only(&layout),
                _ => Ok(without(&layout, |thing| thing == one)),
            };
            let Ok(made) = made else { continue };
            assert!((1..=MOST_PANES).contains(&made.count()) && made.deep() <= MOST_DEEP, "{}", said(&made));
            assert!(made.focus < made.count(), "{}", said(&made));
            assert!(made.panes().iter().all(|pane| pane.shown < pane.tabs.len().max(1)), "{}", said(&made));
            let tabs = made.things();
            assert!(tabs.iter().enumerate().all(|(at, tab)| !tabs[..at].contains(tab)), "a thing twice: {}", said(&made));
            assert!(shares_add_up(&made.root), "{}", said(&made));
            assert_eq!(said(&made.clone().tidied()), said(&made), "a change left something to tidy");
            layout = made;
        }
    }
}
