//! The place of whoever is picked to hear, or to speak. The page has one listener and one speaker for as
//! long as it is there; which model is behind them moves with the pointer in the preferences, as a look
//! moves with the theme.
//!
//! ```text
//!   the pointer moves ─► the new one gets ready ─► it takes the place where nothing is cut:
//!                                │                   a sentence ends in the old voice,
//!                                │                   a dictation ends with the old listener
//!                                └─ it cannot be ──► the old one stays, and the app puts the pointer back
//! ```

use std::cell::{Cell, RefCell, RefMut};

use super::{Away, Can, Heard, Listen, Listener, Said, Say, Speaker, Voice, Why};

/// What the slot asks of the app: who is picked now, whether they are ready, and to be given one.
pub trait Sources<T: ?Sized> {
    fn picked(&self) -> String;
    /// It can take its place now. While it is being read into memory it cannot.
    fn is_ready(&self, id: &str) -> bool;
    fn make(&self, id: &str) -> Box<T>;
}

struct Now<T: ?Sized> {
    id: String,
    it: Box<T>,
}

pub struct Slot<T: ?Sized> {
    sources: Box<dyn Sources<T>>,
    now: RefCell<Now<T>>,
    /// It listens, or says a sentence: nobody takes its place meanwhile.
    is_busy: Cell<bool>,
}

impl<T: ?Sized> Slot<T> {
    pub fn new(sources: Box<dyn Sources<T>>) -> Slot<T> {
        let id = sources.picked();
        let it = sources.make(&id);
        Slot { sources, now: RefCell::new(Now { id, it }), is_busy: Cell::new(false) }
    }

    /// Who has the place. The one picked takes it first, when it is ready and nothing would be cut.
    fn now(&self) -> RefMut<'_, Now<T>> {
        let mut now = self.now.borrow_mut();
        if !self.is_busy.get() {
            let picked = self.sources.picked();
            if picked != now.id && self.sources.is_ready(&picked) {
                *now = Now { it: self.sources.make(&picked), id: picked };
            }
        }
        now
    }
}

/// The listener's place. What listens all the time for the wake word is always the system's own: a model
/// that worked all day would empty a battery.
pub struct ListenerSlot {
    picked: Slot<dyn Listener>,
    always: Box<dyn Listener>,
    is_always: bool,
}

impl ListenerSlot {
    pub fn new(sources: Box<dyn Sources<dyn Listener>>, always: Box<dyn Listener>) -> ListenerSlot {
        ListenerSlot { picked: Slot::new(sources), always, is_always: false }
    }

    /// The one that listens now, or did last.
    fn with<R>(&mut self, what: impl FnOnce(&mut dyn Listener) -> R) -> R {
        if self.is_always { what(self.always.as_mut()) } else { what(self.picked.now().it.as_mut()) }
    }
}

impl Listener for ListenerSlot {
    fn can(&self, language: &str) -> Can {
        self.picked.now().it.can(language)
    }

    fn goes_to(&self, language: &str) -> Option<Away> {
        // The one that was picked takes the place with the next `start`, when it is ready: the person is
        // asked before that, so it is the one that counts already.
        let now = self.picked.now();
        let picked = self.picked.sources.picked();
        let takes_over = picked != now.id && self.picked.sources.is_ready(&picked);
        if takes_over { self.picked.sources.make(&picked).goes_to(language) } else { now.it.goes_to(language) }
    }

    fn can_always(&self, language: &str) -> Can {
        self.always.can(language)
    }

    fn always_goes_to(&self, language: &str) -> Option<Away> {
        self.always.goes_to(language)
    }

    fn start(&mut self, ask: &Listen) -> Result<(), Why> {
        // One that listened to the end gives its place now; and only one microphone is open. A dictation
        // that goes on stays with the listener that still has its last words.
        self.with(|before| before.stop());
        if !ask.goes_on {
            self.picked.is_busy.set(false);
        }
        self.is_always = ask.is_long;
        let started = self.with(|listener| listener.start(ask));
        self.picked.is_busy.set(!ask.is_long && started.is_ok());
        started
    }

    fn heard(&mut self) -> Vec<Heard> {
        let heard = self.with(|listener| listener.heard());
        if heard.iter().any(|one| matches!(one, Heard::Ended(_))) {
            self.picked.is_busy.set(false);
        }
        heard
    }

    fn stop(&mut self) {
        self.with(|listener| listener.stop());
    }
}

/// The speaker's place: one sentence is one turn.
pub struct SpeakerSlot(Slot<dyn Speaker>);

impl SpeakerSlot {
    pub fn new(sources: Box<dyn Sources<dyn Speaker>>) -> SpeakerSlot {
        SpeakerSlot(Slot::new(sources))
    }
}

impl Speaker for SpeakerSlot {
    fn can(&self) -> Can {
        self.0.now().it.can()
    }

    fn voices(&self) -> Vec<Voice> {
        self.0.now().it.voices()
    }

    fn say(&mut self, what: &Say) -> Result<(), Why> {
        if self.0.is_busy.replace(false) {
            self.0.now.borrow_mut().it.stop();
        }
        let said = self.0.now().it.say(what);
        self.0.is_busy.set(said.is_ok());
        said
    }

    fn expect(&mut self, what: &Say) {
        // (Another may have the place by then: it makes its own.)
        self.0.now().it.expect(what);
    }

    fn said(&mut self) -> Vec<Said> {
        let said = self.0.now().it.said();
        if said.iter().any(|one| matches!(one, Said::Ended | Said::Failed(_))) {
            self.0.is_busy.set(false);
        }
        said
    }

    fn stop(&mut self) {
        self.0.now().it.stop();
        self.0.is_busy.set(false);
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;

    /// The app, as a test moves it: who is picked, who is ready, and all that was done, in order.
    #[derive(Default)]
    struct World {
        picked: RefCell<String>,
        not_ready: RefCell<String>,
        done: RefCell<Vec<String>>,
        ends: Cell<bool>,
    }

    struct App(Rc<World>);

    impl<T: ?Sized> Sources<T> for App
    where
        One: Into<Box<T>>,
    {
        fn picked(&self) -> String {
            self.0.picked.borrow().clone()
        }
        fn is_ready(&self, id: &str) -> bool {
            *self.0.not_ready.borrow() != id
        }
        fn make(&self, id: &str) -> Box<T> {
            One(id.to_string(), self.0.clone()).into()
        }
    }

    struct One(String, Rc<World>);

    impl From<One> for Box<dyn Speaker> {
        fn from(one: One) -> Self {
            Box::new(one)
        }
    }
    impl From<One> for Box<dyn Listener> {
        fn from(one: One) -> Self {
            Box::new(one)
        }
    }

    impl One {
        fn does(&self, what: &str) {
            self.1.done.borrow_mut().push(format!("{} {what}", self.0));
        }
    }

    impl Speaker for One {
        fn can(&self) -> Can {
            Can::Ready
        }
        fn voices(&self) -> Vec<Voice> {
            vec![Voice { id: self.0.clone(), name: self.0.clone(), language: "en-US".into() }]
        }
        fn say(&mut self, what: &Say) -> Result<(), Why> {
            self.does(&what.words);
            Ok(())
        }
        fn said(&mut self) -> Vec<Said> {
            if self.1.ends.take() { vec![Said::Ended] } else { Vec::new() }
        }
        fn stop(&mut self) {
            self.does("stops");
        }
    }

    impl Listener for One {
        fn can(&self, _: &str) -> Can {
            if self.0 == "deaf" { Can::NotHere(Why::NoKey("A_KEY".into())) } else { Can::Ready }
        }
        fn goes_to(&self, _: &str) -> Option<Away> {
            (self.0 == "far").then(|| Away::Server("https://far.example/v1".into()))
        }
        fn start(&mut self, _: &Listen) -> Result<(), Why> {
            self.does("starts");
            Ok(())
        }
        fn heard(&mut self) -> Vec<Heard> {
            if self.1.ends.take() { vec![Heard::Ended(None)] } else { Vec::new() }
        }
        fn stop(&mut self) {
            self.does("stops");
        }
    }

    fn world() -> Rc<World> {
        let world = Rc::new(World::default());
        *world.picked.borrow_mut() = "old".into();
        world
    }

    fn say(words: &str) -> Say {
        Say { words: words.into(), language: "en-US".into(), voice: None, speed: 1., options: Vec::new() }
    }

    #[test]
    fn a_sentence_ends_in_the_old_voice_and_the_next_is_in_the_new_one() {
        let world = world();
        let mut slot = SpeakerSlot::new(Box::new(App(world.clone())));
        slot.say(&say("One.")).unwrap();
        *world.picked.borrow_mut() = "new".into();
        assert_eq!((slot.said(), slot.voices()[0].name.as_str()), (vec![], "old"));
        world.ends.set(true);
        assert_eq!(slot.said(), [Said::Ended]);
        slot.say(&say("Two.")).unwrap();
        assert_eq!(*world.done.borrow(), ["old One.", "new Two."]);
    }

    #[test]
    fn while_the_new_one_is_not_ready_and_when_it_never_is_the_old_one_goes_on() {
        let world = world();
        let mut slot = SpeakerSlot::new(Box::new(App(world.clone())));
        (*world.picked.borrow_mut(), *world.not_ready.borrow_mut()) = ("new".into(), "new".into());
        slot.say(&say("One.")).unwrap();
        world.not_ready.borrow_mut().clear();
        slot.say(&say("Two.")).unwrap();
        assert_eq!(*world.done.borrow(), ["old One.", "old stops", "new Two."]);
    }

    #[test]
    fn one_that_sends_the_sound_away_says_so_before_it_has_the_place() {
        let world = world();
        let mut slot = ListenerSlot::new(Box::new(App(world.clone())), Box::new(One("system".into(), world.clone())));
        slot.start(&Listen { language: "en-US".into(), expects: Vec::new(), is_long: false, goes_on: false }).unwrap();
        assert_eq!(slot.goes_to("en-US"), None);
        *world.picked.borrow_mut() = "far".into();
        assert_eq!(slot.goes_to("en-US"), Some(Away::Server("https://far.example/v1".into())));
    }

    #[test]
    fn a_dictation_ends_with_the_old_listener_and_the_wake_word_is_the_systems() {
        let world = world();
        let always = One("system".into(), world.clone());
        let mut slot = ListenerSlot::new(Box::new(App(world.clone())), Box::new(always));
        let ask = |is_long| Listen { language: "en-US".into(), expects: Vec::new(), is_long, goes_on: false };
        slot.start(&ask(false)).unwrap();
        *world.picked.borrow_mut() = "new".into();
        slot.stop();
        // Pressed again before the last words came, it goes on with the one that has them.
        slot.start(&Listen { goes_on: true, ..ask(false) }).unwrap();
        slot.stop();
        world.ends.set(true);
        assert_eq!(slot.heard(), [Heard::Ended(None)]);
        slot.start(&ask(false)).unwrap();
        slot.start(&ask(true)).unwrap();
        let starts: Vec<String> = world.done.borrow().iter().filter(|one| one.ends_with("starts")).cloned().collect();
        assert_eq!(starts, ["old starts", "old starts", "new starts", "system starts"]);
        assert!(world.done.borrow().contains(&"new stops".to_string()), "one microphone is open at a time");
    }

    #[test]
    fn whether_the_wake_word_may_be_listened_for_is_asked_of_the_one_that_hears_it() {
        use crate::voice::{Senses, Settings, State};
        for picked in ["far", "deaf"] {
            let world = world();
            *world.picked.borrow_mut() = picked.into();
            let slot = ListenerSlot::new(Box::new(App(world.clone())), Box::new(One("system".into(), world.clone())));
            let mut senses = Senses::new(Box::new(slot), Box::new(One("voice".into(), world.clone())), Settings::default());
            senses.always(true, std::time::Duration::ZERO);
            assert_eq!((senses.state(), senses.asks_to_send_sound(), senses.why()), (State::Waiting, None, None), "{picked} is not the one that would hear it");
            assert!(world.done.borrow().contains(&"system starts".to_string()));
            // To dictate, it is the one picked: it is asked about, or says why it cannot.
            senses.press("", std::time::Duration::ZERO);
            assert_eq!((senses.asks_to_send_sound().is_some(), senses.why().is_some()), (picked == "far", picked == "deaf"));
        }
    }
}
