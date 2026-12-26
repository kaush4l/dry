//! live.rs: the artifact `live`: pieces of UI in the chat that the model changes where they are. A
//! reply is said once; a score, a timer or a mixer stays, and is another each time it is looked at.
//!
//! ```text
//! live.show(game, elements) ─► kept as text ─► drawn once, after the message that showed it
//! live.set(game, Score, 4)  ─► one value of that text      │
//!                                                          ▼ the person moves a slider
//! # Open  ◄─ the text, with what they set in it ◄── Pieces::hold
//! ```
//!
//! The pieces are kept nowhere: they are read back from the history's `live.…` lines. What the
//! person set is kept while the app runs, and holds until the model sets the same value itself. What
//! an element is, only the app knows (`Elements`); this never looks inside one.

use std::any::Any;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use engine::tool::{Artifact, Called, Live, Made, Part, Tool, at_once};
use engine::{Message, ReactEngine};

use crate::desk::parts;

/// The artifact's name, as an agent's `tools:` line has it.
pub const LIVE: &str = "live";

/// The place of a call that is made now: one read back from the history has its message's.
const NOW: usize = usize::MAX;

/// What the app knows of the elements in a text.
pub trait Elements: Send + Sync {
    /// The text as it is kept, when it can be drawn; or what is wrong with it.
    fn check(&self, text: &str) -> Result<String, String>;
    /// The text with one value changed: the one of the element that goes by `name`.
    fn set(&self, text: &str, name: &str, value: &str) -> Result<String, String>;
    /// What the person can set in it, in the order written.
    fn controls(&self, text: &str) -> Vec<Control>;
    /// The text with what the person set written in the control at `at` of those: by its place, since
    /// a label may have the same words.
    fn put_in(&self, text: &str, at: usize, value: &str) -> Result<String, String>;
    /// `How loud?` and `how-loud` are one name.
    fn named(&self, words: &str) -> String;
}

#[derive(Debug, Clone, PartialEq)]
pub struct Control {
    /// As `Elements::named` gives it.
    pub name: String,
    /// As the person reads it.
    pub words: String,
    /// What it has in it before the person sets anything.
    pub begins: String,
}

/// Where nothing draws elements: any text is shown as it is.
struct AsWritten;

impl Elements for AsWritten {
    fn check(&self, text: &str) -> Result<String, String> {
        Ok(text.to_string())
    }
    fn set(&self, _: &str, _: &str, _: &str) -> Result<String, String> {
        Err("this page has no elements to set: give the whole text to live.update".to_string())
    }
    fn controls(&self, _: &str) -> Vec<Control> {
        Vec::new()
    }
    fn put_in(&self, text: &str, _: usize, _: &str) -> Result<String, String> {
        Ok(text.to_string())
    }
    fn named(&self, words: &str) -> String {
        words.trim().to_lowercase()
    }
}

/// One piece, as the history has it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Piece {
    pub name: String,
    pub text: String,
    /// The place of the message that first showed it: in the history, and in a `View` among the
    /// messages a page shows.
    pub shown_at: usize,
    /// How many times the model set each value, by its element's name: after that, what the person
    /// had there before no longer holds.
    pub times_set: BTreeMap<String, u32>,
    /// Its elements were given in answer to the person's last words, so those words are of what it
    /// was before.
    pub is_new: bool,
}

/// What the person set in one control.
#[derive(Debug, Clone, PartialEq)]
pub struct Held {
    pub value: String,
    /// What the control began with, and how many times the model had set it, when they did.
    pub began: String,
    pub times_set: u32,
}

/// By piece, then by control.
pub type HeldInAll = BTreeMap<String, BTreeMap<String, Held>>;

impl Piece {
    pub fn times_set(&self, control: &str) -> u32 {
        self.times_set.get(control).copied().unwrap_or_default()
    }

    /// It asks the person something they have not had the time to answer.
    fn waits(&self) -> bool {
        self.is_new && self.text.lines().any(|line| line.trim_start().starts_with("- say:"))
    }

    /// Other elements for it, unless it waits for the person: a model took their last words for an
    /// answer to the question it had only just put there, and went on to the end without them. Told
    /// that it might insist, it did.
    fn becomes(&mut self, text: String, at: usize) -> Result<(), String> {
        if at == NOW && self.waits() {
            return Err(format!("not changed: you showed {} just now, and the person has not answered it. Their last words were about what it showed before. End with a reply and wait for them. A mistake in it is put right with live.set", self.name));
        }
        self.text = text;
        self.is_new = at == NOW;
        Ok(())
    }

    /// What the person set in this control, unless the model has set it since.
    pub fn still_holds<'a>(&self, control: &Control, held: &'a BTreeMap<String, Held>) -> Option<&'a str> {
        let held = held.get(&control.name)?;
        let is_the_same = held.began == control.begins && held.times_set == self.times_set(&control.name);
        is_the_same.then_some(held.value.as_str())
    }
}

/// What the app and the engine share of the pieces: how elements are read, and what the person set.
pub struct Pieces {
    elements: Arc<dyn Elements>,
    /// By agent.
    held: Mutex<BTreeMap<String, HeldInAll>>,
}

impl Pieces {
    pub fn new(elements: Arc<dyn Elements>) -> Arc<Pieces> {
        Arc::new(Pieces { elements, held: Mutex::default() })
    }

    pub(crate) fn as_written() -> Arc<Pieces> {
        Pieces::new(Arc::new(AsWritten))
    }

    /// What the person has set by now in all of an agent's pieces, in place of what it was.
    pub fn hold(&self, agent: &str, held: HeldInAll) {
        self.held.lock().unwrap().insert(agent.to_string(), held);
    }

    /// What the person set in one of them.
    pub fn held(&self, agent: &str, piece: &str) -> BTreeMap<String, Held> {
        self.held.lock().unwrap().get(agent).and_then(|all| all.get(piece)).cloned().unwrap_or_default()
    }

    /// The artifact, made for each agent.
    pub fn made(self: &Arc<Pieces>) -> Made {
        let pieces = self.clone();
        Made { name: LIVE.into(), make: Arc::new(move |spec| Shown::of(&pieces, &spec.name).artifact().into()) }
    }
}

/// The pieces an engine has in its chat, the oldest first; none without the artifact.
pub fn shown(engine: &ReactEngine) -> Vec<Piece> {
    let live = engine.tools.parts.iter().find_map(|part| match part {
        Part::Artifact(artifact) if artifact.name == LIVE => artifact.context.as_deref(),
        _ => None,
    });
    // From "anything that says something of itself" back to the one kind made here.
    live.and_then(|live| (live as &dyn Any).downcast_ref::<Shown>()).map(|shown| shown.list.lock().unwrap().clone()).unwrap_or_default()
}

/// One agent's pieces, as its engine works with them.
#[derive(Clone)]
struct Shown {
    pieces: Arc<Pieces>,
    agent: String,
    list: Arc<Mutex<Vec<Piece>>>,
}

impl Shown {
    fn of(pieces: &Arc<Pieces>, agent: &str) -> Self {
        Shown { pieces: pieces.clone(), agent: agent.to_string(), list: Arc::default() }
    }

    fn artifact(&self) -> Artifact {
        let parts = vec![
            self.tool("show", &["name", "elements"], "Puts a piece in the chat, under a name you give it: live.show(game, the elements as a block)."),
            self.tool("update", &["name", "elements"], "Gives a piece other elements, in the same place. What the person set stays where a control keeps its name."),
            self.tool("set", &["name", "element", "value"], "Changes one value and nothing else, by the element's words, or by what it is when there is one of it: live.set(game, progress, 40), live.set(game, Volume, 7), or a table's row by its first cell, live.set(game, Ada, 12)."),
            self.tool("remove", &["name"], "Takes a piece away."),
        ];
        let description = "Pieces of UI that stay in the chat and change in place: a score, a quiz, a timer, a mixer. Each holds what a reply may. You see each one here as it is now, with what the person has set in it.";
        Artifact { name: LIVE.into(), description: description.into(), parts, context: Some(Arc::new(self.clone())) }
    }

    fn tool(&self, name: &'static str, args: &[&str], description: &str) -> Part {
        let shown = self.clone();
        let call = at_once(move |input| shown.does(name, input, NOW));
        Part::Tool(Tool::new(name, description, args, call))
    }

    /// What a call does, now or when the history is read again. `at`: its message's place.
    fn does(&self, tool: &str, input: &str, at: usize) -> Result<String, String> {
        match tool {
            "show" => self.show(input, at),
            "update" => {
                let [name, text] = parts(input, "update(game, the elements as a block)")?;
                self.change(&name.text, |piece, elements| {
                    piece.becomes(elements.check(&text.lines())?, at)?;
                    Ok(format!("updated {}", piece.name))
                })
            }
            "set" => {
                let [name, element, value] = parts(input, "set(game, Volume, 7)")?;
                self.change(&name.text, |piece, elements| {
                    piece.text = elements.set(&piece.text, &element.text, &value.text)?;
                    *piece.times_set.entry(elements.named(&element.text)).or_default() += 1;
                    Ok(format!("{} is {} in {}", element.text, value.text, piece.name))
                })
            }
            "remove" => {
                let name = self.change(input, |piece, _| Ok(piece.name.clone()))?;
                self.list.lock().unwrap().retain(|piece| piece.name != name);
                Ok(format!("removed {name}"))
            }
            _ => Err(format!("live has no tool {tool}")),
        }
    }

    fn show(&self, input: &str, at: usize) -> Result<String, String> {
        let [name, text] = parts(input, "show(game, the elements as a block)")?;
        let name = name.text.trim().to_string();
        if name.is_empty() || name.contains('\n') {
            return Err("first give the piece a name, then a comma: show(game, …)".to_string());
        }
        let text = self.pieces.elements.check(&text.lines())?;
        let mut list = self.list.lock().unwrap();
        // Shown again, it stays where it is: the person looks for it there.
        if let Some(piece) = list.iter_mut().find(|piece| piece.name == name) {
            piece.becomes(text, at)?;
            return Ok(format!("{name} was there: updated in its place"));
        }
        list.push(Piece { name: name.clone(), text, shown_at: at, is_new: at == NOW, ..Piece::default() });
        Ok(format!("{name} is in the chat"))
    }

    /// Changes the piece of this name, or says which there are. One that fails leaves it as it was.
    fn change(&self, name: &str, work: impl FnOnce(&mut Piece, &dyn Elements) -> Result<String, String>) -> Result<String, String> {
        let name = crate::desk::unquoted(name).trim();
        let mut list = self.list.lock().unwrap();
        let Some(piece) = list.iter_mut().find(|piece| piece.name == name) else {
            let names: Vec<&str> = list.iter().map(|piece| piece.name.as_str()).collect();
            return Err(format!("{name}: no piece by that name (there are: {})", if names.is_empty() { "none".to_string() } else { names.join(", ") }));
        };
        work(piece, self.pieces.elements.as_ref())
    }

    /// A piece as the person sees it now, and what in it is theirs.
    fn said(&self, piece: &Piece) -> String {
        let (elements, held) = (self.pieces.elements.as_ref(), self.pieces.held(&self.agent, &piece.name));
        let (mut text, mut set) = (piece.text.clone(), Vec::new());
        for (at, control) in elements.controls(&piece.text).into_iter().enumerate() {
            let Some(value) = piece.still_holds(&control, &held) else { continue };
            set.push(format!("{} = {}", control.words, if value.is_empty() { "(emptied)" } else { value }));
            // A value that cannot be written in is still said below.
            text = elements.put_in(&text, at, value).unwrap_or(text);
        }
        const NEW: &str = "New: the person has not answered this yet, their last words were about what it showed before. It waits for them: end with a reply.";
        let set = match (set.is_empty(), piece.waits()) {
            // Theirs from what stood here before, where a control kept its name: no answer to this.
            (false, true) => format!("Left from before by the person: {}\n{NEW}", set.join(", ")),
            (false, false) => format!("Set by the person: {}", set.join(", ")),
            (true, true) => NEW.to_string(),
            (true, false) => "The person has set nothing in it.".to_string(),
        };
        format!("### {}\n{}\n{set}", piece.name, text.trim_end())
    }
}

impl Live for Shown {
    fn stands(&self) -> bool {
        !self.list.lock().unwrap().is_empty()
    }

    fn context(&self) -> String {
        self.list.lock().unwrap().iter().map(|piece| self.said(piece)).collect::<Vec<_>>().join("\n")
    }

    fn replay(&self, messages: &[Message]) {
        for (at, message) in messages.iter().enumerate() {
            let Some(called) = Called::done_in(message, LIVE) else { continue };
            // What was right when it was called may not be since the app changed; the piece then
            // stays as it was before that call.
            let _ = self.does(&called.name, &called.input, at);
        }
    }
}

#[cfg(test)]
mod tests {
    use engine::Role;

    use super::*;

    /// Lines `name: value`, each one an element the person may set.
    struct Lines;

    impl Elements for Lines {
        fn check(&self, text: &str) -> Result<String, String> {
            if text.contains(':') { Ok(text.to_string()) } else { Err("no elements".to_string()) }
        }
        fn set(&self, text: &str, name: &str, value: &str) -> Result<String, String> {
            let old = self.controls(text).into_iter().find(|control| control.words == name).ok_or(format!("no {name}"))?;
            Ok(text.replace(&format!("{name}: {}", old.begins), &format!("{name}: {value}")))
        }
        fn controls(&self, text: &str) -> Vec<Control> {
            let pairs = text.lines().filter_map(|line| line.split_once(": "));
            pairs.map(|(words, begins)| Control { name: self.named(words), words: words.into(), begins: begins.into() }).collect()
        }
        fn put_in(&self, text: &str, at: usize, value: &str) -> Result<String, String> {
            self.set(text, &self.controls(text)[at].words, value)
        }
        fn named(&self, words: &str) -> String {
            words.to_lowercase()
        }
    }

    fn shown() -> Shown {
        Shown::of(&Pieces::new(Arc::new(Lines)), "chat")
    }

    fn call(shown: &Shown, tool: &str, input: &str) -> Result<String, String> {
        shown.does(tool, input, 0)
    }

    fn set_by_the_person(shown: &Shown, control: &str, value: &str, began: &str, times_set: u32) {
        let held = Held { value: value.into(), began: began.into(), times_set };
        shown.pieces.hold("chat", BTreeMap::from([("mix".to_string(), BTreeMap::from([(control.to_string(), held)]))]));
    }

    #[test]
    fn a_piece_is_shown_changed_in_place_and_removed() {
        let shown = shown();
        assert_eq!(call(&shown, "show", "mix, <<<\nRed: 1\nBlue: 2\n>>>").unwrap(), "mix is in the chat");
        assert_eq!(call(&shown, "set", "mix, Red, 9").unwrap(), "Red is 9 in mix");
        assert_eq!(shown.context(), "### mix\nRed: 9\nBlue: 2\nThe person has set nothing in it.");
        assert_eq!(call(&shown, "update", "mix, \"Red: 3\"").unwrap(), "updated mix");
        assert_eq!(call(&shown, "show", "mix, \"Red: 4\"").unwrap(), "mix was there: updated in its place");
        assert_eq!(shown.list.lock().unwrap().len(), 1);
        assert_eq!(call(&shown, "remove", "mix").unwrap(), "removed mix");
        assert_eq!(shown.context(), "");
    }

    #[test]
    fn a_question_shown_in_answer_to_the_person_is_said_to_wait_for_them() {
        let quiz = "quiz, <<<\nScore: 1\n- button: Next\n  - say: Mars\n>>>";
        let ends_with = |shown: &Shown, words: &str| shown.context().lines().last().unwrap().starts_with(words);
        let shown = shown();
        shown.does("show", quiz, NOW).unwrap();
        assert!(ends_with(&shown, "New: the person has not answered this yet"), "{}", shown.context());
        // Read back for the person's next words, it is what those words are about.
        shown.does("update", quiz, 3).unwrap();
        assert!(ends_with(&shown, "The person has set nothing in it."), "{}", shown.context());
        // With no button, nothing is waited for.
        let shown = Shown::of(&Pieces::new(Arc::new(Lines)), "chat");
        shown.does("show", "quiz, \"Score: 1\"", NOW).unwrap();
        shown.does("update", "quiz, \"Score: 2\"", NOW).unwrap();
        assert!(ends_with(&shown, "The person has set nothing in it."), "{}", shown.context());
    }

    /// `True` and `False` again: what they picked for the last question is still picked.
    #[test]
    fn what_is_left_from_the_question_before_is_no_answer_to_a_new_one() {
        let asks = |number: u8| format!("mix, <<<\nQuestion {number}\nAnswer: True\n- button: Next\n  - say: {{answer}}\n>>>");
        let shown = shown();
        shown.does("show", &asks(1), 0).unwrap();
        set_by_the_person(&shown, "answer", "False", "True", 0);
        assert!(shown.context().ends_with("\nSet by the person: Answer = False"), "{}", shown.context());
        shown.does("update", &asks(2), NOW).unwrap();
        assert!(shown.context().contains("\nLeft from before by the person: Answer = False\nNew: the person has not answered this yet"), "{}", shown.context());
    }

    #[test]
    fn a_question_the_person_has_not_answered_is_not_replaced_by_another() {
        let asks = |number: u8| format!("quiz, <<<\nQuestion: {number}\n- button: Next\n  - say: Mars\n>>>");
        let shown = shown();
        shown.does("show", &asks(1), 0).unwrap();
        shown.does("update", &asks(2), NOW).unwrap();
        let held = shown.does("update", &asks(3), NOW).unwrap_err();
        assert!(held.starts_with("not changed: you showed quiz just now"), "{held}");
        assert!(shown.context().contains("Question: 2"), "{}", shown.context());
        shown.does("set", "quiz, Question, 9", NOW).unwrap();
        assert!(shown.context().contains("Question: 9"), "{}", shown.context());
    }

    #[test]
    fn a_wrong_call_says_why_and_leaves_the_piece_as_it_was() {
        let shown = shown();
        assert_eq!(call(&shown, "update", "mix, \"Red: 1\"").unwrap_err(), "mix: no piece by that name (there are: none)");
        call(&shown, "show", "mix, \"Red: 1\"").unwrap();
        assert_eq!(call(&shown, "update", "mix, words").unwrap_err(), "no elements");
        assert_eq!(call(&shown, "set", "mix, Green, 1").unwrap_err(), "no Green");
        assert_eq!(call(&shown, "remove", "game").unwrap_err(), "game: no piece by that name (there are: mix)");
        assert!(shown.context().starts_with("### mix\nRed: 1\n"));
    }

    /// Theirs until the model says otherwise: a change elsewhere leaves it, a new beginning or a
    /// value set by name takes its place, even one that is what the control began with.
    #[test]
    fn what_the_person_set_is_told_and_stays_until_the_model_sets_the_same() {
        let shown = shown();
        call(&shown, "show", "mix, <<<\nRed: 1\nBlue: 2\n>>>").unwrap();
        set_by_the_person(&shown, "red", "7", "1", 0);
        assert_eq!(shown.context(), "### mix\nRed: 7\nBlue: 2\nSet by the person: Red = 7");
        call(&shown, "update", "mix, <<<\nGreen: 5\nRed: 1\n>>>").unwrap();
        assert!(shown.context().contains("Set by the person: Red = 7"));
        call(&shown, "set", "mix, Red, 1").unwrap();
        assert_eq!(shown.context(), "### mix\nGreen: 5\nRed: 1\nThe person has set nothing in it.");
    }

    #[test]
    fn the_history_gives_the_pieces_back_each_at_the_message_that_showed_it() {
        let said = |name: &str, input: &str, came: Result<String, String>| Message::now(Role::Tool, Called::new(name, input, came).write());
        let messages = [
            Message::now(Role::Person, "Play."),
            said("live.show", "mix, <<<\nRed: 1\n>>>", Ok("shown".into())),
            said("live.set", "mix, Red, 5", Ok("set".into())),
            said("live.set", "mix, Red, 6", Err("no".into())),
        ];
        let shown = shown();
        shown.replay(&messages);
        let list = shown.list.lock().unwrap().clone();
        assert_eq!(list, [Piece { name: "mix".into(), text: "Red: 5".into(), shown_at: 1, times_set: BTreeMap::from([("red".to_string(), 1)]), ..Piece::default() }]);
    }
}
