//! Hearing and speaking put together, over whichever listener and speaker the device has: what a
//! press does, what each moment brings (`step`), and what the page shows. The page only draws it,
//! puts the draft in its box, and does what `step` gives back.
//!
//! It never listens while it speaks, and to begin to dictate silences it.

use std::collections::VecDeque;
use std::time::Duration;

use super::{Away, Can, Do, Draft, Heard, Hearing, Listen, Listener, Move, Settings, Speaker, State, Talker, ToMend, Why, sentences};

/// How many levels the waveform shows, the newest last.
pub const LEVELS: usize = 48;

/// What the person wanted when they were told that the sound leaves the device.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Wanted {
    Dictate,
    Always,
}

pub struct Senses {
    listener: Box<dyn Listener>,
    speaker: Box<dyn Speaker>,
    settings: Settings,
    hearing: Hearing,
    talker: Talker,
    /// The box, while its words are dictated and until they are sent.
    draft: Option<Draft>,
    /// The session the listener runs in.
    runs: Option<usize>,
    levels: VecDeque<f32>,
    /// What waits for the person's yes to the sound leaving the device, and who would get it.
    asks: Option<(Wanted, Away)>,
    /// Why it does not listen, or not speak.
    why: Option<Why>,
    is_aloud: bool,
    /// The dictation that begins is the one that was stopped a moment ago.
    goes_on: bool,
    /// What came of a press, for the next step.
    due: Vec<Do>,
}

impl Senses {
    pub fn new(listener: Box<dyn Listener>, speaker: Box<dyn Speaker>, settings: Settings) -> Senses {
        let hearing = Hearing::new(&settings);
        Senses { listener, speaker, settings, hearing, talker: Talker::default(), draft: None, runs: None, levels: VecDeque::new(), asks: None, why: None, is_aloud: false, goes_on: false, due: Vec::new() }
    }

    // ── What the page shows ──────────────────────────────────────────────

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn state(&self) -> State {
        self.hearing.state()
    }

    pub fn is_always(&self) -> bool {
        self.hearing.is_always()
    }

    /// Replies are read aloud.
    pub fn is_aloud(&self) -> bool {
        self.is_aloud
    }

    pub fn is_speaking(&self) -> bool {
        self.talker.is_talking()
    }

    /// The microphone is open now.
    pub fn is_open(&self) -> bool {
        self.runs.is_some()
    }

    /// Whether `step` has anything to look at: while it has, it is called some ten times a second.
    pub fn is_at_work(&self) -> bool {
        self.state() != State::Off || self.is_speaking() || !self.due.is_empty()
    }

    pub fn can_listen(&self) -> Can {
        self.listener.can(&self.settings.language)
    }

    /// The same for the wake word, which another may listen for.
    pub fn can_always(&self) -> Can {
        self.listener.can_always(&self.settings.language)
    }

    pub fn can_speak(&self) -> Can {
        self.speaker.can()
    }

    pub fn levels(&self) -> &VecDeque<f32> {
        &self.levels
    }

    /// The command as heard until now.
    pub fn command(&self) -> String {
        self.hearing.command()
    }

    /// The person is to say whether the sound may go to this one.
    pub fn asks_to_send_sound(&self) -> Option<&Away> {
        self.asks.as_ref().map(|(_, away)| away)
    }

    pub fn why(&self) -> Option<&Why> {
        self.why.as_ref()
    }

    pub fn draft(&self) -> Option<&Draft> {
        self.draft.as_ref()
    }

    /// Where the draft's words moved since this was last asked, for what points into the box.
    pub fn take_moves(&mut self) -> Vec<Move> {
        self.draft.as_mut().map(Draft::take_moves).unwrap_or_default()
    }

    // ── What the person does ─────────────────────────────────────────────

    /// What they chose is this now.
    pub fn follow(&mut self, settings: Settings) {
        if settings == self.settings {
            return;
        }
        let is_said_otherwise = (&settings.language, &settings.voice, settings.speed) != (&self.settings.language, &self.settings.voice, self.settings.speed);
        // What listens begins anew in the other language, or for the other wake word.
        if (&settings.language, &settings.wake) != (&self.settings.language, &self.settings.wake) {
            self.hearing.begin_anew();
        }
        self.hearing.follow(&settings);
        self.settings = settings;
        if is_said_otherwise {
            self.talker.change(self.speaker.as_mut());
        }
    }

    /// The microphone button, over a box that holds `text`.
    pub fn press(&mut self, text: &str, now: Duration) {
        if self.state() != State::Dictating && !self.may_begin(Wanted::Dictate) {
            return;
        }
        self.goes_on = self.state() == State::Finishing;
        self.talker.stop(self.speaker.as_mut());
        self.hearing.speaks(false, now);
        if self.draft.as_ref().is_none_or(|draft| draft.text() != text) {
            self.draft = Some(Draft::of(text));
        }
        self.hearing.press(now);
        self.sync(now);
    }

    /// The switch of always listening.
    pub fn always(&mut self, is_on: bool, now: Duration) {
        if is_on && !self.may_begin(Wanted::Always) {
            return;
        }
        self.hearing.always(is_on, now);
        self.sync(now);
    }

    /// Their answer to the sound leaving the device. A yes is given back with whom it is for, for whoever
    /// calls this to keep.
    pub fn send_sound(&mut self, yes: bool, text: &str, now: Duration) -> Option<Away> {
        let (wanted, away) = self.asks.take().filter(|_| yes)?;
        // Another may have been picked since they were asked: a yes is only for the one they were told of.
        let is_for = |wanted: Wanted| self.goes_to(wanted).as_ref() == Some(&away);
        let (dictate, always) = (is_for(Wanted::Dictate), is_for(Wanted::Always));
        self.settings.may_send_sound |= dictate;
        self.settings.may_send_always |= always;
        let agreed = match wanted {
            Wanted::Dictate => {
                self.press(text, now);
                dictate
            }
            Wanted::Always => {
                self.always(true, now);
                always
            }
        };
        agreed.then_some(away)
    }

    /// Escape: end what listens to them, or else what speaks. False: there was nothing to end.
    pub fn escape(&mut self, now: Duration) -> bool {
        if self.hearing.escape(now) {
            self.sync(now);
            return true;
        }
        let was_speaking = self.is_speaking();
        self.stop_speaking(now);
        was_speaking
    }

    /// The box holds this now, by their hand.
    pub fn typed(&mut self, text: &str) {
        if let Some(draft) = &mut self.draft {
            draft.typed(text);
        }
    }

    /// What the box held is sent, or gone: it is typed into anew.
    pub fn sent(&mut self, now: Duration) {
        self.draft = None;
        self.hearing.sent(now);
        self.sync(now);
    }

    /// Undo: false when no mending is there to be taken back.
    pub fn take_back(&mut self) -> bool {
        self.draft.as_mut().is_some_and(Draft::take_back)
    }

    /// Read replies aloud from now on, beginning with the last one; or not any more.
    pub fn aloud(&mut self, is_on: bool, last: Option<&str>, now: Duration) {
        self.is_aloud = is_on;
        self.why = None;
        if !is_on {
            return self.stop_speaking(now);
        }
        if let Can::NotHere(why) = self.can_speak() {
            (self.is_aloud, self.why) = (false, Some(why));
        } else if let Some(last) = last {
            self.replied(last, now);
        }
    }

    pub fn stop_speaking(&mut self, now: Duration) {
        self.talker.stop(self.speaker.as_mut());
        self.hearing.speaks(false, now);
        self.sync(now);
    }

    // ── What happens ─────────────────────────────────────────────────────

    /// The agent replied. Said aloud when the person wants it, and is not speaking themselves.
    pub fn replied(&mut self, reply: &str, now: Duration) {
        let person_speaks = matches!(self.state(), State::Dictating | State::Finishing | State::Taking);
        if !self.is_aloud || person_speaks {
            return;
        }
        self.talker.say(sentences(reply), self.speaker.as_mut());
        // The microphone is closed before the first word, and a browser speaks only from a press.
        self.hearing.speaks(self.talker.is_talking(), now);
        self.sync(now);
        self.talk(now);
    }

    /// The words to mend now, if any are and the person wants it.
    pub fn to_mend(&self) -> Option<ToMend> {
        let is_over = !matches!(self.state(), State::Dictating | State::Finishing);
        self.draft.as_ref().filter(|_| self.settings.mends)?.to_mend(is_over)
    }

    /// What the model made of them; none: they stay as they were said, and are not asked for again.
    pub fn mended(&mut self, asked: &ToMend, words: Option<&str>) {
        if let Some(draft) = &mut self.draft {
            draft.mend(asked, words.unwrap_or(&asked.words));
        }
    }

    /// Look at what came, and at the time. The words go into the draft; what else is to be done is
    /// given back.
    pub fn step(&mut self, now: Duration) -> Vec<Do> {
        self.talk(now);
        self.hearing.speaks(self.talker.is_talking(), now);
        let mut due = std::mem::take(&mut self.due);
        for heard in self.listener.heard() {
            // What still comes of a microphone that was closed, or is to begin anew, counts only at the
            // end of a dictation.
            let is_current = self.runs.is_some() && self.runs == self.hearing.wants();
            if !is_current && self.state() != State::Finishing {
                continue;
            }
            if let Heard::Level(level) = heard {
                self.levels.push_back(level);
                continue;
            }
            due.extend(self.hearing.hears(heard, now));
        }
        while self.levels.len() > LEVELS {
            self.levels.pop_front();
        }
        due.extend(self.hearing.tick(now));
        // (The words are put first: a microphone that opens closes the phrase before it.)
        due.retain(|one| !self.is_done_here(one));
        self.sync(now);
        due
    }

    /// Do what concerns the draft and the notes alone.
    fn is_done_here(&mut self, one: &Do) -> bool {
        match one {
            Do::Put { words, is_final } => {
                if let Some(draft) = &mut self.draft {
                    draft.hears(words, *is_final);
                }
                true
            }
            Do::Finished => {
                if let Some(draft) = &mut self.draft {
                    draft.settle();
                }
                false
            }
            Do::Tell(why) => {
                self.why = Some(why.clone());
                true
            }
            Do::Mend | Do::Command(_) => false,
        }
    }

    fn talk(&mut self, now: Duration) {
        if let Err(why) = self.talker.follow(&self.settings, self.speaker.as_mut(), now) {
            (self.is_aloud, self.why) = (false, Some(why));
        }
    }

    /// Whether it may listen: it can, and the person knows where the sound goes.
    fn may_begin(&mut self, wanted: Wanted) -> bool {
        (self.asks, self.why) = (None, None);
        let can = match wanted {
            Wanted::Dictate => self.can_listen(),
            Wanted::Always => self.can_always(),
        };
        if let Can::NotHere(why) = can {
            self.why = Some(why);
            return false;
        }
        self.asks = self.not_agreed(wanted).map(|away| (wanted, away));
        self.asks.is_none()
    }

    fn goes_to(&self, wanted: Wanted) -> Option<Away> {
        match wanted {
            Wanted::Dictate => self.listener.goes_to(&self.settings.language),
            Wanted::Always => self.listener.always_goes_to(&self.settings.language),
        }
    }

    /// Who would get the sound without the person's yes; none: it stays on this device, or they said it.
    fn not_agreed(&self, wanted: Wanted) -> Option<Away> {
        let is_agreed = match wanted {
            Wanted::Dictate => self.settings.may_send_sound,
            Wanted::Always => self.settings.may_send_always,
        };
        if is_agreed { None } else { self.goes_to(wanted) }
    }

    /// Listen no more, and ask whether the sound may leave: what listened stayed on this device, and
    /// in the language picked since it would not.
    fn ask_first(&mut self, wanted: Wanted, away: Away, now: Duration) {
        self.runs = None;
        self.listener.stop();
        self.due.extend(self.hearing.turn_off(now));
        self.asks = Some((wanted, away));
    }

    /// Open or close the microphone, as `hearing` wants it. Every opening goes through here, so here it
    /// is looked at last whether the sound may leave.
    fn sync(&mut self, now: Duration) {
        let wants = self.hearing.wants();
        if wants == self.runs {
            return;
        }
        self.levels.clear();
        self.runs = wants;
        if wants.is_none() {
            return self.listener.stop();
        }
        let (wanted, goes_on) = (if self.state() == State::Dictating { Wanted::Dictate } else { Wanted::Always }, std::mem::take(&mut self.goes_on));
        if let Some(away) = self.not_agreed(wanted) {
            return self.ask_first(wanted, away, now);
        }
        // What was still being said is whole as it is: the first words that come now are another phrase.
        if let Some(draft) = &mut self.draft {
            draft.settle();
        }
        let ask = Listen { language: self.settings.language.clone(), expects: vec![self.settings.wake.clone()], is_long: wanted == Wanted::Always, goes_on };
        if let Err(why) = self.listener.start(&ask) {
            self.due.extend(self.hearing.hears(Heard::Ended(Some(why)), now));
            self.runs = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;
    use crate::voice::{Said, Say, Voice};

    /// What a test tells the two to say, and what they were asked.
    #[derive(Default)]
    struct Script {
        can: Option<Can>,
        sends_away: bool,
        /// To this one; none: to the browser's maker.
        server: Option<String>,
        heard: Vec<Heard>,
        is_open: bool,
        starts: Vec<String>,
        said: Vec<Said>,
        asked: Vec<Say>,
        /// It listened and spoke at one time.
        heard_itself: bool,
    }

    #[derive(Clone, Default)]
    struct Scripted(Rc<RefCell<Script>>);

    impl Listener for Scripted {
        fn can(&self, _: &str) -> Can {
            self.0.borrow().can.clone().unwrap_or(Can::Ready)
        }
        fn goes_to(&self, _: &str) -> Option<Away> {
            let script = self.0.borrow();
            script.sends_away.then(|| script.server.clone().map_or(Away::Maker, Away::Server))
        }
        fn start(&mut self, ask: &Listen) -> Result<(), Why> {
            let mut script = self.0.borrow_mut();
            script.heard.clear();
            script.is_open = true;
            script.starts.push(ask.language.clone());
            Ok(())
        }
        fn heard(&mut self) -> Vec<Heard> {
            std::mem::take(&mut self.0.borrow_mut().heard)
        }
        fn stop(&mut self) {
            self.0.borrow_mut().is_open = false;
        }
    }

    impl Speaker for Scripted {
        fn can(&self) -> Can {
            Can::Ready
        }
        fn voices(&self) -> Vec<Voice> {
            Vec::new()
        }
        fn say(&mut self, what: &Say) -> Result<(), Why> {
            let mut script = self.0.borrow_mut();
            script.heard_itself |= script.is_open;
            script.asked.push(what.clone());
            Ok(())
        }
        fn said(&mut self) -> Vec<Said> {
            std::mem::take(&mut self.0.borrow_mut().said)
        }
        fn stop(&mut self) {
            self.0.borrow_mut().said.clear();
        }
    }

    fn at(milliseconds: u64) -> Duration {
        Duration::from_millis(milliseconds)
    }

    fn senses() -> (Senses, Scripted) {
        let script = Scripted::default();
        (Senses::new(Box::new(script.clone()), Box::new(script.clone()), Settings::default()), script)
    }

    fn hears(script: &Scripted, words: &str, is_final: bool) {
        script.0.borrow_mut().heard.push(Heard::Words { words: words.into(), is_final });
    }

    fn draft(senses: &Senses) -> &str {
        senses.draft().map_or("", Draft::text)
    }

    #[test]
    fn a_dictation_goes_into_the_box_is_mended_and_can_be_taken_back() {
        let (mut senses, script) = senses();
        senses.press("Note:", at(0));
        assert!(script.0.borrow().is_open);
        script.0.borrow_mut().heard.push(Heard::Level(0.5));
        hears(&script, "the plan is reddy.", true);
        hears(&script, "she can", false);
        assert_eq!(senses.step(at(100)), []);
        assert_eq!((draft(&senses), senses.levels().len()), ("Note: the plan is reddy. she can", 1));
        assert_eq!(senses.step(at(8_000)), [Do::Mend]);
        let asked = senses.to_mend().unwrap();
        senses.mended(&asked, Some("The plan is ready."));
        senses.press(draft(&senses).to_string().as_str(), at(9_000));
        assert!(!script.0.borrow().is_open, "the microphone is closed at the press");
        hears(&script, "she can come", true);
        script.0.borrow_mut().heard.push(Heard::Ended(None));
        assert_eq!(senses.step(at(9_100)), [Do::Finished]);
        assert_eq!(draft(&senses), "Note: The plan is ready. she can come");
        assert_eq!(senses.to_mend().unwrap().words, "she can come");
        assert!(senses.take_back());
        assert_eq!(draft(&senses), "Note: the plan is reddy. she can come");
        assert!(!senses.is_at_work());
    }

    #[test]
    fn words_that_could_not_be_mended_are_not_asked_for_again() {
        let (mut senses, script) = senses();
        senses.press("", at(0));
        hears(&script, "One.", true);
        senses.step(at(100));
        let asked = senses.to_mend().unwrap();
        senses.mended(&asked, None);
        assert_eq!((draft(&senses), senses.to_mend()), ("One.", None));
    }

    #[test]
    fn mending_can_be_turned_off() {
        let (mut senses, script) = senses();
        senses.follow(Settings { mends: false, ..Settings::default() });
        senses.press("", at(0));
        hears(&script, "One.", true);
        senses.step(at(100));
        assert_eq!(senses.to_mend(), None);
    }

    #[test]
    fn a_command_is_given_back_and_the_box_is_left_alone() {
        let (mut senses, script) = senses();
        senses.always(true, at(0));
        hears(&script, "Hey, Dry. Open the door", false);
        assert_eq!(senses.step(at(100)), []);
        assert_eq!((senses.state(), senses.command().as_str()), (State::Taking, "Open the door"));
        assert_eq!(senses.step(at(1_600)), [Do::Command("Open the door".into())]);
        assert!(senses.draft().is_none());
        assert_eq!(script.0.borrow().starts.len(), 2, "it listens anew");
    }

    #[test]
    fn it_never_listens_while_it_speaks_and_listens_again_after() {
        let (mut senses, script) = senses();
        senses.always(true, at(0));
        senses.aloud(true, None, at(0));
        senses.replied("One. Two.", at(100));
        assert!(!script.0.borrow().is_open);
        hears(&script, "hey dry one", true);
        senses.step(at(200));
        assert_eq!(senses.state(), State::Waiting, "what comes late of the closed microphone does not count");
        for time in [300, 400] {
            script.0.borrow_mut().said.push(Said::Ended);
            senses.step(at(time));
        }
        assert!(script.0.borrow().is_open && !senses.is_speaking());
        assert_eq!(script.0.borrow().asked.len(), 2);
        assert!(!script.0.borrow().heard_itself);
    }

    #[test]
    fn to_begin_to_dictate_silences_it_and_a_reply_meanwhile_is_not_said() {
        let (mut senses, script) = senses();
        senses.aloud(true, Some("The last reply."), at(0));
        assert!(senses.is_speaking());
        senses.press("", at(100));
        assert!(!senses.is_speaking() && script.0.borrow().is_open);
        senses.replied("Another.", at(200));
        assert!(!senses.is_speaking());
        assert_eq!(script.0.borrow().asked.len(), 1);
    }

    #[test]
    fn replies_are_silent_until_the_person_wants_them_aloud() {
        let (mut senses, script) = senses();
        senses.replied("One.", at(0));
        assert!(script.0.borrow().asked.is_empty());
        senses.aloud(true, None, at(0));
        senses.replied("One.", at(0));
        senses.aloud(false, None, at(100));
        assert!(!senses.is_speaking());
    }

    #[test]
    fn sound_leaves_the_device_only_after_the_persons_yes_asked_once() {
        let (mut senses, script) = senses();
        script.0.borrow_mut().sends_away = true;
        senses.press("", at(0));
        assert!(senses.asks_to_send_sound() == Some(&Away::Maker) && script.0.borrow().starts.is_empty());
        senses.send_sound(false, "", at(0));
        assert!(senses.asks_to_send_sound().is_none() && script.0.borrow().starts.is_empty());
        senses.always(true, at(0));
        senses.send_sound(true, "", at(0));
        assert_eq!((senses.state(), script.0.borrow().starts.len()), (State::Waiting, 1));
        senses.press("", at(0));
        assert!(senses.asks_to_send_sound().is_none());
    }

    #[test]
    fn a_yes_is_only_for_the_one_the_person_was_told_of() {
        let (mut senses, script) = senses();
        script.0.borrow_mut().sends_away = true;
        senses.press("", at(0));
        script.0.borrow_mut().server = Some("https://two.example/v1".into());
        assert_eq!(senses.send_sound(true, "", at(0)), None);
        assert!(script.0.borrow().starts.is_empty() && !senses.settings().may_send_sound);
        let two = Away::Server("https://two.example/v1".into());
        assert_eq!(senses.asks_to_send_sound(), Some(&two), "they are asked about the other");
        assert_eq!(senses.send_sound(true, "", at(0)), Some(two));
        assert_eq!(senses.state(), State::Dictating);
    }

    #[test]
    fn a_language_picked_while_it_listens_sends_no_sound_away_before_the_persons_yes() {
        let german = || Settings { language: "de-DE".into(), ..Settings::default() };
        let (mut senses, script) = senses();
        senses.always(true, at(0));
        script.0.borrow_mut().sends_away = true;
        senses.follow(german());
        senses.step(at(100));
        assert_eq!(script.0.borrow().starts, ["en-US"]);
        assert!(!script.0.borrow().is_open && senses.asks_to_send_sound().is_some() && !senses.is_always());
        senses.send_sound(true, "", at(200));
        assert_eq!((senses.state(), script.0.borrow().starts.as_slice()), (State::Waiting, ["en-US".to_string(), "de-DE".to_string()].as_slice()));
        // The same while they dictate: what they said until then stays, and is over.
        let (mut senses, script) = self::senses();
        senses.press("", at(0));
        hears(&script, "one", false);
        senses.step(at(100));
        script.0.borrow_mut().sends_away = true;
        senses.follow(german());
        senses.step(at(200));
        assert!(!script.0.borrow().is_open && senses.asks_to_send_sound().is_some());
        assert_eq!(senses.step(at(300)), [Do::Finished]);
        senses.send_sound(true, "one", at(400));
        hears(&script, "zwei", false);
        senses.step(at(500));
        assert_eq!((senses.state(), draft(&senses)), (State::Dictating, "one zwei"));
    }

    #[test]
    fn a_microphone_turned_off_right_after_a_change_of_language_is_closed() {
        let (mut senses, script) = senses();
        senses.always(true, at(0));
        senses.follow(Settings { language: "es-ES".into(), ..Settings::default() });
        senses.always(false, at(0));
        assert!(!script.0.borrow().is_open);
    }

    #[test]
    fn a_dictation_begun_again_before_its_last_words_came_keeps_what_was_said() {
        let (mut senses, script) = senses();
        senses.press("", at(0));
        hears(&script, "buy the milk", false);
        senses.step(at(100));
        senses.press("buy the milk", at(200));
        senses.press("buy the milk", at(300));
        hears(&script, "then call", false);
        senses.step(at(400));
        hears(&script, "then call Ada", true);
        senses.step(at(500));
        assert_eq!(draft(&senses), "buy the milk then call Ada");
    }

    #[test]
    fn the_last_words_before_it_waits_again_are_put_once() {
        let (mut senses, script) = senses();
        senses.always(true, at(0));
        senses.press("", at(0));
        hears(&script, "she can", false);
        senses.step(at(100));
        senses.press("she can", at(200));
        hears(&script, "she can come", true);
        script.0.borrow_mut().heard.push(Heard::Ended(None));
        senses.step(at(300));
        assert_eq!((senses.state(), draft(&senses)), (State::Waiting, "she can come"));
    }

    #[test]
    fn what_cannot_listen_says_why_and_opens_nothing() {
        let (mut senses, script) = senses();
        script.0.borrow_mut().can = Some(Can::NotHere(Why::NoMicrophone));
        senses.press("typed", at(0));
        assert_eq!((senses.why(), senses.state()), (Some(&Why::NoMicrophone), State::Off));
        senses.always(true, at(0));
        assert!(!senses.is_always() && script.0.borrow().starts.is_empty());
    }

    #[test]
    fn another_language_begins_anew_in_it() {
        let (mut senses, script) = senses();
        senses.always(true, at(0));
        senses.follow(Settings { language: "es-ES".into(), ..Settings::default() });
        senses.step(at(100));
        assert_eq!(script.0.borrow().starts, ["en-US", "es-ES"]);
    }

    #[test]
    fn escape_ends_the_listening_first_and_then_the_speaking() {
        let (mut senses, _) = senses();
        assert!(!senses.escape(at(0)));
        senses.aloud(true, Some("One."), at(0));
        assert!(senses.escape(at(0)) && !senses.is_speaking());
        senses.press("", at(0));
        assert!(senses.escape(at(0)));
        assert_eq!(senses.state(), State::Finishing);
    }

    #[test]
    fn words_sent_while_dictating_close_the_microphone() {
        let (mut senses, script) = senses();
        senses.press("", at(0));
        hears(&script, "one", false);
        senses.step(at(100));
        senses.sent(at(200));
        assert!(!script.0.borrow().is_open && senses.draft().is_none() && !senses.is_at_work());
    }
}
