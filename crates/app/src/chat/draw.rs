//! draw.rs: the chat page's two screens: the chat (its messages, the box to type in, and what
//! stands beside them), and the settings of what every agent asks.

use std::rc::Rc;

use chat::{RequestState, View};
use dry_core::ui::{Word, measure, word};
use engine::Role;
use gpui::prelude::FluentBuilder;
use gpui::{AnyElement, App, Context, Div, Entity, FontWeight, InteractiveElement, IntoElement, ObjectFit, ParentElement, Pixels, Render, SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, canvas, div, img, relative};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::Input;
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::{Disableable, Sizable, h_flex, v_flex};
use serde_json::Value;

use super::ink::Ink;
use super::{CHAT_PAGE, Page, Part, Tab, steps};
use crate::desk::Question;
use crate::elements::measured_px;
use crate::genui;

/// How much of the talk's width a message takes at most: the rest says whose it is.
const MESSAGE: f32 = 0.85;

/// As many agents as stand side by side in the strip, each a press away; more go in a list.
const SIDE_BY_SIDE: usize = 4;

const PARTS: [(Part, Word); 5] = [
    (Part::Prompt, word::CHAT_TAB_PROMPT),
    (Part::Template, word::CHAT_TAB_TEMPLATE),
    (Part::System, word::CHAT_TAB_SYSTEM),
    (Part::Inference, word::CHAT_TAB_INFERENCE),
    (Part::Tools, word::CHAT_TAB_TOOLS),
];

/// What fits side by side on the page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Room {
    /// One thing at a time.
    One,
    /// The messages, and one thing beside them.
    Two,
    /// The files, a file or the preview over the terminal, and the messages.
    Project,
}

impl Room {
    fn of(width: Pixels, cx: &App) -> Room {
        if width < measured_px(measure::CHAT_TALK, cx) + measured_px(measure::CHAT_INSPECT, cx) {
            Room::One
        } else if width < measured_px(measure::CHAT_PROJECT, cx) {
            Room::Two
        } else {
            Room::Project
        }
    }
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.project_mut().is_some_and(|project| std::mem::take(&mut project.is_stale)) {
            self.refresh(window, cx);
        }
        crate::host::warn_before_leaving(self.running.is_some() || self.has_unsaved());
        let ink = Ink::of(cx);
        let header = self.header(&ink, cx);
        let body = match self.in_settings {
            true => self.settings_screen(&ink, cx).into_any_element(),
            false => self.chat_screen(&ink, window, cx).into_any_element(),
        };
        // How wide it is drawn decides what fits side by side; a change is drawn at once.
        let page: Entity<Page> = cx.entity();
        let width = canvas(
            move |bounds, _, cx| {
                let room = Room::of(bounds.size.width, cx);
                page.update(cx, |page, cx| {
                    if std::mem::replace(&mut page.room, room) != room {
                        cx.notify();
                    }
                })
            },
            |_, _, _, _| {},
        );
        v_flex().relative().flex_1().min_h_0().w_full().bg(ink.back).text_color(ink.ink).child(width.absolute().inset_0()).child(header).child(v_flex().flex_1().min_h_0().child(body))
    }
}

impl Page {
    /// The strip on top: which agent, and what can be done with its chat.
    fn header(&self, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let place = if cfg!(target_family = "wasm") { word::CHAT_IN_BROWSER } else { word::CHAT_HERE };
        let settings = Button::new("chat-settings").label(ink.say.say(if self.in_settings { word::CHAT_BACK } else { word::CHAT_MODEL_AND_SERVER })).small().ghost().on_click(cx.listener(|page, _, _, cx| {
            page.in_settings = !page.in_settings;
            page.problem = None;
            let is_whole = page.in_settings;
            page.connect.update(cx, |connect, cx| {
                connect.is_whole = is_whole;
                if is_whole {
                    connect.opened(cx);
                }
                cx.notify();
            });
            if !page.in_settings {
                page.preview(cx);
            }
            cx.notify();
        }));
        let clear = Button::new("chat-clear").label(ink.say.say(word::CHAT_CLEAR)).small().ghost().disabled(self.is_needed_here() || self.has_nothing_to_clear()).on_click(cx.listener(|page, _, _, cx| page.clear(cx)));
        h_flex()
            .flex_none()
            .flex_wrap()
            .gap(ink.gap[1])
            .px(ink.inset[2])
            .py(ink.inset[0])
            .border_b_1()
            .border_color(ink.line)
            .bg(ink.panel)
            .when(self.room != Room::One, |row| row.child(div().font_weight(FontWeight::BOLD).child(ink.say.say(word::CHAT_TITLE))))
            .when(!self.in_settings, |row| row.child(self.agents_strip(ink, cx)))
            .child(div().flex_1())
            .when(self.room != Room::One, |row| row.child(ink.pill(ink.say.say(place))))
            .when(!self.in_settings, |row| row.child(clear))
            .child(settings)
    }

    /// Nothing was said, or it is not read yet. One that could not be read can be cleared: that may be
    /// the only way to go on with it.
    pub(super) fn has_nothing_to_clear(&self) -> bool {
        self.view.as_ref().map_or(self.problem.is_none(), |view| view.history.is_empty())
    }

    /// The agents to talk with, the open one marked; one that works says so with a dot.
    fn agents_strip(&self, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let works = |name: &str| self.running.as_ref().is_some_and(|running| running.agent == name);
        let label = |name: &str| if works(name) { format!("{name} •") } else { name.to_string() };
        if self.agents.len() <= SIDE_BY_SIDE {
            let one = |name: &String| {
                let opens = name.clone();
                let button = Button::new(SharedString::from(format!("agent-{name}"))).label(label(name)).small().on_click(cx.listener(move |page, _, window, cx| page.open_chat(opens.clone(), window, cx)));
                if *name == self.open { button.primary() } else { button.ghost() }
            };
            return h_flex().flex_wrap().gap(ink.gap[0]).children(self.agents.iter().map(one)).into_any_element();
        }
        let (page, names, open) = (cx.entity().downgrade(), self.agents.clone(), self.open.clone());
        Button::new("agents")
            .label(label(&self.open))
            .dropdown_caret(true)
            .small()
            .dropdown_menu(move |menu, _, _| {
                names.iter().fold(menu, |menu, name| {
                    let (page, opens) = (page.clone(), name.clone());
                    menu.item(PopupMenuItem::new(name.clone()).checked(*name == open).on_click(move |_, window, cx| {
                        // The page is gone only when the window is.
                        let _ = page.update(cx, |page, cx| page.open_chat(opens.clone(), window, cx));
                    }))
                })
            })
            .into_any_element()
    }

    fn settings_screen(&self, ink: &Ink, cx: &mut Context<Self>) -> impl IntoElement {
        div().id("settings").flex_1().min_h_0().w_full().overflow_y_scroll().child(
            v_flex()
                .w_full()
                .max_w(measured_px(measure::CHAT_FORM, cx))
                .mx_auto()
                .p(ink.inset[2])
                .gap(ink.gap[2])
                .when_some(self.problem.clone(), |column, problem| column.child(div().text_color(ink.warn).child(problem)))
                .child(self.connect.clone()),
        )
    }

    fn chat_screen(&mut self, ink: &Ink, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(view) = self.view.clone() else {
            let words = match &self.problem {
                Some(problem) => ink.note(problem.clone()).text_color(ink.warn),
                None => ink.note(ink.say.fill(word::CHAT_READING, &[("name", &self.open)])),
            };
            return div().p(ink.inset[2]).child(words).into_any_element();
        };
        if self.room == Room::Project && self.project().is_some() {
            return self.project_screen(&view, ink, window, cx);
        }
        let tab = self.shown_tab(&view);
        if self.room == Room::One {
            let pane = match tab {
                Tab::Chat => self.talk(&view, ink, window, cx).w_full().into_any_element(),
                tab => self.pane(tab, &view, ink, window, cx),
            };
            return v_flex().flex_1().min_h_0().w_full().child(self.tabs(tab, &view, ink, cx)).child(pane).into_any_element();
        }
        let talk = self.talk(&view, ink, window, cx);
        let beside = v_flex().flex_1().min_w_0().min_h_0().overflow_hidden().border_l_1().border_color(ink.line).child(self.tabs(tab, &view, ink, cx)).child(self.pane(tab, &view, ink, window, cx));
        h_flex().items_stretch().flex_1().min_h_0().w_full().child(talk).child(beside).into_any_element()
    }

    /// The messages, what the person is asked, and the box to type in.
    pub(super) fn talk(&mut self, view: &View, ink: &Ink, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut messages: Vec<AnyElement> = Vec::new();
        for (at, message) in view.history.iter().enumerate() {
            let drawn = self.replies.get(at).cloned().flatten().map(|reply| self.drawn(at, &reply, window, cx));
            messages.push(match (message.role, &message.reply) {
                (Role::Person, _) | (Role::Model, Some(_)) => said(message, drawn, ink),
                _ => steps::drawn(at, message, self.unfolded.contains(&at), ink, cx),
            });
            for name in self.live.shown_at(at) {
                messages.push(match self.pinned.as_ref() == Some(&name) {
                    true => ink.note(ink.say.fill(word::CHAT_PINNED, &[("name", &name)])).into_any_element(),
                    false => self.piece(&name, ink, window, cx),
                });
            }
        }
        let pinned = self.pinned.clone().filter(|name| self.live.has(name)).map(|name| {
            let most = measured_px(measure::CHAT_PINNED, cx);
            let piece = self.piece(&name, ink, window, cx);
            div().id("pinned").flex_none().max_h(most).overflow_y_scroll().p(ink.inset[1]).border_b_1().border_color(ink.line).child(piece)
        });
        let tall = measured_px(measure::CHAT_PICTURE_HEIGHT, cx);
        // Before the reply that says what is in them.
        let is_busy = self.is_busy_here();
        let told = !is_busy && view.history.last().is_some_and(|message| message.reply.is_some());
        let place = messages.len() - usize::from(told);
        messages.extend(self.first_screen(view.history.is_empty(), ink, cx));
        messages.splice(place..place, self.pictures.iter().map(|picture| img(picture.clone()).flex_shrink_0().max_w(relative(MESSAGE)).max_h(tall).object_fit(ObjectFit::Contain).rounded(ink.round).into_any_element()));
        if is_busy && self.asking.is_none() {
            messages.push(ink.hint(word::CHAT_THINKING).italic().into_any_element());
        }
        // One that ended since the page opened is told by the box, until the page is opened anew.
        if let Some(words) = ended(view, ink).filter(|_| !is_busy && !self.stopped.contains_key(&self.open)) {
            messages.push(ink.note(words).text_color(ink.warn).into_any_element());
        }
        if let Some(sent) = &self.last {
            let prompts = sent.steps.iter().filter(|(what, _)| what == "prompt").count();
            messages.push(ink.note(ink.say.fill(word::CHAT_PROMPTS_SENT, &[("count", &prompts.to_string())])).into_any_element());
        }
        let question = self.asking.as_ref().map(|(question, _)| question.clone()).map(|question| self.question(&question, ink, cx));
        let others = self.running.as_ref().filter(|_| !is_busy).map(|running| ink.note(ink.say.fill(word::CHAT_OTHERS_TURN, &[("name", &running.agent)])));
        let waking = self.is_waking_here().then(|| ink.hint(word::CHAT_GETTING_READY));
        let length = ink.note(ink.say.fill(word::CHAT_PROMPT_LENGTH, &[("length", &view.length)]));
        let foot = v_flex()
            .flex_none()
            .p(ink.inset[1])
            .gap(ink.gap[1])
            .border_t_1()
            .border_color(ink.line)
            .bg(ink.panel)
            .when_some(self.problem.clone(), |column, problem| column.child(div().text_xs().text_color(ink.warn).child(problem)))
            .children(self.offered(ink, cx))
            .child(Input::new(&self.said))
            .child(h_flex().gap(ink.gap[1]).justify_between().child(div().flex_1().min_w_0().child(others.or(waking).unwrap_or(length))).child(self.send_or_stop(ink, cx)));
        v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .children(pinned)
            .child(v_flex().id("messages").track_scroll(&self.messages).flex_1().min_h_0().overflow_y_scroll().p(ink.inset[2]).gap(ink.gap[1]).children(messages))
            .children(question)
            .child(foot)
    }

    /// Send; while the agent shown works, Stop in its place.
    fn send_or_stop(&self, ink: &Ink, cx: &mut Context<Self>) -> Button {
        let Some(running) = self.running.as_ref().filter(|_| self.is_busy_here()) else {
            let send = Button::new("send").label(ink.say.say(word::CHAT_SEND)).primary();
            return send.disabled(self.running.is_some()).on_click(cx.listener(|page, _, window, cx| page.send(window, cx)));
        };
        let is_stopping = running.stop.is_set();
        let stop = Button::new("stop").label(ink.say.say(if is_stopping { word::CHAT_STOPPING } else { word::CHAT_STOP }));
        stop.disabled(is_stopping).on_click(cx.listener(|page, _, _, cx| page.stop(cx)))
    }

    /// A reply that shows elements. What a button in it says is said to the agent.
    fn drawn(&mut self, at: usize, reply: &genui::Reply, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        genui::draw(&format!("{CHAT_PAGE}/{at}"), reply, &mut self.set, on_say(cx), window, cx)
    }

    /// A piece of UI that stays: its name, a pin, and its elements as they are now.
    fn piece(&mut self, name: &str, ink: &Ink, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let is_pinned = self.pinned.as_deref() == Some(name);
        let to_pin = (!is_pinned).then(|| name.to_string());
        let pin = Button::new(SharedString::from(format!("pin-{name}"))).label(ink.say.say(if is_pinned { word::CHAT_UNPIN } else { word::CHAT_PIN })).xsmall().ghost().on_click(cx.listener(move |page, _, _, cx| {
            page.pinned = to_pin.clone();
            cx.notify();
        }));
        let head = h_flex().w_full().justify_between().gap(ink.gap[1]).child(ink.heading(name.to_string()).flex_1().min_w_0().truncate()).child(pin);
        let elements = self.live.draw(name, &mut self.set, on_say(cx), window, cx);
        v_flex().flex_shrink_0().w_full().min_w_0().px(ink.inset[1]).py(ink.inset[0]).gap(ink.gap[1]).rounded(ink.round).border_1().border_color(ink.line).bg(ink.surface).child(head).children(elements).into_any_element()
    }

    /// What the model wants to do, and the two answers.
    fn question(&self, question: &Question, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let answers = h_flex()
            .gap(ink.gap[1])
            .child(Button::new("allow").label(ink.say.say(word::CHAT_ALLOW)).primary().on_click(cx.listener(|page, _, _, cx| page.answer(true, cx))))
            .child(Button::new("refuse").label(ink.say.say(word::CHAT_REFUSE)).on_click(cx.listener(|page, _, _, cx| page.answer(false, cx))));
        let shown = v_flex().id("asked").max_h(measured_px(measure::CHAT_PICTURE_HEIGHT, cx) / 2.).overflow_y_scroll().children(told(&question.shown).into_iter().map(|line| ink.code(line)));
        v_flex()
            .flex_none()
            .p(ink.inset[1])
            .gap(ink.gap[1])
            .border_t_1()
            .border_color(ink.accent)
            .child(ink.say.fill(word::CHAT_ASKS, &[("tool", &question.tool)]))
            .child(shown)
            .child(answers)
    }

    /// Everything the model would be sent now, a tab for each part of it.
    pub(super) fn sent(&self, view: &View, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let parts = PARTS.map(|(part, label)| {
            let label = ink.say.say(label);
            let button = Button::new(SharedString::from(format!("part-{label}"))).label(label).xsmall().on_click(cx.listener(move |page, _, _, cx| {
                page.part = part;
                cx.notify();
            }));
            if self.part == part { button.primary() } else { button.ghost() }
        });
        let mut pane: Vec<AnyElement> = vec![h_flex().flex_none().flex_wrap().gap(ink.gap[0]).pb(ink.inset[0]).children(parts).into_any_element()];
        match self.part {
            Part::Prompt => {
                pane.push(ink.note(ink.say.fill(word::CHAT_ABOUT_PROMPT, &[("length", &view.length)])).into_any_element());
                pane.extend(ink.prompt_lines(&view.rendered));
            }
            Part::Template => {
                pane.push(ink.hint(word::CHAT_ABOUT_TEMPLATE).into_any_element());
                pane.extend(ink.prompt_lines(&view.template));
            }
            Part::System => {
                pane.push(ink.note(ink.say.fill(word::CHAT_ABOUT_SYSTEM, &[("name", &self.open)])).into_any_element());
                pane.extend(ink.prompt_lines(&view.instructions));
                pane.push(ink.note(ink.say.fill(word::CHAT_ABOUT_RESPONSE, &[("name", &view.response), ("format", &view.format)])).into_any_element());
                pane.push(ink.table(view.keys.clone()));
            }
            Part::Inference => {
                let mut rows = view.inference.clone();
                rows.push((ink.say.say(word::CHAT_MEASURED).into(), view.length.clone()));
                pane.push(ink.hint(word::CHAT_ABOUT_INFERENCE).into_any_element());
                pane.push(ink.table(rows));
            }
            Part::Tools => {
                pane.push(ink.hint(word::CHAT_ABOUT_TOOLS).into_any_element());
                pane.extend(ink.prompt_lines(&view.tools_section));
                pane.push(ink.table(view.tools.clone()));
                let open = |open: bool| if open { format!(" {}", ink.say.say(word::CHAT_SKILL_OPEN)) } else { String::new() };
                let skills: Vec<(String, String)> = view.skills.iter().map(|(name, about, opened)| (name.clone(), format!("{about}{}", open(*opened)))).collect();
                pane.push(ink.hint(if skills.is_empty() { word::CHAT_NO_SKILLS } else { word::CHAT_ABOUT_SKILLS }).into_any_element());
                pane.push(ink.table(skills));
            }
        }
        v_flex().id("pane").flex_1().min_h_0().overflow_y_scroll().p(ink.inset[2]).gap(ink.gap[0]).children(pane).into_any_element()
    }
}

/// What a button in the chat says is said to the agent.
pub(super) fn on_say(cx: &mut Context<Page>) -> genui::OnSay {
    let page = cx.entity().downgrade();
    Rc::new(move |words, _, cx| {
        // The page is gone only when the window is.
        let _ = page.update(cx, |page, cx| page.say(words, cx));
    })
}

/// One message: the person's at the right, a model's reply as a card. `drawn`: the
/// reply's elements, when it shows any.
fn said(message: &chat::Shown, drawn: Option<AnyElement>, ink: &Ink) -> AnyElement {
    let bubble = || v_flex().max_w(relative(MESSAGE)).px(ink.inset[1]).py(ink.inset[0]).rounded(ink.round);
    match (message.role, &message.reply) {
        (Role::Person, _) => h_flex().flex_shrink_0().justify_end().child(bubble().bg(ink.accent).text_color(ink.on_accent).child(message.words.clone())).into_any_element(),
        (Role::Model, Some(reply)) => bubble()
            .flex_shrink_0()
            // Elements take the room there is; words only what they need.
            .when(drawn.is_some(), |card| card.w(relative(MESSAGE)))
            .gap(ink.gap[1])
            .border_1()
            .border_color(ink.line)
            .bg(ink.panel)
            .when_some(message.think.clone(), |card, think| card.child(div().text_xs().italic().text_color(ink.soft).child(think)))
            .child(drawn.unwrap_or_else(|| div().child(reply.clone()).into_any_element()))
            .into_any_element(),
        // Every other message is a step of its work (`steps.rs`).
        _ => ink.code(message.words.clone()).into_any_element(),
    }
}

/// What a question shows, a line each: `name: words`, and what is inside one set in under it.
fn told(shown: &Value) -> Vec<String> {
    let under = |name: String, value: &Value| match value {
        Value::Object(_) | Value::Array(_) => std::iter::once(format!("{name}:")).chain(told(value).into_iter().map(|line| format!("  {line}"))).collect(),
        Value::String(words) if words.contains('\n') => std::iter::once(format!("{name}:")).chain(words.lines().map(|line| format!("  {line}"))).collect(),
        Value::String(words) => vec![format!("{name}: {words}")],
        value => vec![format!("{name}: {value}")],
    };
    match shown {
        Value::Object(values) => values.iter().flat_map(|(name, value)| under(name.clone(), value)).collect::<Vec<String>>(),
        Value::Array(values) => values.iter().enumerate().flat_map(|(at, value)| match value {
            Value::String(words) => vec![words.clone()],
            value => under((at + 1).to_string(), value),
        }).collect(),
        value => vec![value.to_string()],
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_question_shows_every_word_it_holds_a_line_each() {
        let shown = json!({ "changes": [{ "file": "pages/notes", "new": true }], "with": { "text": "Notes.\n- label: One" } });
        assert_eq!(told(&shown), ["changes:", "  1:", "    file: pages/notes", "    new: true", "with:", "  text:", "    Notes.", "    - label: One"]);
    }
}

/// How the last request ended, when that was not with a reply.
pub(super) fn ended(view: &View, ink: &Ink) -> Option<SharedString> {
    match view.ended.as_ref()? {
        RequestState::Replied => None,
        RequestState::Stopped => Some(ink.say.say(word::CHAT_YOU_STOPPED).into()),
        RequestState::Unread(why) | RequestState::Failed(why) => Some(ink.say.fill(word::CHAT_ENGINE_STOPPED, &[("problem", why)]).into()),
    }
}
