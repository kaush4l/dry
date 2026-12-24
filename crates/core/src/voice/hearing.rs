//! What is done with what is heard: the states of the microphone, as plain data. Whoever has the
//! listener asks `wants` after every step and starts or stops it to match; nothing here opens
//! anything.
//!
//! ```text
//!   off ──press──► dictating ──press again, Escape──► finishing ──its last words──► off
//!                     words ─► Put          every 8 s ─► Mend            Finished ─┘
//!
//!   always on:  waiting ──the wake word──► taking ──1.5 s with no new word──► Command ─► waiting
//!                  ▲                          └──Escape, or nothing said for a while──► waiting
//!                  └── while the app speaks, and while the person dictates, it is not listened to
//! ```
//!
//! What is heard while waiting is kept for `KEEPS`, here in memory, only to find a wake word that
//! came in two phrases. It is given to nobody, and forgotten the moment the wait ends.

use std::collections::VecDeque;
use std::time::Duration;

use super::word_list::{after, joined, tokens};
use super::{Heard, Settings, Why, wake};

/// How often dictated words are mended while the person goes on.
const MENDS_EVERY: Duration = Duration::from_secs(8);
/// How long what is heard while waiting is kept.
const KEEPS: Duration = Duration::from_secs(10);
/// How long the wake word alone is an unfinished command.
const PATIENCE: Duration = Duration::from_secs(6);
/// How long the last words are waited for once the microphone is closed.
const LAST_WORDS: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Off,
    /// Words go into the box.
    Dictating,
    /// The microphone is closed; the last words may still come.
    Finishing,
    /// For the wake word.
    Waiting,
    /// The wake word was said: what follows is a command.
    Taking,
}

/// What is to be done now.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    /// These are the words of the phrase being dictated.
    Put { words: String, is_final: bool },
    /// It is time to mend what was dictated.
    Mend,
    /// The dictation is over: no more words come.
    Finished,
    /// Send this.
    Command(String),
    /// The microphone is off, and the person should know why.
    Tell(Why),
}

/// The phrase that is being heard while a command is taken, and the ones before it.
#[derive(Default)]
struct Command {
    settled: String,
    open: String,
    /// How many words of the phrase being heard come before the command: the wake word, and what was
    /// said before it. None: it began in an earlier phrase.
    skips: Option<usize>,
}

impl Command {
    fn words(&self) -> String {
        joined(&self.settled, &self.open)
    }
}

pub struct Hearing {
    state: State,
    is_always: bool,
    is_speaking: bool,
    wake: String,
    silence: Duration,
    /// What was heard while waiting, and when: whole phrases, the newest last.
    kept: VecDeque<(Duration, String)>,
    command: Command,
    /// When the last new word came, or the state began.
    since: Duration,
    /// When the words were last mended.
    mended: Duration,
    /// Another number: the listener begins anew, so that nothing said before counts.
    session: usize,
}

impl Hearing {
    pub fn new(settings: &Settings) -> Hearing {
        Hearing {
            state: State::Off,
            is_always: false,
            is_speaking: false,
            wake: settings.wake.clone(),
            silence: settings.silence,
            kept: VecDeque::new(),
            command: Command::default(),
            since: Duration::ZERO,
            mended: Duration::ZERO,
            session: 0,
        }
    }

    pub fn follow(&mut self, settings: &Settings) {
        self.wake = settings.wake.clone();
        self.silence = settings.silence;
    }

    /// What was said until now does not count: the listener begins anew.
    pub fn begin_anew(&mut self) {
        self.session += 1;
    }

    pub fn state(&self) -> State {
        self.state
    }

    /// The always listening switch is on.
    pub fn is_always(&self) -> bool {
        self.is_always
    }

    /// Whether the microphone is to be open now, and in which session. A listener that runs in
    /// another one begins anew.
    pub fn wants(&self) -> Option<usize> {
        let is_open = match self.state {
            State::Off | State::Finishing => false,
            State::Dictating => true,
            State::Waiting | State::Taking => !self.is_speaking,
        };
        is_open.then_some(self.session)
    }

    /// The command as heard until now.
    pub fn command(&self) -> String {
        self.command.words()
    }

    /// The microphone button: begin to dictate, or end it.
    pub fn press(&mut self, now: Duration) {
        match self.state {
            State::Dictating => self.go(State::Finishing, now),
            // Pressed again before the last words came: it goes on.
            _ => {
                self.go(State::Dictating, now);
                self.mended = now;
            }
        }
    }

    /// Escape. False when there was nothing for it to end.
    pub fn escape(&mut self, now: Duration) -> bool {
        match self.state {
            State::Dictating => self.go(State::Finishing, now),
            State::Taking => self.go(State::Waiting, now),
            _ => return false,
        }
        true
    }

    /// What is in the box was sent: the dictation is over, and what still comes of it is not wanted.
    pub fn sent(&mut self, now: Duration) {
        if matches!(self.state, State::Dictating | State::Finishing) {
            self.rest(now);
        }
    }

    /// The always listening switch.
    pub fn always(&mut self, is_on: bool, now: Duration) {
        self.is_always = is_on;
        if !matches!(self.state, State::Dictating | State::Finishing) {
            self.rest(now);
        }
    }

    /// The app began to speak, or is silent again: it does not listen to itself.
    pub fn speaks(&mut self, is_speaking: bool, now: Duration) {
        let was_speaking = std::mem::replace(&mut self.is_speaking, is_speaking);
        if was_speaking != is_speaking && matches!(self.state, State::Waiting | State::Taking) {
            self.go(State::Waiting, now);
        }
    }

    /// Something came from the listener.
    pub fn hears(&mut self, heard: Heard, now: Duration) -> Vec<Do> {
        match (self.state, heard) {
            // More was said, though its words come later: a command is not over, nor are the last words of a
            // dictation given up while a model still makes them.
            (State::Taking | State::Finishing, Heard::HeldBack) => {
                self.since = now;
                Vec::new()
            }
            (_, Heard::Level(_) | Heard::HeldBack) => Vec::new(),
            (State::Dictating | State::Finishing, Heard::Words { words, is_final }) => vec![Do::Put { words, is_final }],
            (State::Waiting, Heard::Words { words, is_final }) => {
                self.waits(&words, is_final, now);
                Vec::new()
            }
            (State::Taking, Heard::Words { words, is_final }) => {
                self.takes(&words, is_final, now);
                Vec::new()
            }
            (State::Finishing, Heard::Ended(_)) => self.finished(now),
            (State::Off, _) | (_, Heard::Ended(None)) => Vec::new(),
            (_, Heard::Ended(Some(why))) => self.failed(why, now),
        }
    }

    /// Time went by.
    pub fn tick(&mut self, now: Duration) -> Vec<Do> {
        let quiet = now.saturating_sub(self.since);
        match self.state {
            State::Dictating if now.saturating_sub(self.mended) >= MENDS_EVERY => {
                self.mended = now;
                vec![Do::Mend]
            }
            State::Finishing if quiet >= LAST_WORDS => self.finished(now),
            State::Waiting => {
                self.forget(now);
                Vec::new()
            }
            State::Taking => self.is_silent(quiet, now),
            _ => Vec::new(),
        }
    }

    fn waits(&mut self, words: &str, is_final: bool, now: Duration) {
        self.forget(now);
        let before = self.kept.iter().fold(String::new(), |before, (_, phrase)| joined(&before, phrase));
        let Some(end) = wake::end(&joined(&before, words), &self.wake) else {
            if is_final {
                self.kept.push_back((now, words.to_string()));
            }
            return;
        };
        self.kept.clear();
        self.state = State::Taking;
        self.since = now;
        // (Its end is in this phrase: an earlier one would have been found with it.)
        self.command = Command { skips: Some(end.saturating_sub(tokens(&before).len())), ..Command::default() };
        self.takes(words, is_final, now);
    }

    fn takes(&mut self, words: &str, is_final: bool, now: Duration) {
        let had = self.command.words();
        let command = &mut self.command;
        // The phrase may be recognised anew while it goes on, so the wake word is looked for again.
        command.skips = command.skips.map(|skips| wake::end(words, &self.wake).unwrap_or(skips));
        command.open = after(words, command.skips.unwrap_or(0)).to_string();
        if is_final {
            command.settled = command.words();
            command.open.clear();
            command.skips = None;
        }
        if command.words() != had {
            self.since = now;
        }
    }

    /// Whether the command is whole: said, and followed by silence.
    fn is_silent(&mut self, quiet: Duration, now: Duration) -> Vec<Do> {
        let command = self.command.words();
        let enough = if command.is_empty() { PATIENCE } else { self.silence };
        if quiet < enough {
            return Vec::new();
        }
        self.go(State::Waiting, now);
        if command.is_empty() { Vec::new() } else { vec![Do::Command(command)] }
    }

    fn finished(&mut self, now: Duration) -> Vec<Do> {
        self.rest(now);
        vec![Do::Finished]
    }

    fn failed(&mut self, why: Why, now: Duration) -> Vec<Do> {
        // It would fail again at once: the switch goes off with it.
        self.turn_off(now).into_iter().chain([Do::Tell(why)]).collect()
    }

    /// Listen to nothing any more, whatever it is at, the switch too. A dictation is over with it.
    pub fn turn_off(&mut self, now: Duration) -> Option<Do> {
        let was_dictating = self.state == State::Dictating;
        self.is_always = false;
        self.rest(now);
        was_dictating.then_some(Do::Finished)
    }

    /// Where it is when nobody dictates.
    fn rest(&mut self, now: Duration) {
        self.go(if self.is_always { State::Waiting } else { State::Off }, now);
    }

    fn go(&mut self, state: State, now: Duration) {
        self.state = state;
        self.since = now;
        self.kept.clear();
        self.command = Command::default();
        self.session += 1;
    }

    fn forget(&mut self, now: Duration) {
        while self.kept.front().is_some_and(|(at, _)| now.saturating_sub(*at) > KEEPS) {
            self.kept.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(milliseconds: u64) -> Duration {
        Duration::from_millis(milliseconds)
    }

    fn words(words: &str, is_final: bool) -> Heard {
        Heard::Words { words: words.into(), is_final }
    }

    fn waiting() -> Hearing {
        let mut hearing = Hearing::new(&Settings::default());
        hearing.always(true, at(0));
        hearing
    }

    #[test]
    fn nothing_is_listened_to_until_the_person_presses() {
        let mut hearing = Hearing::new(&Settings::default());
        assert_eq!((hearing.state(), hearing.wants()), (State::Off, None));
        assert_eq!(hearing.hears(words("hey dry open it", true), at(0)), []);
        assert_eq!(hearing.tick(at(60_000)), []);
        hearing.press(at(0));
        assert!(hearing.wants().is_some());
    }

    #[test]
    fn dictated_words_go_into_the_box_and_the_last_ones_are_waited_for() {
        let mut hearing = Hearing::new(&Settings::default());
        hearing.press(at(0));
        assert_eq!(hearing.hears(words("one", false), at(100)), [Do::Put { words: "one".into(), is_final: false }]);
        hearing.press(at(200));
        assert_eq!((hearing.state(), hearing.wants()), (State::Finishing, None), "the microphone is closed at once");
        assert_eq!(hearing.hears(words("one two.", true), at(300)), [Do::Put { words: "one two.".into(), is_final: true }]);
        assert_eq!(hearing.hears(Heard::Ended(None), at(400)), [Do::Finished]);
        assert_eq!(hearing.state(), State::Off);
    }

    #[test]
    fn a_dictation_ends_even_when_no_last_words_come() {
        let mut hearing = Hearing::new(&Settings::default());
        hearing.press(at(0));
        assert!(hearing.escape(at(100)));
        assert!(!hearing.escape(at(150)), "it ends already");
        assert_eq!(hearing.tick(at(1_000)), []);
        assert_eq!(hearing.tick(at(2_100)), [Do::Finished]);
    }

    #[test]
    fn dictated_words_are_mended_every_eight_seconds() {
        let mut hearing = Hearing::new(&Settings::default());
        hearing.press(at(1_000));
        assert_eq!(hearing.tick(at(8_900)), []);
        assert_eq!(hearing.tick(at(9_000)), [Do::Mend]);
        assert_eq!(hearing.tick(at(9_100)), []);
        assert_eq!(hearing.tick(at(17_000)), [Do::Mend]);
    }

    #[test]
    fn words_sent_while_dictating_end_it_and_nothing_more_comes_into_the_box() {
        let mut hearing = Hearing::new(&Settings::default());
        hearing.press(at(0));
        hearing.sent(at(100));
        assert_eq!(hearing.state(), State::Off);
        assert_eq!(hearing.hears(words("late", true), at(200)), []);
    }

    #[test]
    fn a_command_is_sent_after_a_second_and_a_half_of_silence() {
        let mut hearing = waiting();
        assert_eq!(hearing.hears(words("Hey, Dry, what's", false), at(1_000)), []);
        assert_eq!((hearing.state(), hearing.command().as_str()), (State::Taking, "what's"));
        hearing.hears(words("Hey, Dry, what's the time?", false), at(1_400));
        assert_eq!(hearing.tick(at(2_800)), []);
        // The same words again are no new ones.
        hearing.hears(words("Hey, Dry, what's the time?", true), at(2_850));
        assert_eq!(hearing.tick(at(2_900)), [Do::Command("what's the time?".into())]);
        assert_eq!(hearing.state(), State::Waiting);
    }

    #[test]
    fn a_command_is_sent_once_and_the_listener_begins_anew_after_it() {
        let mut hearing = waiting();
        let session = hearing.wants();
        hearing.hears(words("hey dry stop", false), at(0));
        assert_eq!(hearing.wants(), session, "it is the same breath");
        assert_eq!(hearing.tick(at(1_500)).len(), 1);
        assert_ne!(hearing.wants(), session, "the phrase it was in is not heard again");
        assert_eq!(hearing.tick(at(9_000)), []);
    }

    #[test]
    fn the_command_goes_on_over_a_short_pause_and_over_phrases() {
        let mut hearing = waiting();
        hearing.hears(words("hey dry", true), at(0));
        assert_eq!(hearing.tick(at(3_000)), [], "the wake word alone is no command");
        hearing.hears(words("Open the settings", true), at(3_100));
        hearing.hears(words("and pick", false), at(4_000));
        hearing.hears(words("and pick a theme", false), at(4_500));
        assert_eq!(hearing.tick(at(6_000)), [Do::Command("Open the settings and pick a theme".into())]);
    }

    #[test]
    fn a_command_is_not_sent_while_more_of_it_is_held_back() {
        let mut hearing = waiting();
        hearing.hears(words("hey dry open the", true), at(0));
        hearing.hears(Heard::HeldBack, at(1_400));
        assert_eq!(hearing.tick(at(1_600)), []);
        hearing.hears(words("door", false), at(2_700));
        assert_eq!(hearing.tick(at(4_200)), [Do::Command("open the door".into())]);
    }

    #[test]
    fn a_wake_word_that_is_heard_otherwise_later_does_not_come_into_the_command() {
        let mut hearing = waiting();
        hearing.hears(words("hey dry open", false), at(0));
        hearing.hears(words("Hey, try open it", false), at(300));
        assert_eq!(hearing.command(), "open it");
    }

    #[test]
    fn the_wake_word_alone_is_given_up_after_a_while() {
        let mut hearing = waiting();
        hearing.hears(words("hey dry", false), at(0));
        assert_eq!(hearing.tick(at(5_900)), []);
        assert_eq!(hearing.state(), State::Taking);
        assert_eq!(hearing.tick(at(6_000)), []);
        assert_eq!(hearing.state(), State::Waiting);
    }

    #[test]
    fn a_wake_word_in_two_phrases_is_found_within_ten_seconds_and_not_after() {
        let mut hearing = waiting();
        hearing.hears(words("so hey", true), at(0));
        hearing.hears(words("dry open it", false), at(9_000));
        assert_eq!(hearing.command(), "open it");
        let mut hearing = waiting();
        hearing.hears(words("so hey", true), at(0));
        hearing.hears(words("dry open it", false), at(10_100));
        assert_eq!(hearing.state(), State::Waiting);
        assert!(hearing.kept.is_empty(), "it is forgotten");
    }

    #[test]
    fn it_does_not_listen_while_the_app_speaks() {
        let mut hearing = waiting();
        hearing.speaks(true, at(0));
        assert_eq!(hearing.wants(), None);
        hearing.speaks(false, at(1_000));
        assert!(hearing.wants().is_some());
    }

    #[test]
    fn dictating_takes_the_place_of_waiting_and_gives_it_back() {
        let mut hearing = waiting();
        let waited = hearing.wants();
        hearing.press(at(0));
        assert_ne!(hearing.wants(), waited, "what was said before is not dictated");
        assert_eq!(hearing.hears(words("hey dry", true), at(100)), [Do::Put { words: "hey dry".into(), is_final: true }], "no wake word there");
        hearing.press(at(200));
        assert_eq!(hearing.hears(Heard::Ended(None), at(300)), [Do::Finished]);
        assert_eq!(hearing.state(), State::Waiting);
    }

    #[test]
    fn escape_drops_a_command_and_goes_on_waiting() {
        let mut hearing = waiting();
        assert!(!hearing.escape(at(0)), "the switch turns it off, not Escape");
        hearing.hears(words("hey dry close the window", false), at(100));
        assert!(hearing.escape(at(200)));
        assert_eq!(hearing.tick(at(5_000)), []);
        assert_eq!(hearing.state(), State::Waiting);
    }

    #[test]
    fn a_listener_that_fails_turns_everything_off_and_says_why() {
        let mut hearing = waiting();
        assert_eq!(hearing.hears(Heard::Ended(Some(Why::MicrophoneOff)), at(0)), [Do::Tell(Why::MicrophoneOff)]);
        assert_eq!((hearing.state(), hearing.is_always()), (State::Off, false));
        hearing.press(at(0));
        assert_eq!(hearing.hears(Heard::Ended(Some(Why::NotReached)), at(0)), [Do::Finished, Do::Tell(Why::NotReached)]);
    }

    #[test]
    fn a_wake_word_of_ones_own_counts_from_the_next_word_on() {
        let mut hearing = waiting();
        hearing.follow(&Settings { wake: "computer".into(), silence: at(500), ..Settings::default() });
        hearing.hears(words("Computer: go", false), at(0));
        assert_eq!(hearing.tick(at(500)), [Do::Command("go".into())]);
    }
}
