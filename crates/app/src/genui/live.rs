//! live.rs: the app's side of the chat's live pieces (`chat::live`): how their elements are read,
//! what is drawn of them now, and what the person set in them.
//!
//! ```text
//!   the pieces, read from the history ─► follow ─► each as it is drawn: its text, begun where the person left it
//!                                          │            └─► draw, under one id: `chat/live/game`
//!                                          └─ a control that is the same is moved, one the model changed begins anew
//!   what is set now ─► hold ─► the model's context
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use chat::live::{Control, Elements, Held, HeldInAll, Piece, Pieces};
use dry_core::ui::Node;
use dry_core::ui::{amend, reply};
use gpui::{AnyElement, App, Window};

use super::{OnSay, Reply};
use crate::components::Typed;
use crate::elements;

/// A live piece's text is read as a reply is.
struct AsAReply;

impl Elements for AsAReply {
    fn check(&self, text: &str) -> Result<String, String> {
        let text = reply::dashed(text);
        let reply = super::read_new(&text).map_err(|problems| problems.join(" "))?;
        if reply.is_plain() {
            return Err("there is no element in it: each is a line that begins with `- `, `- label: Question 1`".to_string());
        }
        Ok(text)
    }

    fn set(&self, text: &str, name: &str, value: &str) -> Result<String, String> {
        let changed = amend::set(text, name, value)?;
        self.check(&changed)
    }

    fn controls(&self, text: &str) -> Vec<Control> {
        super::read(text).map(|reply| controls(&reply)).unwrap_or_default()
    }

    fn put_in(&self, text: &str, at: usize, value: &str) -> Result<String, String> {
        let changed = amend::put_in(text, at, value)?;
        self.check(&changed)
    }

    fn named(&self, words: &str) -> String {
        reply::named(words)
    }
}

fn controls(reply: &Reply) -> Vec<Control> {
    let begins = reply.fill("").controls.into_iter().map(|(_, node)| elements::begins_with(&node).unwrap_or_default());
    reply.controls().into_iter().zip(begins).map(|((name, words), begins)| Control { name: name.into(), words: words.into(), begins }).collect()
}

/// What the live pieces of one page share with its agents.
pub fn pieces() -> Arc<Pieces> {
    Pieces::new(Arc::new(AsAReply))
}

/// A page's live pieces, as they are drawn.
pub struct Board {
    pieces: Arc<Pieces>,
    /// Whose they are; none while no agent's are shown.
    agent: Option<String>,
    drawn: Vec<Drawn>,
}

struct Drawn {
    piece: Piece,
    /// The piece's elements, each begun where the person left it.
    begun: Reply,
}

impl Board {
    pub fn new(pieces: Arc<Pieces>) -> Board {
        Board { pieces, agent: None, drawn: Vec::new() }
    }

    /// Tell the model what is set now, with its next prompt.
    pub fn hold(&self, kept: &Typed, cx: &App) {
        let Some(agent) = &self.agent else { return };
        let all: HeldInAll = self.drawn.iter().map(|drawn| (drawn.piece.name.clone(), drawn.held(kept, cx))).collect();
        self.pieces.hold(agent, all);
    }

    /// Another agent's are shown next. What was set in these is told first.
    pub fn put_away(&mut self, kept: &Typed, cx: &App) {
        self.hold(kept, cx);
        self.agent = None;
        self.drawn.clear();
    }

    /// The chat was cleared, and what was set in it.
    pub fn forget(&mut self, agent: &str) {
        self.pieces.hold(agent, HeldInAll::new());
        self.drawn.clear();
    }

    /// The pieces as the history has them now.
    pub fn follow(&mut self, agent: &str, now: &[Piece], kept: &Typed, cx: &App) {
        let is_the_same = self.agent.as_deref() == Some(agent) && self.drawn.iter().map(|drawn| &drawn.piece).eq(now);
        if is_the_same {
            return;
        }
        self.hold(kept, cx);
        self.agent = Some(agent.to_string());
        let mut before = std::mem::take(&mut self.drawn);
        for piece in now {
            let old = before.iter().position(|drawn| drawn.piece.name == piece.name).map(|at| before.remove(at));
            let held = self.pieces.held(agent, &piece.name);
            match changed(old, piece, &held, kept) {
                Ok(drawn) => self.drawn.push(drawn),
                // It was read when it was shown; an app changed since may know its elements no more.
                Err(problems) => crate::report(&format!("{}: {}", piece.name, problems.join(" "))),
            }
        }
        before.iter().for_each(|gone| kept.forget_inside(&id_of(&gone.piece.name)));
    }

    /// The names of the pieces the message at `at` first showed.
    pub fn shown_at(&self, at: usize) -> Vec<String> {
        self.drawn.iter().filter(|drawn| drawn.piece.shown_at == at).map(|drawn| drawn.piece.name.clone()).collect()
    }

    pub fn has(&self, name: &str) -> bool {
        self.drawn.iter().any(|drawn| drawn.piece.name == name)
    }

    pub fn draw(&self, name: &str, kept: &mut Typed, on_say: OnSay, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        let drawn = self.drawn.iter().find(|drawn| drawn.piece.name == name)?;
        Some(super::draw(&id_of(name), &drawn.begun, kept, on_say, window, cx))
    }
}

/// Inside the chat's own id, so it is forgotten with the chat.
fn id_of(name: &str) -> String {
    format!("{}/live/{name}", crate::chat::CHAT_PAGE)
}

impl Drawn {
    fn controls(&self) -> impl Iterator<Item = (Control, Node)> {
        controls(&self.begun).into_iter().zip(self.begun.fill(&id_of(&self.piece.name)).controls.into_iter().map(|(_, node)| node))
    }

    /// Every control the person set to something else than the model gave it.
    fn held(&self, kept: &Typed, cx: &App) -> BTreeMap<String, Held> {
        let given: BTreeMap<String, String> = super::read(&self.piece.text).map(|reply| controls(&reply)).unwrap_or_default().into_iter().map(|control| (control.name, control.begins)).collect();
        let set = self.controls().filter_map(|(control, node)| {
            let (value, began) = (elements::value_of(&node, kept, cx)?, given.get(&control.name)?.clone());
            let held = Held { times_set: self.piece.times_set(&control.name), value, began };
            (held.value != held.began).then_some((control.name, held))
        });
        set.collect()
    }
}

/// The piece as it is drawn next. A control that is as it was keeps what is drawn (a cursor in a
/// box, a slider held) wherever it stands now; another begins with what the person had there, while
/// that holds, or else with what the model gave.
fn changed(old: Option<Drawn>, piece: &Piece, held: &BTreeMap<String, Held>, kept: &Typed) -> Result<Drawn, Vec<String>> {
    let id = id_of(&piece.name);
    let given = super::read(&piece.text)?;
    let nodes = |reply: &Reply| reply.fill(&id).controls.into_iter().map(|(_, node)| node).collect::<Vec<_>>();
    let mut before: Vec<(Control, Node, Node)> = Vec::new();
    let mut times_set = BTreeMap::new();
    if let Some(old) = old {
        let gave = super::read(&old.piece.text).map(|reply| nodes(&reply)).unwrap_or_default();
        before = old.controls().zip(gave).map(|((control, drawn), gave)| (control, drawn, gave)).collect();
        times_set = old.piece.times_set;
    }
    let (mut text, mut moves, mut taken) = (piece.text.clone(), Vec::new(), BTreeSet::new());
    for (place, (control, node)) in controls(&given).iter().zip(nodes(&given)).enumerate() {
        let is_as_it_was = |(at, (was, _, gave)): &(usize, &(Control, Node, Node))| !taken.contains(at) && was.name == control.name && gave.element == node.element && times_set.get(&control.name).copied().unwrap_or_default() == piece.times_set(&control.name);
        let same = before.iter().enumerate().find(is_as_it_was);
        let begins = match same {
            Some((at, (was, drawn, _))) => {
                taken.insert(at);
                moves.push((drawn.id.to_string(), node.id.to_string()));
                Some(was.begins.as_str())
            }
            None => piece.still_holds(control, held),
        };
        // One that takes the value no more (its range is another) begins with the model's.
        if let Some(begins) = begins.filter(|begins| *begins != control.begins) {
            text = AsAReply.put_in(&text, place, begins).unwrap_or(text);
        }
    }
    let begun = super::read(&text)?;
    kept.moved(&moves);
    nodes(&begun).iter().filter(|node| !moves.iter().any(|(_, to)| **to == *node.id)).for_each(|node| kept.forget(&node.id));
    Ok(Drawn { piece: piece.clone(), begun })
}
