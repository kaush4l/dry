//! first.rs: what stands where the messages will be, while nothing was said or no model is connected:
//! one sentence on what this is, the card that connects a model (`connect.rs`), and three requests to
//! begin with. A press on one puts it in the box to type in; it is sent by the person.

use dry_core::ui::{Word, measure, word};
use gpui::prelude::FluentBuilder;
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, Window, div};
use gpui_component::v_flex;

use super::Page;
use super::ink::Ink;
use super::voice::HasBox as _;
use crate::elements::measured_px;
use crate::text::InStyle as _;

const EXAMPLES: [Word; 3] = [word::CONNECT_EXAMPLE_PROGRAM, word::CONNECT_EXAMPLE_ANSWER, word::CONNECT_EXAMPLE_PAGE];

impl Page {
    /// None once a model is connected and something was said.
    pub(super) fn first_screen(&self, nothing_said: bool, ink: &Ink, cx: &mut Context<Self>) -> Option<AnyElement> {
        let is_connected = self.settings.is_connected();
        if is_connected && !nothing_said {
            return None;
        }
        let example = |(at, example): (usize, Word)| {
            let words = ink.say.say(example);
            div()
                .id(("example", at))
                .px(ink.inset[1])
                .py(ink.inset[0])
                .rounded(ink.round)
                .border_1()
                .border_color(ink.line)
                .in_style(&ink.small)
                .cursor_pointer()
                .hover(|row| row.bg(ink.hover))
                .child(words)
                .on_click(cx.listener(move |page, _, window, cx| page.begin_with(words, window, cx)))
        };
        let examples: Vec<_> = EXAMPLES.into_iter().enumerate().map(example).collect();
        let screen = v_flex()
            .w_full()
            .max_w(measured_px(measure::CHAT_FORM, cx))
            .mx_auto()
            .flex_shrink_0()
            .gap(ink.gap[2])
            .when(nothing_said, |screen| screen.child(div().child(ink.say.say(if crate::host::CANNOT_USE_THIS_COMPUTER.is_some() { word::CONNECT_WHAT_DRY_IS_IN_A_SANDBOX } else { word::CONNECT_WHAT_DRY_IS }))))
            .when(!is_connected, |screen| screen.child(self.connect.clone()))
            .when(is_connected, |screen| screen.child(ink.note(ink.say.fill(word::CONNECT_CONNECTED, &[("model", &self.settings.model), ("server", &self.settings.base)])).text_color(ink.done)))
            .when(nothing_said, |screen| screen.child(v_flex().gap(ink.gap[1]).child(ink.hint(word::CONNECT_EXAMPLES)).children(examples)))
            .when(!is_connected, |screen| screen.child(ink.hint(word::CONNECT_WITHOUT)));
        Some(screen.into_any_element())
    }

    pub(super) fn begin_with(&mut self, words: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.put_in_box(words.to_string(), window, cx);
        self.said.update(cx, |said, cx| said.focus(window, cx));
        self.preview(cx);
    }
}
