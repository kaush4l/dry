//! The workspace: several things open at once, side by side. The page's
//! main area is split into panes; each pane holds tabs, and shows one.
//!
//! ```text
//!   the layout (this file) ──► moves.rs: every change, a function from a layout to a layout
//!        │                 ──► written.rs: the document it is kept as, `state/workspace.md`
//!        │                 ──► boxes.rs: where each pane goes in a box of px, and what fits
//!        ▼
//!   shown.rs: the records its objects hold (`pane-tabs`, `panes`, `pane-empty`), what a tab shows
//!        ▼
//!   drawn.rs: the panes, their strips and dividers, drawn; the pointer's drag
//!   act.rs: what the tools do (`tools/workspace.rs` is the table's part)
//! ```
//!
//! A layout is a tree. A leaf is a pane; a split lays its parts side by
//! side (`Row`) or one above the other (`Column`), each with a share of
//! the split's room:
//!
//! ```text
//!   row ─┬─ 0.55 pane 1: [session:shell-1] instance:helper-1      (tabs; the one in brackets shows)
//!        └─ 0.45 column ─┬─ 0.6 pane 2: [session:claude-2]         ◄─ the focus
//!                        └─ 0.4 pane 3: (empty)
//! ```
//!
//! Panes are counted from 1 in reading order: down the tree, each split's
//! parts first to last. A pane has no name of its own: its number is its
//! place, so nothing is left to go stale when one closes.
//!
//! Everything here but `drawn.rs` is words and numbers, with no window:
//! each rule is a function, tried on its own.

pub mod act;
pub mod boxes;
pub mod drawn;
pub mod moves;
pub mod shown;
pub mod written;

/// The page the panes are on: `ui/pages/workspace.md`.
pub const PAGE: &str = "workspace";

/// The most panes there are at once. More than six on one screen is a
/// row of slivers; the seventh is refused with a sentence.
pub const MOST_PANES: usize = 6;

/// How deep splits go inside splits: a row in a column in a row. A split
/// the same way as the one it is in adds a part beside it, and is no deeper.
pub const MOST_DEEP: usize = 3;

/// The least share a part of a split keeps when its divider is moved: a
/// tenth of the split.
pub const LEAST_SHARE: f32 = 0.1;

/// What kind of thing a tab shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A session's terminal.
    Session,
    /// An instance's conversation, and the box that tells it more.
    Instance,
    /// One artifact of an instance, as text. Its id is the instance's id,
    /// a slash, and the artifact's name: `helper-1/plan`.
    Artifact,
    /// A page of the app.
    Page,
}

impl Kind {
    /// The four, in the order a sentence lists them.
    pub const ALL: [Kind; 4] = [Kind::Session, Kind::Instance, Kind::Artifact, Kind::Page];

    /// The word a document and a tool write for it.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Session => "session",
            Kind::Instance => "instance",
            Kind::Artifact => "artifact",
            Kind::Page => "page",
        }
    }

    /// The kind `word` names, or a sentence listing the four.
    pub fn named(word: &str) -> Result<Kind, String> {
        Kind::ALL.into_iter().find(|kind| kind.word() == word).ok_or_else(|| format!("{word}: not a kind of thing a tab shows (session, instance, artifact, page)"))
    }
}

/// What a tab shows: a thing, by its kind and its id.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Thing {
    pub kind: Kind,
    pub id: String,
}

impl Thing {
    pub fn new(kind: Kind, id: &str) -> Thing {
        Thing { kind, id: id.to_string() }
    }

    /// As a document and a tool write it, and a record's id says it:
    /// `session:shell-1`, `artifact:helper-1/plan`, `page:settings/keys`.
    pub fn written(&self) -> String {
        format!("{}:{}", self.kind.word(), self.id)
    }

    /// Read back what `written` wrote, or say what is wrong with it. An
    /// id holds no comma and no space: a document lists tabs with commas.
    pub fn read(written: &str) -> Result<Thing, String> {
        let (kind, id) = written.trim().split_once(':').ok_or_else(|| format!("{written}: a tab is written `kind:id`, as in session:shell-1"))?;
        let kind = Kind::named(kind.trim())?;
        let id = id.trim();
        if id.is_empty() || id.contains([',', ' ']) {
            return Err(format!("{written}: an id is one word, with no comma in it"));
        }
        Ok(Thing::new(kind, id))
    }
}

/// Which way a split lays out its parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// Side by side, the first at the left.
    Row,
    /// One above the other, the first at the top.
    Column,
}

impl Way {
    pub fn word(self) -> &'static str {
        match self {
            Way::Row => "row",
            Way::Column => "column",
        }
    }
}

/// One pane: its tabs in order, and which one shows (its place among
/// them; 0 in an empty pane).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pane {
    pub tabs: Vec<Thing>,
    pub shown: usize,
}

impl Pane {
    /// A pane showing the first of `tabs`.
    pub fn of(tabs: Vec<Thing>) -> Pane {
        Pane { tabs, shown: 0 }
    }

    /// The tab that shows, when the pane has one.
    pub fn showing(&self) -> Option<&Thing> {
        self.tabs.get(self.shown)
    }
}

/// A split: its parts, each with its share of the split's room. The
/// shares of one split add up to 1 (`Layout::tidied`).
#[derive(Clone, Debug, PartialEq)]
pub struct Split {
    pub way: Way,
    pub parts: Vec<(f32, Node)>,
}

/// A pane, or a split of more.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Pane(Pane),
    Split(Split),
}

/// The whole layout: the tree, and which pane has the focus (its place in
/// reading order, from 0). The focused pane is where a thing opens, and
/// its terminal is the one typed into.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub root: Node,
    pub focus: usize,
}

impl Default for Layout {
    /// The stock layout: one pane, empty. What a new state starts with,
    /// and what replaces a document that cannot be read.
    fn default() -> Layout {
        Layout { root: Node::Pane(Pane::default()), focus: 0 }
    }
}

impl Node {
    fn panes<'a>(&'a self, found: &mut Vec<&'a Pane>) {
        match self {
            Node::Pane(pane) => found.push(pane),
            Node::Split(split) => split.parts.iter().for_each(|(_, part)| part.panes(found)),
        }
    }

    fn panes_mut<'a>(&'a mut self, found: &mut Vec<&'a mut Pane>) {
        match self {
            Node::Pane(pane) => found.push(pane),
            Node::Split(split) => split.parts.iter_mut().for_each(|(_, part)| part.panes_mut(found)),
        }
    }

    /// How many splits lie one inside the other here: 0 for a pane.
    fn deep(&self) -> usize {
        match self {
            Node::Pane(_) => 0,
            Node::Split(split) => 1 + split.parts.iter().map(|(_, part)| part.deep()).max().unwrap_or(0),
        }
    }

    /// The same tree as its rules have it: a split of one part is that
    /// part, a split inside one of the same way is its parts in a row with
    /// them, a split of none is an empty pane, and each split's shares are
    /// positive and add up to 1.
    fn tidied(self) -> Node {
        let Node::Split(Split { way, parts }) = self else { return self };
        let mut flat: Vec<(f32, Node)> = Vec::new();
        let usable = |share: f32| if share.is_finite() && share > 0. { share } else { 0. };
        for (share, part) in parts {
            match part.tidied() {
                // (Its parts take its share between them, as they had it.)
                Node::Split(inner) if inner.way == way => flat.extend(inner.parts.into_iter().map(|(own, part)| (usable(share) * own, part))),
                part => flat.push((usable(share), part)),
            }
        }
        match flat.len() {
            0 => Node::Pane(Pane::default()),
            1 => flat.remove(0).1,
            count => {
                let all: f32 = flat.iter().map(|(share, _)| share).sum();
                // Shares that say nothing are equal ones.
                let even = all <= 0. || flat.iter().any(|(share, _)| *share <= 0.);
                // (Shares that add up already are left as they are, so
                // tidying twice is tidying once, to the last digit.)
                for (share, _) in flat.iter_mut().filter(|_| even || (all - 1.).abs() > 0.0001) {
                    *share = if even { 1. / count as f32 } else { *share / all };
                }
                Node::Split(Split { way, parts: flat })
            }
        }
    }
}

impl Layout {
    /// Every pane, in reading order.
    pub fn panes(&self) -> Vec<&Pane> {
        let mut found = Vec::new();
        self.root.panes(&mut found);
        found
    }

    /// Every pane, to change, in reading order.
    pub fn panes_mut(&mut self) -> Vec<&mut Pane> {
        let mut found = Vec::new();
        self.root.panes_mut(&mut found);
        found
    }

    /// The pane at `index` in reading order, to change. (One there is:
    /// whoever asks has counted them.)
    pub fn pane_mut(&mut self, index: usize) -> &mut Pane {
        self.panes_mut().swap_remove(index)
    }

    /// How many panes there are: never none.
    pub fn count(&self) -> usize {
        self.panes().len()
    }

    /// How deep its splits go: 0 for one pane.
    pub fn deep(&self) -> usize {
        self.root.deep()
    }

    /// The pane with the focus.
    pub fn focused(&self) -> &Pane {
        let panes = self.panes();
        panes[self.focus.min(panes.len() - 1)]
    }

    /// Where `thing` is a tab: the pane (from 0) and its place among that
    /// pane's tabs. A thing is a tab once at most.
    pub fn find(&self, thing: &Thing) -> Option<(usize, usize)> {
        self.panes().iter().enumerate().find_map(|(pane, held)| Some((pane, held.tabs.iter().position(|tab| tab == thing)?)))
    }

    /// Every tab, in reading order.
    // (`cfg_attr(..., allow(dead_code))`: `dry --check` and the tests ask;
    // a browser page has neither.)
    #[cfg_attr(all(target_family = "wasm", not(test)), allow(dead_code))]
    pub fn things(&self) -> Vec<&Thing> {
        self.panes().into_iter().flat_map(|pane| &pane.tabs).collect()
    }

    /// The same layout with every rule held: the tree as `Node::tidied`
    /// has it, a thing as a tab once (the first stays), each pane showing
    /// one of its tabs, and the focus on a pane there is. Every change
    /// ends here, and so does reading a document, so nothing else needs
    /// to ask whether a layout is a sound one.
    pub fn tidied(self) -> Layout {
        let mut layout = Layout { root: self.root.tidied(), focus: self.focus };
        let mut seen: Vec<Thing> = Vec::new();
        for pane in layout.panes_mut() {
            let shown = pane.showing().cloned();
            pane.tabs.retain(|tab| {
                let first = !seen.contains(tab);
                if first {
                    seen.push(tab.clone());
                }
                first
            });
            pane.shown = shown.and_then(|shown| pane.tabs.iter().position(|tab| *tab == shown)).unwrap_or(pane.shown).min(pane.tabs.len().saturating_sub(1));
        }
        layout.focus = layout.focus.min(layout.count() - 1);
        layout
    }
}

/// A layout as one line, for a test to compare and a tool to say: each
/// pane's tabs, the shown one in brackets, the focused pane starred, with
/// the splits around them and each part's share in hundredths.
/// `row(55 *[session:shell-1] instance:helper-1 | 45 column(60 [session:claude-2] | 40 -))`
pub fn said(layout: &Layout) -> String {
    fn one(node: &Node, focus: usize, at: &mut usize) -> String {
        match node {
            Node::Pane(pane) => {
                let star = if *at == focus { "*" } else { "" };
                *at += 1;
                let tabs: Vec<String> = pane.tabs.iter().enumerate().map(|(place, tab)| if place == pane.shown { format!("[{}]", tab.written()) } else { tab.written() }).collect();
                if tabs.is_empty() { format!("{star}-") } else { format!("{star}{}", tabs.join(" ")) }
            }
            Node::Split(split) => {
                let parts: Vec<String> = split.parts.iter().map(|(share, part)| format!("{} {}", (share * 100.).round(), one(part, focus, at))).collect();
                format!("{}({})", split.way.word(), parts.join(" | "))
            }
        }
    }
    one(&layout.root, layout.focus, &mut 0)
}

/// Layouts a person might have part way through a day, with 1, 2 or 4
/// panes: what `dry --check` draws the workspace page with. The things
/// named are those its sample state has (`running::sample`,
/// `sessions::shown::sample`): a terminal, a conversation, an artifact, a
/// page, and an empty pane.
#[cfg(any(test, not(target_family = "wasm")))]
pub fn sample(panes: usize) -> Layout {
    let thing = |written: &str| Thing::read(written).expect("a sample tab is written right");
    let pane = |tabs: &[&str]| Node::Pane(Pane::of(tabs.iter().map(|tab| thing(tab)).collect()));
    let split = |way: Way, parts: Vec<(f32, Node)>| Node::Split(Split { way, parts });
    let (root, focus) = match panes {
        1 => (pane(&["session:shell-1", "instance:helper-1", "page:settings/keys"]), 0),
        2 => (split(Way::Row, vec![(0.55, pane(&["session:shell-1", "session:claude-2"])), (0.45, pane(&["instance:helper-1"]))]), 1),
        _ => (
            split(
                Way::Row,
                vec![
                    (0.5, split(Way::Column, vec![(0.6, pane(&["session:shell-1"])), (0.4, pane(&["artifact:helper-1/plan", "page:settings/keys"]))])),
                    (0.5, split(Way::Column, vec![(0.5, pane(&["instance:helper-1", "session:claude-2"])), (0.5, pane(&[]))])),
                ],
            ),
            0,
        ),
    };
    Layout { root, focus }.tidied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thing(written: &str) -> Thing {
        Thing::read(written).unwrap()
    }

    #[test]
    fn a_thing_is_written_as_its_kind_and_its_id_and_read_back() {
        for written in ["session:shell-1", "instance:helper-12", "artifact:helper-1/plan", "page:settings/keys"] {
            assert_eq!(thing(written).written(), written);
        }
        assert_eq!(thing(" session : shell-1 "), Thing::new(Kind::Session, "shell-1"));
        assert_eq!(Thing::read("shell-1").unwrap_err(), "shell-1: a tab is written `kind:id`, as in session:shell-1");
        assert_eq!(Thing::read("window:1").unwrap_err(), "window: not a kind of thing a tab shows (session, instance, artifact, page)");
        assert_eq!(Thing::read("session:").unwrap_err(), "session:: an id is one word, with no comma in it");
        assert_eq!(Thing::read("session:a,b").unwrap_err(), "session:a,b: an id is one word, with no comma in it");
    }

    #[test]
    fn the_stock_layout_is_one_empty_pane_with_the_focus() {
        let stock = Layout::default();
        assert_eq!((stock.count(), stock.deep(), stock.focus), (1, 0, 0));
        assert!(stock.focused().tabs.is_empty() && stock.focused().showing().is_none());
        assert_eq!(said(&stock), "*-");
    }

    #[test]
    fn panes_are_counted_in_reading_order_and_a_thing_is_found_by_its_pane_and_place() {
        let layout = sample(4);
        assert_eq!((layout.count(), layout.deep()), (4, 2));
        assert_eq!(said(&layout), "row(50 column(60 *[session:shell-1] | 40 [artifact:helper-1/plan] page:settings/keys) | 50 column(50 [instance:helper-1] session:claude-2 | 50 -))");
        assert_eq!(layout.find(&thing("session:claude-2")), Some((2, 1)));
        assert_eq!(layout.find(&thing("session:shell-9")), None);
        assert_eq!(layout.things().len(), 5);
    }

    /// Tidying holds every rule at once: one part is no split, a split in
    /// one of its own way joins it, shares add up, a thing is a tab once,
    /// and the shown tab and the focus are ones there are.
    #[test]
    fn tidying_a_layout_holds_every_rule_of_one() {
        let pane = |tabs: &[&str], shown: usize| Node::Pane(Pane { tabs: tabs.iter().map(|tab| thing(tab)).collect(), shown });
        let split = |way: Way, parts: Vec<(f32, Node)>| Node::Split(Split { way, parts });
        // A row holding a row and a column of one: three parts in one row.
        let nested = split(Way::Row, vec![(2., split(Way::Row, vec![(1., pane(&["session:a"], 0)), (1., pane(&["session:b"], 0))])), (2., split(Way::Column, vec![(1., pane(&["session:c"], 0))]))]);
        let tidy = Layout { root: nested, focus: 9 }.tidied();
        assert_eq!(said(&tidy), "row(25 [session:a] | 25 [session:b] | 50 *[session:c])");
        // Shares that say nothing become equal ones.
        let odd = split(Way::Column, vec![(f32::NAN, pane(&[], 0)), (-3., pane(&[], 0)), (1., pane(&[], 0))]);
        assert_eq!(said(&Layout { root: odd, focus: 0 }.tidied()), "column(33 *- | 33 - | 33 -)");
        // A thing twice: the first stays, and each pane still shows what it showed.
        let twice = split(Way::Row, vec![(1., pane(&["session:a", "session:b"], 1)), (1., pane(&["session:b", "session:c", "session:a"], 1))]);
        assert_eq!(said(&Layout { root: twice, focus: 1 }.tidied()), "row(50 session:a [session:b] | 50 *[session:c])");
        // A shown tab past the end is the last; a split of nothing is an empty pane.
        assert_eq!(said(&Layout { root: pane(&["session:a"], 7), focus: 0 }.tidied()), "*[session:a]");
        assert_eq!(said(&Layout { root: split(Way::Row, Vec::new()), focus: 3 }.tidied()), "*-");
    }
}
