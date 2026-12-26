//! draw.rs: the chat page: its messages, the box to type in, and what stands beside them.

use std::rc::Rc;

use chat::{RequestState, View};
use dry_core::ui::{Language, Pane, Word, measure, pane, word};
use engine::{Holds, Role};
use engine::compact::Length;
use engine::inference::took::Took;
use gpui::prelude::FluentBuilder;
use gpui::{AnyElement, Context, Div, Entity, InteractiveElement, IntoElement, KeyDownEvent, ObjectFit, ParentElement, Pixels, Render, SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, div, img, px, relative};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::resizable::HandleEdge;
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::{Disableable, Selectable as _, Sizable, h_flex, v_flex};
use serde_json::Value;

use super::ink::{self, Ink};
use super::voice::HasBox as _;
use super::voice_row::{self, DrawsBox as _};
use super::{CHAT_PAGE, Page, Part, Tab, steps};
use crate::desk::{Question, turn};
use crate::elements::measured_px;
use crate::genui;
use crate::moments;
use crate::models::{chip, swap};
use crate::panes;
use crate::text::InStyle as _;

/// How much of the talk's width a message takes at most: the rest says whose it is.
const MESSAGE: f32 = 0.85;
/// The most letters of what a model writes now, the last of them.
const WORDS_NOW: usize = 160;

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
    /// By how small the panes may get (`ui/panes.md`), put away or not: so a pane that is folded or
    /// dragged never changes which screen this is.
    fn of(width: Pixels) -> Room {
        let fits = |panes: &[Pane]| panes::fits(width.into(), panes);
        if fits(&[pane::CHAT_TALK, pane::CHAT_FILES]) {
            Room::Project
        } else if fits(&[pane::CHAT_BESIDE]) {
            Room::Two
        } else {
            Room::One
        }
    }
}

/// How long the prompt is, in words: `about 2914 tokens of 65536`.
pub(super) fn length_of(length: Option<&Length>, say: &Language) -> String {
    let Some(length) = length else { return say.say(word::CHAT_LENGTH_UNKNOWN).into() };
    let tokens = say.fill(if length.is_counted { word::CHAT_LENGTH_COUNTED } else { word::CHAT_LENGTH_GUESSED }, &[("tokens", &length.tokens.to_string())]);
    length.window.map_or(tokens.clone(), |window| say.fill(word::CHAT_LENGTH_OF, &[("length", &tokens), ("window", &window.to_string())]))
}

/// What the prompt holds by the model's own choice, and how much of what it did: a line each.
fn held(holds: &Holds, say: &Language) -> Vec<String> {
    let actions = holds.room.filter(|_| holds.actions > 0).map(|room| {
        let [actions, room, most, left] = [holds.actions, room, holds.most, holds.left].map(|number| number.to_string());
        say.fill(word::CHAT_LAST_ACTIONS, &[("actions", &actions), ("room", &room), ("most", &most), ("left", &left)])
    });
    let goal = holds.goal.as_ref().map(|goal| say.fill(word::CHAT_GOAL, &[("goal", goal)]));
    let open = Some(holds.open()).filter(|open| !open.is_empty()).map(|open| say.fill(word::CHAT_OPEN, &[("open", &open)]));
    [goal, open, actions].into_iter().flatten().collect()
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.project_mut().is_some_and(|project| std::mem::take(&mut project.is_stale)) {
            self.refresh(window, cx);
        }
        self.put_what_changed(window, cx);
        crate::host::warn_before_leaving(self.running.is_some() || self.has_unsaved());
        let ink = Ink::of(cx);
        crate::chat::ink::hint!(self.said, ink.say.say(word::CHAT_SAY), window, cx);
        let header = self.header(&ink, cx);
        let body = self.chat_screen(&ink, window, cx);
        // How large it is drawn decides what fits side by side; a change is drawn at once.
        let page: Entity<Page> = cx.entity();
        let sees = panes::sees_size(move |size, cx| {
            page.update(cx, |page, _| {
                page.room = Room::of(size.width);
                std::mem::replace(&mut page.size, size) != size
            })
        });
        v_flex().flex_1().min_h_0().w_full().text_color(ink.ink).child(header).child(v_flex().relative().flex_1().min_h_0().child(sees).child(body))
    }
}

impl Page {
    /// The strip on top: which agent, and what can be done with its chat.
    fn header(&self, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let place = if cfg!(target_family = "wasm") { word::CHAT_IN_BROWSER } else { word::CHAT_HERE };
        let clear = Button::new("chat-clear").label(ink.say.say(word::CHAT_CLEAR)).small().ghost().disabled(self.is_needed_here() || self.has_nothing_to_clear()).on_click(cx.listener(|page, _, _, cx| page.clear(cx)));
        h_flex()
            .flex_none()
            .flex_wrap()
            .gap(ink.gap[1])
            .px(ink.inset[2])
            .py(ink.inset[0])
            .border_b_1()
            .border_color(ink.line)
            .when(self.room != Room::One, |row| row.child(div().in_style(&ink.heading).child(ink.say.say(word::CHAT_TITLE))))
            .when(self.has_strip, |row| row.child(self.agents_strip(ink, cx)))
            .child(div().flex_1())
            .when(self.room != Room::One, |row| row.child(ink.pill(ink.say.say(place))))
            .child(clear)
            .child(chip::of(Some(&self.open), ink, cx))
    }

    /// Have what the model is sent with the messages, seen at once; or no more.
    pub(super) fn show_prompt(&mut self, shows: bool, cx: &mut Context<Self>) {
        self.shows_prompt = shows;
        if shows {
            self.tab = Tab::Prompt;
        }
        self.preview(cx);
        cx.notify();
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
                if *name == self.open { button.ghost().selected(true) } else { button.ghost() }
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
        // One thing alone needs no tabs, and nothing beside the messages leaves them the room.
        let is_alone = self.tabs_there(&view).iter().all(|(tab, _)| *tab == Tab::Chat);
        if is_alone {
            return self.talk(&view, ink, window, cx).w_full().into_any_element();
        }
        if self.room == Room::One {
            let pane = match tab {
                Tab::Chat => self.talk(&view, ink, window, cx).w_full().into_any_element(),
                tab => self.pane(tab, &view, ink, window, cx),
            };
            return v_flex().flex_1().min_h_0().w_full().child(self.tabs(tab, &view, ink, cx)).child(pane).into_any_element();
        }
        let talk = self.talk(&view, ink, window, cx);
        let beside = v_flex().min_w_0().min_h_0().border_l_1().border_color(ink.line).child(self.tabs(tab, &view, ink, cx)).child(self.pane(tab, &view, ink, window, cx));
        let beside = match panes::fit(self.size.width.into(), &[pane::CHAT_BESIDE], cx) {
            Some(fitted) => panes::with_handle(fitted[0], HandleEdge::Leading, beside.flex_none().w(px(fitted[0].size)), window, cx),
            None => beside.flex_1(),
        };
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
            let piece = self.piece(&name, ink, window, cx);
            let piece = div().id("pinned").flex_1().min_h_0().overflow_y_scroll().p(ink.inset[1]).child(piece);
            let place = v_flex().flex_none().border_b_1().border_color(ink.line).child(piece);
            match panes::fit(self.size.height.into(), &[pane::CHAT_PINNED], cx) {
                // As high as it is, at most as high as it opens, until the person says how high.
                Some(fitted) => {
                    let high = px(fitted[0].size);
                    let place = if panes::own_size(pane::CHAT_PINNED.name, cx).is_some() { place.h(high) } else { place.max_h(high) };
                    panes::with_handle(fitted[0], HandleEdge::Trailing, place, window, cx)
                }
                None => place.max_h(px(pane::CHAT_PINNED.min)),
            }
        });
        let tall = measured_px(measure::CHAT_PICTURE_HEIGHT, cx);
        // Before the reply that says what is in them.
        let is_busy = self.is_busy_here();
        let told = !is_busy && view.history.last().is_some_and(|message| message.reply.is_some());
        let place = messages.len() - usize::from(told);
        messages.extend(self.first_screen(view.history.is_empty(), ink, cx));
        messages.splice(place..place, self.pictures.iter().map(|picture| img(picture.clone()).flex_shrink_0().max_w(relative(MESSAGE)).max_h(tall).object_fit(ObjectFit::Contain).rounded(ink.round).into_any_element()));
        if let Some(running) = self.running.as_ref().filter(|_| is_busy && self.asking.is_none()) {
            messages.push(match turn::chat_waits(running.number, ink.say) {
                Some(waits) => ink.note(waits).into_any_element(),
                None => self.at_the_moment(running.number, ink),
            });
        }
        // One that ended since the page opened is told by the box, until the page is opened anew.
        if let Some(words) = ended(view, ink).filter(|_| !is_busy && !self.stopped.contains_key(&self.open)) {
            messages.push(ink.note(words).text_color(ink.warn).into_any_element());
            if let Some(RequestState::Unread(why)) = &view.ended {
                messages.push(self.why(why, ink, cx));
            }
        }
        if let Some(sent) = &self.last {
            let prompts = sent.steps.iter().filter(|(what, _)| what == "prompt").count();
            let sent = ink.say.fill(word::CHAT_PROMPTS_SENT, &[("count", &prompts.to_string())]);
            let took = self.took().last().map(|took| crate::took::line(took, ink.say)).filter(|took| !took.is_empty());
            messages.push(ink.note(Some(sent).into_iter().chain(took).collect::<Vec<_>>().join(" · ")).into_any_element());
        }
        let question = self.asking.as_ref().map(|asking| self.question(asking.number, &asking.question, ink, cx));
        let others = self.running.as_ref().filter(|_| !is_busy).map(|running| ink.note(ink.say.fill(word::CHAT_OTHERS_TURN, &[("name", &running.agent)])));
        let waking = self.is_waking_here().then(|| ink.hint(word::CHAT_GETTING_READY));
        // Until there is a model the length is of no use.
        let shows = !self.shows_prompt;
        let length = match (shows, self.settings.is_connected()) {
            (false, _) => Some(ink.say.say(word::CHAT_HIDE_PROMPT).to_string()),
            (true, false) => None,
            (true, true) => Some(ink.say.fill(word::CHAT_PROMPT_LENGTH, &[("length", &length_of(view.length.as_ref(), ink.say))])),
        };
        let length = h_flex().children(length.map(|length| Button::new("show-prompt").debug_selector(|| "show-prompt".into()).link().small().max_w_full().label(length).on_click(cx.listener(move |page, _, _, cx| page.show_prompt(shows, cx)))));
        let why = self.stopped.get(&self.open).and_then(|stopped| stopped.why.clone()).filter(|_| self.problem.is_some());
        let foot = v_flex()
            .flex_none()
            .p(ink.inset[1])
            .gap(ink.gap[1])
            .when_some(self.problem.clone(), |column, problem| column.child(div().in_style(&ink.note).text_color(ink.warn).child(problem)))
            .children(why.map(|why| self.why(&why, ink, cx)))
            .children(view.refused.as_ref().map(|problem| ink.note(ink.say.fill(word::CHAT_FILE_REFUSED, &[("problem", &problem.to_string())])).text_color(ink.warn)))
            // (An agent set to a model of its own is asked by no other.)
            .children((self.settings.is_connected() && chip::pin_of(&self.open).is_none()).then(|| swap::told(ink, cx)).flatten())
            .children(self.offered(ink, cx))
            .children(self.voice_lines(ink, cx))
            .child(self.composer(others.or(waking).unwrap_or(length).into_any_element(), self.send_or_stop(ink, cx), ink, window, cx));
        v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            // From a button here; in the box it is an action of the box's own (`text_box`).
            .on_key_down(cx.listener(|page, key: &KeyDownEvent, window, cx| {
                if key.keystroke.key == "escape" && page.quiet(window, cx) {
                    cx.stop_propagation();
                }
            }))
            .children(pinned)
            .child(v_flex().id("messages").track_scroll(&self.messages).flex_1().min_h_0().overflow_y_scroll().p(ink.inset[2]).gap(ink.gap[1]).children(messages))
            .children(question)
            .child(foot)
    }

    /// What goes on with this request, with a clock, and what is to be seen of it: the words as the model writes them, or
    /// what a tool was given. Where nothing is heard for long that is said in the colour of what needs a look, and Stop is
    /// beside the box.
    fn at_the_moment(&self, request: usize, ink: &Ink) -> AnyElement {
        let Some(moment) = ink::moments().request(request) else { return ink.hint(word::QUESTS_GETS_READY).into_any_element() };
        let model = ink::model_of(request);
        let now = ink.note(moments::now(&moment, model.as_deref(), ink.say)).when(moments::is_quiet(&moment), |line| line.text_color(ink.warn));
        // (What was done last stands above it already, as a step.)
        let words = moment.words.is_some().then(|| moments::words(&moment, WORDS_NOW, ink.say)).flatten();
        let words = words.map(|words| ink.note(words).w_full().truncate());
        v_flex().debug_selector(|| "now".into()).flex_shrink_0().w_full().min_w_0().gap(ink.gap[0]).child(now).children(words).into_any_element()
    }

    /// Why the model's answers could not be used, behind a press: the sentence before it says what to do.
    fn why(&self, why: &str, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let press = Button::new("why").debug_selector(|| "why".into()).link().small().selected(self.shows_why).label(ink.say.say(word::CHAT_WHY)).on_click(cx.listener(|page, _, _, cx| {
            page.shows_why = !page.shows_why;
            cx.notify();
        }));
        let words = self.shows_why.then(|| ink.note(why.to_string()));
        v_flex().flex_shrink_0().w_full().gap(ink.gap[0]).child(h_flex().child(press)).children(words).into_any_element()
    }

    /// Send; while the agent shown works, Stop, and Send beside it once something is typed.
    fn send_or_stop(&self, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let is_busy = self.is_busy_here();
        let send = || voice_row::sends("send", ink.say.say(word::CHAT_SEND)).disabled(self.running.is_some() && !is_busy);
        let send = |cx: &mut Context<Self>| send().on_click(cx.listener(|page, _, window, cx| page.send(window, cx)));
        let Some(running) = self.running.as_ref().filter(|_| is_busy) else { return send(cx).into_any_element() };
        let is_typed = !self.said.read(cx).value().trim().is_empty() && !running.stop.is_set();
        let stop = self.stop_button(running, ink, cx);
        h_flex().gap(ink.gap[1]).child(stop).children(is_typed.then(|| send(cx))).into_any_element()
    }

    fn stop_button(&self, running: &super::Running, ink: &Ink, cx: &mut Context<Self>) -> Button {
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
    fn question(&self, number: usize, question: &Question, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let answers = h_flex()
            .gap(ink.gap[1])
            .child(Button::new("allow").label(ink.say.say(word::CHAT_ALLOW)).primary().on_click(cx.listener(move |page, _, _, cx| page.answer(number, true, cx))))
            .child(Button::new("refuse").label(ink.say.say(word::CHAT_REFUSE)).on_click(cx.listener(move |page, _, _, cx| page.answer(number, false, cx))));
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

    /// What each call of the last request took.
    fn took(&self) -> Vec<Took> {
        let steps = self.last.iter().flat_map(|sent| &sent.steps);
        steps.filter(|(what, _)| what == "took").filter_map(|(_, took)| serde_json::from_str(took).ok()).collect()
    }

    /// Everything the model would be sent now, a tab for each part of it.
    pub(super) fn sent(&self, view: &View, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let parts = PARTS.map(|(part, label)| {
            let label = ink.say.say(label);
            let button = Button::new(SharedString::from(format!("part-{label}"))).label(label).xsmall().on_click(cx.listener(move |page, _, _, cx| {
                page.part = part;
                cx.notify();
            }));
            if self.part == part { button.ghost().selected(true) } else { button.ghost() }
        });
        let mut pane: Vec<AnyElement> = vec![h_flex().flex_none().flex_wrap().gap(ink.gap[0]).pb(ink.inset[0]).children(parts).into_any_element()];
        match self.part {
            Part::Prompt => {
                pane.push(ink.note(ink.say.fill(word::CHAT_ABOUT_PROMPT, &[("length", &length_of(view.length.as_ref(), ink.say))])).into_any_element());
                pane.extend(held(&view.holds, ink.say).into_iter().map(|line| ink.note(line).into_any_element()));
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
                rows.push((ink.say.say(word::CHAT_MEASURED).into(), length_of(view.length.as_ref(), ink.say)));
                pane.push(ink.hint(word::CHAT_ABOUT_INFERENCE).into_any_element());
                rows.extend(self.took().last().map(|took| crate::took::rows(took, ink.say)).unwrap_or_default());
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

/// One message: the person's at the right in a bubble, a model's reply as plain words on the page. `drawn`: the
/// reply's elements, when it shows any.
fn said(message: &chat::Shown, drawn: Option<AnyElement>, ink: &Ink) -> AnyElement {
    let bubble = || v_flex().max_w(relative(MESSAGE)).px(ink.inset[1]).py(ink.inset[0]).rounded(ink.round);
    match (message.role, &message.reply) {
        (Role::Person, _) => h_flex().flex_shrink_0().justify_end().child(bubble().bg(ink.picked).child(message.words.clone())).into_any_element(),
        (Role::Model, Some(reply)) => bubble()
            .flex_shrink_0()
            // Elements take the room there is; words only what they need.
            .when(drawn.is_some(), |card| card.w(relative(MESSAGE)))
            .px_0()
            .gap(ink.gap[1])
            .when_some(message.think.clone(), |card, think| card.child(div().in_style(&ink.note).italic().text_color(ink.soft).child(think)))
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
        RequestState::Unread(_) => Some(ink.say.say(word::CHAT_NOT_AN_AGENT).into()),
        RequestState::Failed(why) => Some(ink.say.fill(word::CHAT_ENGINE_STOPPED, &[("problem", why)]).into()),
    }
}
