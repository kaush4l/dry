//! voice_row.rs: what is drawn of hearing and speaking, at the chat's box: the buttons beside Send,
//! and over the box a line for each thing that goes on (`voice.rs` does it).

use dry_core::ui::{Icon, icon, measure, word};
use dry_core::voice::{Can, State};
use gpui::prelude::FluentBuilder;
use gpui::{AnyElement, Context, Div, Focusable as _, InteractiveElement, IntoElement, ParentElement, Role, SharedString, StatefulInteractiveElement as _, Styled, Window, div, relative};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Escape, Textarea, Undo};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::{Selectable as _, Sizable, h_flex, v_flex};

use super::ink::Ink;
use super::voice::HasBox;
use crate::elements::measured_px;
use crate::text::{InStyle as _, sign};

/// A bar of the waveform is never lower than this part of its height: silence is a line, not nothing.
const LEAST: f32 = 0.08;

/// What is drawn of a box, whatever page it is on.
pub(crate) trait DrawsBox: HasBox {
    /// The box to type in, and to dictate into. Escape ends what listens or speaks first, and undo
    /// takes a mending back first; with none of these, they are the box's own.
    fn text_box(&self, cx: &mut Context<Self>) -> Div {
        div()
            .w_full()
            .capture_action(cx.listener(|page, _: &Escape, window, cx| {
                if page.quiet(window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|page, _: &Undo, window, cx| {
                if page.take_back(window, cx) {
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            // (The frame round it is the composer's.)
            .child(Textarea::new(self.said()).appearance(false))
    }

    /// The box and what is done with it, in one frame: the words on top, and under them `at_left`,
    /// the voice's buttons and `sends`. The frame lights up while the box is typed in.
    fn composer(&self, at_left: AnyElement, sends: impl IntoElement, ink: &Ink, window: &Window, cx: &mut Context<Self>) -> Div {
        let is_typed_in = self.said().read(cx).focus_handle(cx).is_focused(window);
        let row = h_flex().w_full().min_w_0().gap(ink.gap[1]).pl(ink.inset[0]).child(div().flex_1().min_w_0().child(at_left)).child(self.voice_buttons(ink, cx)).child(sends);
        v_flex()
            .w_full()
            .min_w_0()
            .gap(ink.gap[1])
            .p(ink.inset[0])
            .rounded(ink.round)
            .border_1()
            .border_color(if is_typed_in { ink.alive.opacity(0.6) } else { ink.edge.opacity(0.5) })
            .bg(ink.quiet)
            .child(self.text_box(cx))
            .child(row)
    }

    /// Dictate, always listen, read aloud: each a switch, named for a screen reader, that says why
    /// when it cannot.
    fn voice_buttons(&self, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let (senses, say) = (&self.voice().senses, ink.say);
        let (is_dictating, is_always, is_aloud) = (senses.state() == State::Dictating, senses.is_always(), senses.is_aloud());
        let can_listen = !matches!(self.voice().can_listen, Can::NotHere(_));
        let can_always = !matches!(self.voice().can_always, Can::NotHere(_));
        let can_speak = !matches!(self.voice().can_speak, Can::NotHere(_));
        let about = |what: &str, can: &Can| match can {
            Can::Ready => what.to_string(),
            Can::WillAsk => format!("{what}. {}", say.say(word::VOICE_WILL_ASK)),
            Can::NotHere(why) => format!("{what}. {}", why.said(say)),
        };
        let dictates = match self.who_mends(say, cx).filter(|_| !is_dictating) {
            Some(who) => format!("{}. {}", say.say(word::VOICE_DICTATE), who.trim_end_matches('.')),
            None => say.say(if is_dictating { word::VOICE_STOP_DICTATING } else { word::VOICE_DICTATE }).to_string(),
        };
        let dictate = about(&dictates, &self.voice().can_listen);
        let always = about(&format!("{}. {}", say.say(word::VOICE_ALWAYS_LISTEN), say.fill(word::VOICE_ABOUT_ALWAYS_LISTEN, &[("wake", &senses.settings().wake)])), &self.voice().can_always);
        let aloud = about(say.say(word::VOICE_READ_ALOUD), &self.voice().can_speak);
        h_flex()
            .flex_none()
            .gap(ink.gap[0])
            .child(switch("dictate", if can_listen { icon::DICTATE } else { icon::CANNOT_DICTATE }, dictate, is_dictating).on_click(cx.listener(|page, _, window, cx| page.dictate(window, cx))))
            .child(switch("always-listen", if can_always { icon::LISTEN } else { icon::CANNOT_LISTEN }, always, is_always).on_click(cx.listener(move |page, _, window, cx| page.always_listen(!is_always, window, cx))))
            .child(switch("read-aloud", if can_speak { icon::READ_ALOUD } else { icon::CANNOT_READ_ALOUD }, aloud, is_aloud).on_click(cx.listener(move |page, _, window, cx| page.read_aloud(!is_aloud, window, cx))))
    }

    /// A line for each thing that goes on, and nothing while none does.
    fn voice_lines(&self, ink: &Ink, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let senses = &self.voice().senses;
        let mut lines = Vec::new();
        if let Some(why) = senses.why() {
            lines.push(div().id("voice-why").role(Role::Status).in_style(&ink.note).text_color(ink.warn).child(why.said(ink.say)).into_any_element());
        }
        if let Some(away) = senses.asks_to_send_sound() {
            lines.push(self.sends_away(away.asked(ink.say), ink, cx));
        }
        if senses.state() != State::Off {
            lines.push(self.listens(ink, cx));
        }
        if senses.is_speaking() {
            lines.push(self.speaks(ink, cx));
        }
        if senses.draft().is_some_and(|draft| draft.is_mended()) {
            let back = small("take-back", ink.say.say(word::VOICE_TAKE_BACK)).on_click(cx.listener(|page, _, window, cx| {
                page.take_back(window, cx);
                cx.notify();
            }));
            lines.push(line(ink).child(ink.hint(word::VOICE_MENDED)).child(back).into_any_element());
        }
        lines
    }

    /// The waveform, and what is awaited: the words of a dictation, the wake word, or a command.
    fn listens(&self, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let (senses, say) = (&self.voice().senses, ink.say);
        let command = senses.command();
        let told = match senses.state() {
            State::Waiting => say.fill(word::VOICE_WAITING, &[("wake", &senses.settings().wake)]),
            State::Taking if command.is_empty() => say.say(word::VOICE_TAKING).to_string(),
            State::Taking => say.fill(word::VOICE_COMMAND, &[("words", &command)]),
            _ => [Some(say.say(word::VOICE_LISTENING).to_string()), self.who_mends(say, cx)].into_iter().flatten().collect::<Vec<_>>().join(" "),
        };
        line(ink).when(senses.is_open(), |line| line.child(self.waveform(ink, cx))).child(div().id("voice-told").role(Role::Status).flex_1().min_w_0().child(ink.note(told))).into_any_element()
    }

    /// The last levels of the microphone, the newest at the right.
    fn waveform(&self, ink: &Ink, cx: &Context<Self>) -> AnyElement {
        let levels = self.voice().senses.levels();
        let none = std::iter::repeat_n(0., dry_core::voice::LEVELS - levels.len().min(dry_core::voice::LEVELS));
        let bar = |level: f32| div().flex_1().min_w_0().h(relative(level.clamp(LEAST, 1.))).rounded_full().bg(ink.alive);
        h_flex()
            .id("voice-level")
            .role(Role::Meter)
            .aria_label(ink.say.say(word::VOICE_LEVEL))
            .flex_none()
            .items_center()
            .w(measured_px(measure::CHAT_VOICE_WIDTH, cx))
            .h(measured_px(measure::CHAT_VOICE_HEIGHT, cx))
            .children(none.chain(levels.iter().copied()).map(bar))
            .into_any_element()
    }

    /// While it speaks: stop, and of slower, faster and another voice those that whoever speaks can do.
    fn speaks(&self, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let (chosen, say) = (self.voice().senses.settings(), ink.say);
        let picked = chosen.voice.clone();
        let (page, names) = (cx.entity().downgrade(), {
            let models = crate::models::current(cx);
            crate::voice::names_of(models.picked(dry_core::models::Role::Speak), &chosen.language, chosen.voice.as_deref().unwrap_or_default())
        });
        let has_speed = self.speed_after(-1., cx).or(self.speed_after(1., cx)).is_some();
        let has_voices = !names.is_empty();
        let voices = || Button::new("voice")
            .label(picked.clone().unwrap_or_else(|| say.say(word::VOICE_BY_LANGUAGE).to_string()))
            .accessibility_label(format!("{}: {}", say.say(word::VOICE_VOICE), picked.clone().unwrap_or_else(|| say.say(word::VOICE_BY_LANGUAGE).to_string())))
            .dropdown_caret(true)
            .xsmall()
            .ghost()
            .dropdown_menu(move |menu, _, _| {
                names.iter().fold(menu.scrollable(true), |menu, name| {
                    let (page, picks) = (page.clone(), name.clone());
                    menu.item(PopupMenuItem::new(name.clone()).checked(picked.as_ref() == Some(name)).on_click(move |_, _, cx| {
                        // The page is gone only when the window is.
                        let _ = page.update(cx, |page, cx| page.pick_voice(picks.clone(), cx));
                    }))
                })
            });
        line(ink)
            .child(small("stop-reading", say.say(word::VOICE_STOP_READING)).on_click(cx.listener(|page, _, window, cx| page.stop_reading(window, cx))))
            .when(has_speed, |line| {
                let slower = small("slower", say.say(word::VOICE_SLOWER)).on_click(cx.listener(|page, _, _, cx| page.change_speed(-1., cx)));
                let faster = small("faster", say.say(word::VOICE_FASTER)).on_click(cx.listener(|page, _, _, cx| page.change_speed(1., cx)));
                line.child(slower).child(ink.note(say.fill(word::VOICE_SPEED, &[("speed", &chosen.speed.to_string())]))).child(faster)
            })
            .children(has_voices.then(voices))
            .into_any_element()
    }

    /// The sound would leave the device: the person says whether it may, once.
    fn sends_away(&self, asked: String, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let yes = small("listen-anyway", ink.say.say(word::VOICE_LISTEN_ANYWAY)).primary().on_click(cx.listener(|page, _, window, cx| page.send_sound(true, window, cx)));
        let no = small("not-now", ink.say.say(word::VOICE_NOT_NOW)).on_click(cx.listener(|page, _, window, cx| page.send_sound(false, window, cx)));
        line(ink).child(div().id("voice-sends-away").role(Role::Alert).w_full().in_style(&ink.small).child(asked)).child(yes).child(no).into_any_element()
    }
}

impl<P: HasBox> DrawsBox for P {}

fn line(ink: &Ink) -> Div {
    h_flex().w_full().flex_wrap().gap(ink.gap[1])
}

fn small(id: &'static str, label: &str) -> Button {
    Button::new(id).label(SharedString::from(label.to_string())).xsmall()
}

/// The round button that sends what is in the box: an arrow, with its word for a screen reader and
/// for a pointer that rests on it.
pub(crate) fn sends(id: &'static str, label: &str) -> Button {
    let label = SharedString::from(label.to_string());
    Button::new(id).icon(sign(icon::SEND)).primary().rounded(gpui::px(999.)).accessibility_label(label.clone()).tooltip(label)
}

/// A button that is a picture alone: what it does is its name, and shown when the pointer rests on it.
fn switch(id: &'static str, icon: Icon, name: String, is_on: bool) -> Button {
    let button = Button::new(id).icon(sign(icon)).small().accessibility_label(name.clone()).tooltip(name).toggled(is_on);
    if is_on { button.ghost().selected(true) } else { button.ghost() }
}
