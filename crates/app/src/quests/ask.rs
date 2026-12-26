//! ask.rs: the boxes on the super agent's page, the element `quest-box`. What is said in the one at the
//! top begins a mission. It is the chat's box (`chat/voice.rs`, `chat/voice_row.rs`), so it is dictated into,
//! listens for the wake word, and reads aloud what came of the last quest. The others are small, and each
//! is of one quest, or of one item: what is said there is said to that, or answers what it asked.
//!
//! The page keeps a box by its element's id, which has the quest and the item in it. So its words stay
//! where they are until they are sent, also when the quest ends meanwhile, and never go to another.

use chat::agents::FIRST;
use dry_core::ui::{Icon, Word, icon, word};
use gpui::prelude::FluentBuilder;
use gpui::{AnyElement, App, AppContext, Context, Div, Entity, Focusable as _, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, SharedString, Styled, Window, div, px};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{InputEvent, Textarea, TextareaState};
use gpui_component::{Sizable, h_flex, v_flex};
use serde_json::{Value, json};

use crate::chat::ink::{self, Ink};
use crate::chat::voice::{self, HasBox, Mender, Voice};
use crate::chat::voice_row::{self, DrawsBox as _};
use crate::components::Typed;
use crate::models::{CurrentModels, sources, think};
use crate::text::InStyle as _;
use crate::view::CurrentSource;

/// The page it is on.
pub const PAGE: &str = "super-agent";
/// How many lines the box has at most, before it scrolls.
const MOST_LINES: usize = 6;
/// Things to say, offered while the box is empty, each with its picture.
const TRIES: [(Icon, Word); 3] = [(icon::PAGE_OWN, word::QUESTS_TRY_EXPLAIN), (icon::PAGE_PERMISSIONS, word::QUESTS_TRY_TEST), (icon::PAGE_DASHBOARD, word::QUESTS_TRY_PAGE)];

/// Whom a box is for: nobody's is the one that gives a new quest.
#[derive(Default)]
pub struct To {
    pub hint: Option<SharedString>,
    pub quest: Option<dry_core::ui::Words>,
    pub item: Option<dry_core::ui::Words>,
    /// The question of that one which is answered here, by its number.
    pub question: Option<dry_core::ui::Words>,
    pub button: Option<SharedString>,
}

/// The box, kept by the page under its element's id.
pub fn draw(id: &str, to: To, kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    if to.quest.is_some() {
        let began = format!("{:?} {:?} {:?}", to.quest, to.item, to.question);
        let more: Entity<More> = kept.get_or_make_from(id, &began, || cx.new(|cx| More::new(window, cx)));
        // (Its words are those of the language now.)
        crate::chat::ink::hint!(more.read(cx).said.clone(), to.hint.clone().unwrap_or_default(), window, cx);
        more.update(cx, |more, _| more.to = to);
        return div().w_full().child(more).into_any_element();
    }
    if crate::follow::is_far(cx) {
        let ink = Ink::of(cx);
        return div().w_full().in_style(&ink.note).text_color(ink.soft).child(ink.say.say(word::QUESTS_FAR_BEGINS)).into_any_element();
    }
    let kept: Entity<Ask> = kept.get_or_make(id, || cx.new(|cx| Ask::new(window, cx)));
    div().w_full().child(kept).into_any_element()
}

/// Say it by the tool, and show what it changed.
fn give(tool: &'static str, with: Value, cx: &mut App) -> Result<(), String> {
    if let Some(done) = crate::follow::pressed_there(tool, &with, cx) {
        return done;
    }
    crate::with_store(cx, |store| crate::tools::call(store, tool, with.clone())).and_then(|said| said)?;
    // From a turn of its own: it draws this page too.
    cx.defer(move |cx| {
        if let Err(problem) = crate::show_change(&(tool.to_string(), with), cx) {
            crate::report(&format!("{tool}: {problem}"));
        }
    });
    Ok(())
}

/// The box of one quest, of one item of it, or of what it asked.
struct More {
    to: To,
    said: Entity<TextareaState>,
    problem: Option<String>,
}

impl More {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> More {
        let said = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, MOST_LINES).submit_on_enter(true));
        cx.subscribe_in(&said, window, |more: &mut More, _, event: &InputEvent, window, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { shift: false, .. } => more.send(window, cx),
            _ => {}
        })
        .detach();
        More { to: To::default(), said, problem: None }
    }

    /// Words stand in it that nobody has.
    fn is_unsent(&self, cx: &App) -> bool {
        !self.said.read(cx).value().trim().is_empty()
    }

    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let words = self.said.read(cx).value().trim().to_string();
        if words.is_empty() {
            return;
        }
        let quest = self.to.quest.as_deref().unwrap_or_default();
        let (tool, with) = match self.to.question.as_deref() {
            Some(question) => ("answer_mission", json!({ "mission": quest, "question": question, "answer": words })),
            None => ("say_to_mission", json!({ "mission": quest, "words": words, "agent": self.to.item.as_deref().unwrap_or_default() })),
        };
        self.problem = give(tool, with, cx).err();
        // (What was refused stays there to be said otherwise.)
        if self.problem.is_none() {
            self.said.update(cx, |said, cx| said.set_value("", window, cx));
        }
        cx.notify();
    }
}

impl Render for More {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ink = Ink::of(cx);
        // While words stand there that nobody has, the button is the one to press.
        let is_unsent = self.is_unsent(cx);
        let give = self.to.button.clone().map(|label| Button::new("give").label(label).small().when(is_unsent, |button| button.primary()).on_click(cx.listener(|more, _, window, cx| more.send(window, cx))));
        v_flex()
            .w_full()
            .gap(ink.gap[1])
            // The arrows move in its words, and no loop is gone to by them (`loops.rs`). Enter sent them, and is
            // no letter of them.
            .on_key_down(|key: &KeyDownEvent, _, cx| {
                if matches!(key.keystroke.key.as_str(), "left" | "right" | "up" | "down" | "enter") {
                    cx.stop_propagation();
                }
            })
            .when_some(self.problem.clone(), |column, problem| column.child(div().in_style(&ink.note).text_color(ink.warn).child(problem)))
            .child(h_flex().w_full().items_center().gap(ink.gap[1]).child(div().flex_1().min_w_0().child(Textarea::new(&self.said))).children(give))
    }
}

struct Ask {
    said: Entity<TextareaState>,
    voice: Voice,
    problem: Option<String>,
}

impl Ask {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Ask {
        let said = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, MOST_LINES).submit_on_enter(true));
        cx.subscribe_in(&said, window, |ask: &mut Ask, _, event: &InputEvent, window, cx| match event {
            InputEvent::Change => {
                let typed = ask.said.read(cx).value().to_string();
                ask.voice.senses.typed(&typed);
                cx.notify();
                super::writes(!typed.trim().is_empty(), cx);
            }
            // (With shift it is a line break.)
            InputEvent::PressEnter { shift: false, .. } => ask.send(window, cx),
            _ => {}
        })
        .detach();
        cx.observe_global_in::<CurrentSource>(window, |ask, window, cx| {
            if &*cx.global::<CurrentSource>().0.name != PAGE {
                ask.left(window, cx);
            }
        })
        .detach();
        cx.observe_global_in::<crate::voice::CurrentVoice>(window, |ask, window, cx| ask.follow_choices(window, cx)).detach();
        cx.observe_global::<crate::bridge::CurrentLook>(|_, cx| cx.notify()).detach();
        cx.on_release(|ask, cx| ask.voice.unmark(cx)).detach();
        let models = cx.try_global::<CurrentModels>().cloned().unwrap_or_default().0;
        let voice = Voice::new(sources::listener(models.clone()), sources::speaker(models), voice::chosen(cx), cx);
        Ask { said, voice, problem: None }
    }
}

impl Ask {
    /// A press on one puts its words in the box, to be changed or sent as they are.
    fn tries(&self, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let offered = TRIES.iter().enumerate().map(|(place, (picture, words))| {
            let words = ink.say.say(*words).to_string();
            let puts = words.clone();
            let button = Button::new(("try", place)).icon(crate::text::sign(*picture)).label(words).small().ghost().rounded(px(999.)).border_1().border_color(ink.line).bg(ink.quiet).text_color(ink.soft).on_click(cx.listener(move |ask, _, window, cx| {
                // As if typed: the caret is after the words, so the person goes on from there.
                ask.said.update(cx, |said, cx| said.insert(puts.clone(), window, cx));
                ask.said.read(cx).focus_handle(cx).focus(window, cx);
            }));
            div().debug_selector(move || format!("try-{place}")).child(button)
        });
        h_flex().w_full().flex_wrap().justify_center().gap(ink.gap[1]).pb(ink.gap[2]).children(offered)
    }
}

impl HasBox for Ask {
    const PAGE: &'static str = PAGE;

    fn voice(&self) -> &Voice {
        &self.voice
    }

    fn voice_mut(&mut self) -> &mut Voice {
        &mut self.voice
    }

    fn said(&self) -> &Entity<TextareaState> {
        &self.said
    }

    /// By the tool that begins a mission, as a press of any other button.
    fn say(&mut self, words: String, cx: &mut Context<Self>) -> bool {
        self.problem = give("begin_mission", json!({ "wants": words }), cx).err();
        cx.notify();
        self.problem.is_none()
    }

    fn mender(&self, cx: &App) -> Option<Mender> {
        let files = ink::files();
        let server = Some(think::in_force(cx)).filter(|app| app.is_connected())?.place().to_string();
        Some(Mender { files, agent: FIRST.to_string(), server })
    }

    fn is_busy(&self) -> bool {
        false
    }

    fn last_reply(&self) -> Option<String> {
        None
    }
}

impl Render for Ask {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.put_what_changed(window, cx);
        let ink = Ink::of(cx);
        crate::chat::ink::hint!(self.said, ink.say.say(word::QUESTS_SAY), window, cx);
        let is_empty = self.said.read(cx).value().is_empty();
        let is_first = super::NOTHING.load(std::sync::atomic::Ordering::Relaxed);
        let give = voice_row::sends("give", ink.say.say(word::QUESTS_GIVE)).on_click(cx.listener(|ask, _, window, cx| ask.send(window, cx)));
        v_flex()
            .w_full()
            .gap(ink.gap[1])
            .on_key_down(cx.listener(|ask, key: &KeyDownEvent, window, cx| {
                if key.keystroke.key == "escape" && ask.quiet(window, cx) {
                    cx.stop_propagation();
                }
            }))
            .when_some(self.problem.clone(), |column, problem| column.child(div().in_style(&ink.note).text_color(ink.warn).child(problem)))
            .children(self.voice_lines(&ink, cx))
            .child(self.composer(div().into_any_element(), give, &ink, window, cx))
            // (To send it is the yes to this, so it stands beside the button and not behind it.)
            .when(!is_empty || is_first, |column| column.child(div().in_style(&ink.note).child(ink.say.say(word::QUESTS_BEGIN_YES))))
            .when(is_empty && is_first, |column| column.child(self.tries(&ink, cx)))
    }
}
