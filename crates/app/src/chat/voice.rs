//! voice.rs: dictating into the chat's box, replies read aloud, and the wake word. What is decided is
//! the core's (`dry_core::voice::Senses`); here it is looked at ten times a second while it is at
//! work, its words are put in the box, and what the model has to do is asked.
//!
//! ```text
//!   a press ─► Senses ─► every TICK, step() ─► the draft ─► the box, its open words quieter
//!                                          ├─► Mend ─────► the chat's model ─► the draft
//!                                          └─► Command ──► say(), as if it was typed
//!   a reply ─► Senses.replied() ─► the device's voice
//! ```

use std::rc::Rc;

use dry_core::models::{Parameter, Role as Does, SYSTEM};
use dry_core::ui::Language;
use dry_core::voice::{Away, Can, Do, Listener, Senses, Settings as Chosen, Speaker, State, ToMend, mended, request as to_the_model};
use gpui::{EntityInputHandler as _, HighlightStyle};
use gpui_component::input::TextDecoration;
use serde_json::{Value, json};
use web_time::Instant;

use super::*;
use crate::voice::{CurrentVoice, Listening};

/// How often what listens or speaks is looked at.
const TICK: Duration = Duration::from_millis(100);

/// What the page keeps of it.
pub(crate) struct Voice {
    pub senses: Senses,
    pub can_listen: Can,
    /// The same for the wake word, which this device always hears itself.
    pub can_always: Can,
    pub can_speak: Can,
    /// What the time given to `senses` is counted from.
    began: Instant,
    /// It is being looked at.
    is_watched: bool,
    /// The model mends some words now.
    is_mending: bool,
    /// What the model made of some words, until it can be put in the box: not where no window is at
    /// hand, nor while the keyboard composes letters there.
    answer: Option<(ToMend, Option<String>)>,
    /// It began to speak where no window was at hand: the next drawing looks on.
    pub is_due: bool,
    /// The mark on every page says that it listens.
    is_marked: bool,
}

impl Voice {
    pub fn new(listener: Box<dyn Listener>, speaker: Box<dyn Speaker>, chosen: Chosen, cx: &App) -> Voice {
        let senses = Senses::new(listener, speaker, chosen);
        let (can_listen, can_always, can_speak) = (senses.can_listen(), senses.can_always(), senses.can_speak());
        Voice { senses, can_listen, can_always, can_speak, began: cx.background_executor().now(), is_watched: false, is_mending: false, answer: None, is_due: false, is_marked: false }
    }

    /// Whether each can be done now: the person may have allowed it since, or not.
    fn look(&mut self) {
        (self.can_listen, self.can_always, self.can_speak) = (self.senses.can_listen(), self.senses.can_always(), self.senses.can_speak());
    }

    /// It listens no more: no page says that it does.
    pub fn unmark(&mut self, cx: &mut App) {
        if std::mem::take(&mut self.is_marked) {
            cx.set_global(Listening(None, ""));
        }
    }

    pub fn now(&self, cx: &App) -> Duration {
        cx.background_executor().now().saturating_duration_since(self.began)
    }
}

/// As the preferences have it.
pub(crate) fn chosen(cx: &App) -> Chosen {
    cx.try_global::<CurrentVoice>().map(|current| current.0.clone()).unwrap_or_default()
}

/// The agent whose model mends the words, the files it is in, and the server that is asked.
pub(crate) struct Mender {
    pub files: Arc<dyn Store>,
    pub agent: String,
    pub server: String,
}

/// A page with a box that is typed and dictated into: the chat's, and the super agent's. What each is asked
/// for here, and what is done with it, is the same code for both.
pub(crate) trait HasBox: Sized + 'static {
    /// The page it is on.
    const PAGE: &'static str;

    fn voice(&self) -> &Voice;
    fn voice_mut(&mut self) -> &mut Voice;
    /// The box.
    fn said(&self) -> &Entity<TextareaState>;
    /// Take these words as the person's, as if they had typed and sent them. False when it cannot be now.
    fn say(&mut self, words: String, cx: &mut Context<Self>) -> bool;
    /// Whose model mends what was dictated; none while no model is connected.
    fn mender(&self, cx: &App) -> Option<Mender>;
    /// It is busy with what the person waits for, so no words are mended now.
    fn is_busy(&self) -> bool;
    /// What was answered last, to be read aloud.
    fn last_reply(&self) -> Option<String>;

    /// Put words in the box as if the person had typed them: the box itself tells nobody of these, and
    /// a dictation under way would write over them.
    fn put_in_box(&mut self, words: String, window: &mut Window, cx: &mut Context<Self>) {
        self.voice_mut().senses.typed(&words);
        self.said().clone().update(cx, |said, cx| said.set_value(words, window, cx));
    }

    /// Send what is in the box.
    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let said = self.said().read(cx).value().trim().to_string();
        if !said.is_empty() && self.say(said, cx) {
            self.said().clone().update(cx, |input, cx| input.set_value("", window, cx));
            let now = self.voice().now(cx);
            self.voice_mut().senses.sent(now);
        }
    }

    /// An answer came: it is read aloud where the person wants that.
    fn replied(&mut self, reply: &str, cx: &mut Context<Self>) {
        let now = self.voice().now(cx);
        self.voice_mut().senses.replied(reply, now);
        self.voice_mut().is_due = true;
    }

    // ── What the person does ─────────────────────────────────────────────

    /// The microphone button: begin to dictate, or end it.
    fn dictate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hush_the_other(window, cx);
        let (now, text) = (self.voice().now(cx), self.said().read(cx).value().to_string());
        self.voice_mut().senses.press(&text, now);
        self.voice_mut().look();
        // The words go where the person can change them at once.
        self.said().clone().update(cx, |said, cx| said.focus(window, cx));
        self.hear(window, cx);
    }

    fn always_listen(&mut self, is_on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if is_on {
            self.hush_the_other(window, cx);
        }
        let now = self.voice().now(cx);
        self.voice_mut().senses.always(is_on, now);
        self.voice_mut().look();
        self.hear(window, cx);
    }

    /// One box listens at a time: the box of another page that always listens stops.
    fn hush_the_other(&self, window: &mut Window, cx: &mut Context<Self>) {
        let other = cx.try_global::<Listening>().filter(|_| !self.voice().is_marked).and_then(|listening| listening.0.clone());
        if let Some(stop) = other {
            stop(window, cx);
        }
    }

    /// Escape: false when nothing of this was there to end.
    fn quiet(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let now = self.voice().now(cx);
        let ended = self.voice_mut().senses.escape(now);
        self.hear(window, cx);
        ended
    }

    /// Whether the sound may leave this device: a yes is kept, so it is asked once.
    fn send_sound(&mut self, yes: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (now, text) = (self.voice().now(cx), self.said().read(cx).value().to_string());
        match self.voice_mut().senses.send_sound(yes, &text, now) {
            // For the server they were told of, and no other its file may name by now.
            Some(Away::Server(address)) => keep(json!({ "may_send_sound": address }), cx),
            // Only this device's own listener is the browser's.
            Some(Away::Maker) => keep(json!({ "model": SYSTEM, "option": "away", "value": "on" }), cx),
            None => {}
        }
        self.hear(window, cx);
    }

    /// Undo a mending: false when there is none.
    fn take_back(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let is_back = self.voice_mut().senses.take_back();
        self.put_draft(window, cx);
        is_back
    }

    /// The speaker button: read replies aloud, the last one first; or stop.
    fn read_aloud(&mut self, is_on: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (now, last) = (self.voice().now(cx), self.last_reply());
        self.voice_mut().senses.aloud(is_on, last.as_deref(), now);
        self.hear(window, cx);
    }

    fn stop_reading(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.voice().now(cx);
        self.voice_mut().senses.stop_speaking(now);
        self.hear(window, cx);
    }

    /// How fast whoever speaks would be after so many steps, in the steps and bounds its file gives; none:
    /// its speed cannot be set, or is at its end.
    fn speed_after(&self, steps: f32, cx: &App) -> Option<f32> {
        let now = self.voice().senses.settings().speed;
        let next = speaker_lets_set("speed", cx)?.stepped(&now.to_string(), steps)?.parse().ok()?;
        (next != now).then_some(next)
    }

    /// Slower or faster by a step, from now on.
    fn change_speed(&mut self, steps: f32, cx: &mut Context<Self>) {
        let Some(speed) = self.speed_after(steps, cx) else { return };
        let chosen = self.voice().senses.settings().clone();
        self.voice_mut().senses.follow(Chosen { speed, ..chosen });
        keep(json!({ "speed": speed.to_string() }), cx);
        cx.notify();
    }

    fn pick_voice(&mut self, name: String, cx: &mut Context<Self>) {
        let chosen = self.voice().senses.settings().clone();
        self.voice_mut().senses.follow(Chosen { voice: Some(name.clone()), ..chosen });
        keep(json!({ "voice": name }), cx);
        cx.notify();
    }

    // ── What happens ─────────────────────────────────────────────────────

    /// The person chose otherwise, here or in the settings.
    fn follow_choices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.voice_mut().senses.follow(chosen(cx));
        self.voice_mut().look();
        self.hear(window, cx);
    }

    /// Another page is shown: nobody sees the box, so a dictation ends. What listens for the wake
    /// word goes on, with its mark on that page.
    fn left(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.voice().senses.state() == State::Dictating {
            self.quiet(window, cx);
        }
    }

    /// Look at what came, do what is due, and go on looking while there is anything to come.
    fn hear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_composing(window, cx) {
            self.take_answer(window, cx);
            let now = self.voice().now(cx);
            let due = self.voice_mut().senses.step(now);
            self.put_draft(window, cx);
            for one in due {
                match one {
                    Do::Mend | Do::Finished => self.mend(cx),
                    Do::Command(words) => self.command(words, window, cx),
                    // Done by `senses` itself.
                    Do::Put { .. } | Do::Tell(_) => {}
                }
            }
        }
        self.mark(cx);
        self.watch(window, cx);
        cx.notify();
    }

    /// Letters are being composed by the keyboard: they are not to be written over, so what comes
    /// meanwhile waits.
    fn is_composing(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.said().clone().update(cx, |said, cx| said.marked_text_range(window, cx).is_some())
    }

    fn watch(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.voice().is_watched || !self.voice().senses.is_at_work() {
            return;
        }
        self.voice_mut().is_watched = true;
        cx.spawn_in(window, async move |page, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let goes_on = page.update_in(cx, |page, window, cx| {
                    let is_at_work = page.voice().senses.is_at_work();
                    page.voice_mut().is_watched = is_at_work;
                    page.hear(window, cx);
                    page.voice_mut().is_watched
                });
                // An error: the window is closed, and the page with its microphone gone.
                if !goes_on.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }

    /// What was said to it after the wake word is sent as if it was typed. When it cannot be now, it
    /// is put in the box, so that it is not lost.
    fn command(&mut self, words: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.say(words.clone(), cx) {
            return;
        }
        let typed = self.said().read(cx).value().trim_end().to_string();
        let both = if typed.is_empty() { words } else { format!("{typed} {words}") };
        self.put_in_box(both, window, cx);
    }

    /// Put the draft in the box, and its unfinished words in a quieter colour. The person's caret
    /// stays at the word it is at; at the end it stays at the end.
    fn put_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((text, open)) = self.voice().senses.draft().map(|draft| (draft.text().to_string(), draft.open())) else { return };
        let moves = self.voice_mut().senses.take_moves();
        let soft = ink::Ink::of(cx).soft;
        self.said().clone().update(cx, |said, cx| {
            let (was, at) = (said.value().to_string(), said.selected_range());
            if was != text {
                said.set_value(text.clone(), window, cx);
                let kept = |place: usize| if place >= was.len() { text.len() } else { boundary(&text, moves.iter().fold(place, |place, one| one.of(place))) };
                said.set_selected_range(kept(at.start)..kept(at.end), cx);
            }
            let quiet = HighlightStyle { color: Some(soft), ..HighlightStyle::default() };
            said.set_decorations(if open.is_empty() { Vec::new() } else { vec![TextDecoration::new(open, quiet)] }, cx);
        });
    }

    /// What changed with no window at hand: what the model mended, and that it speaks.
    fn put_what_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.voice().answer.is_some() && !self.is_composing(window, cx) {
            self.take_answer(window, cx);
        }
        if std::mem::take(&mut self.voice_mut().is_due) {
            self.watch(window, cx);
        }
    }

    // ── Mending ──────────────────────────────────────────────────────────

    /// What the person is told before they dictate, and while they do: that the model is given their
    /// words before they send them, and at which server. None: it is not.
    fn who_mends(&self, say: &Language, cx: &App) -> Option<String> {
        let Mender { server, .. } = self.mender(cx).filter(|_| self.voice().senses.settings().mends)?;
        Some(say.fill(word::VOICE_WHO_MENDS, &[("server", &server)]))
    }

    /// Have the chat's model mend what was said and is not mended yet. Not while it answers: that is
    /// what the person waits for.
    fn mend(&mut self, cx: &mut Context<Self>) {
        let Some(Mender { files, agent, .. }) = self.mender(cx).filter(|_| !self.voice().is_mending && !self.is_busy()) else { return };
        let Some(asked) = self.voice().senses.to_mend() else { return };
        self.voice_mut().is_mending = true;
        let (choices, request) = (crate::models::think::choices(&files, cx), to_the_model(&asked.words));
        let job = move || async move { chat::inference_of(&files, &choices, &agent)?.ask(&request, None).await };
        work(cx, job, move |page, answer: Result<String, Error>, cx| page.mended(asked, answer, cx));
    }

    /// The model answered: the next drawing puts it in the box, or a later one.
    fn mended(&mut self, asked: ToMend, answer: Result<String, Error>, cx: &mut Context<Self>) {
        let words = answer.ok().and_then(|answer| mended(&answer, &asked.words));
        self.voice_mut().answer = Some((asked, words));
        cx.notify();
    }

    /// Put in the box what the model mended. Words it did not mend stay as they were said.
    fn take_answer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((asked, words)) = self.voice_mut().answer.take() else { return };
        self.voice_mut().senses.mended(&asked, words.as_deref());
        self.voice_mut().is_mending = false;
        self.put_draft(window, cx);
        // What is left: at the end of a dictation there is no other time.
        if !matches!(self.voice().senses.state(), State::Dictating | State::Finishing) {
            self.mend(cx);
        }
    }

    // ── The mark ─────────────────────────────────────────────────────────

    /// Say on every page whether it listens, with a way to stop it.
    fn mark(&mut self, cx: &mut Context<Self>) {
        if !self.voice().senses.is_always() {
            return self.voice_mut().unmark(cx);
        }
        if std::mem::replace(&mut self.voice_mut().is_marked, true) {
            return;
        }
        let page = cx.entity().downgrade();
        let stop: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |window, cx| {
            // The page is gone only when the window is.
            let _ = page.update(cx, |page, cx| page.always_listen(false, window, cx));
        });
        cx.set_global(Listening(Some(stop), Self::PAGE));
    }
}

/// What the file of whoever speaks says of this, when it lets the person set it.
fn speaker_lets_set(key: &str, cx: &App) -> Option<Parameter> {
    let models = crate::models::current(cx);
    models.picked(Does::Speak).parameters.iter().find(|one| one.key == key).cloned()
}

/// Keep what was chosen while it listens or speaks, from a turn of its own: that draws this page too.
fn keep<P: 'static>(with: Value, cx: &mut Context<P>) {
    cx.defer(move |cx| ink::keep("set_voice", with, cx));
}

/// The nearest place at or before this one that is not inside a letter.
fn boundary(text: &str, place: usize) -> usize {
    (0..=place.min(text.len())).rev().find(|at| text.is_char_boundary(*at)).unwrap_or(0)
}

#[cfg(all(test, not(target_family = "wasm")))]
#[path = "voice_tests.rs"]
mod tests;
