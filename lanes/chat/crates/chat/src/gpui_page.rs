//! gpui_page.rs: the page drawn by GPUI. One code base for two places:
//!
//! - on this Mac, a window; the engine runs on a background thread and asks the model there;
//! - in a browser (wasm32, built by trunk), a canvas; the engine runs in the page and asks the
//!   model with the page's fetch. The files are the page's storage over the ones built in.
//!
//! Two screens: Settings (the model, a chat to start) and a chat, with what the model would be sent
//! beside it, kept up to date as the person types.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use engine::inference::local::models;
use engine::{Role, Store};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, TitlebarOptions, Window, WindowBounds, WindowOptions, div, px, rgb, size,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::select::{Select, SelectEvent, SelectState};
use gpui_component::{Disableable, IndexPath, Root, Sizable, h_flex, v_flex};

use chat::{CHAT, CONTEXTS, REASONING, Sent, Settings, View};

#[cfg(not(target_family = "wasm"))]
pub fn main() {
    let files = chat::kept(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app"));
    gpui_platform::application().run(move |cx: &mut App| open(cx, files));
}

/// The page's way in, once the .wasm has loaded (index.html calls it).
#[cfg(target_family = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn start() {
    gpui_platform::web_init();
    gpui_platform::application().run(|cx: &mut App| open(cx, chat::kept()));
}

fn open(cx: &mut App, files: Arc<dyn Store>) {
    gpui_component::init(cx);
    fonts(cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1240.), px(840.)), cx))),
        titlebar: Some(TitlebarOptions { title: Some("dry chat".into()), ..Default::default() }),
        ..Default::default()
    };
    cx.open_window(options, |window, cx| {
        let page = cx.new(|cx| Page::new(files, window, cx));
        cx.new(|cx| Root::new(page, window, cx))
    })
    .expect("open the window");
    cx.on_window_closed(|cx, _| cx.quit()).detach();
    cx.activate(true);
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Prompt,
    Template,
    System,
    Inference,
    Tools,
}

const TABS: [(Tab, &str); 5] = [(Tab::Prompt, "Prompt"), (Tab::Template, "Template"), (Tab::System, "System prompt"), (Tab::Inference, "Inference"), (Tab::Tools, "Tools")];

struct Page {
    files: Arc<dyn Store>,
    tools: engine::Toolbox,
    /// The chat open, if any; none is the settings screen.
    open: Option<String>,
    settings: Settings,
    models: Vec<String>,
    reached: Option<bool>,
    engines: Vec<String>,
    base: Entity<InputState>,
    max_tokens: Entity<InputState>,
    /// The context length, picked from the five.
    context: Entity<SelectState<Vec<&'static str>>>,
    chat_name: Entity<InputState>,
    instructions: Entity<InputState>,
    said: Entity<InputState>,
    view: Option<View>,
    last: Option<Sent>,
    tab: Tab,
    busy: bool,
    problem: Option<String>,
    /// Each keystroke's number: a preview runs only for the last one, once typing pauses.
    typed: usize,
}

impl Page {
    fn new(files: Arc<dyn Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = chat::settings(&files).unwrap_or_default();
        let input = |value: String, window: &mut Window, cx: &mut Context<Self>| cx.new(|cx| InputState::new(window, cx).default_value(value));
        let said = cx.new(|cx| InputState::new(window, cx).placeholder("Say something. The prompt on the right is what the model will be sent. Enter sends."));
        cx.subscribe_in(&said, window, |page: &mut Page, _, event: &InputEvent, window, cx| match event {
            InputEvent::Change => page.typing(cx),
            InputEvent::PressEnter { .. } => page.send(window, cx),
            _ => {}
        })
        .detach();
        let names: Vec<&'static str> = CONTEXTS.iter().map(|(name, _)| *name).collect();
        let at = names.iter().position(|name| *name == settings.context).unwrap_or(1);
        let context = cx.new(|cx| SelectState::new(names, Some(IndexPath::default().row(at)), window, cx));
        cx.subscribe_in(&context, window, |page: &mut Page, _, event: &SelectEvent<Vec<&'static str>>, _, cx| {
            if let SelectEvent::Confirm(Some(name)) = event {
                page.settings.context = name.to_string();
                cx.notify();
            }
        })
        .detach();
        let page = Page {
            context,
            base: input(settings.base.clone(), window, cx),
            max_tokens: input(settings.max_tokens.to_string(), window, cx),
            chat_name: input("chat".into(), window, cx),
            instructions: input(CHAT.into(), window, cx),
            said,
            engines: chat::agents(&files),
            files,
            tools: crate::tools(),
            open: None,
            settings,
            models: Vec::new(),
            reached: None,
            view: None,
            last: None,
            tab: Tab::Prompt,
            busy: false,
            problem: None,
            typed: 0,
        };
        page.look_for_models(cx);
        page
    }

    fn look_for_models(&self, cx: &mut Context<Self>) {
        let base = self.settings.base.clone();
        work(cx, move || async move { models(&base).await }, |page, listed, _| {
            page.reached = Some(!listed.is_empty());
            page.models = listed;
        });
    }

    /// The settings kept, the chat made if new, and opened.
    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.base = self.base.read(cx).value().trim().to_string();
        let Ok(most) = self.max_tokens.read(cx).value().trim().parse() else {
            self.problem = Some("most tokens in an answer: a whole number".into());
            return;
        };
        self.settings.max_tokens = most;
        let name = self.chat_name.read(cx).value().trim().to_string();
        let instructions = self.instructions.read(cx).value().to_string();
        let made = chat::save_settings(&self.files, &self.settings).and_then(|()| chat::new_chat(&self.files, &name, &instructions));
        match made {
            Ok(_) => {
                self.problem = None;
                self.engines = chat::agents(&self.files);
                self.open_chat(name, window, cx);
            }
            Err(error) => self.problem = Some(error.to_string()),
        }
    }

    fn open_chat(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.open = Some(name);
        self.view = None;
        self.last = None;
        self.said.update(cx, |said, cx| said.focus(window, cx));
        self.preview(cx);
    }

    fn typing(&mut self, cx: &mut Context<Self>) {
        self.typed += 1;
        let typed = self.typed;
        cx.spawn(async move |page, cx| {
            cx.background_executor().timer(Duration::from_millis(450)).await;
            let _ = page.update(cx, |page, cx| {
                if page.typed == typed {
                    page.preview(cx);
                }
            });
        })
        .detach();
    }

    /// The prompt as it would be sent now, with what is typed as the quest.
    fn preview(&self, cx: &mut Context<Self>) {
        let Some(name) = self.open.clone() else { return };
        let (files, tools, settings, said) = (self.files.clone(), self.tools.clone(), self.settings.clone(), self.said.read(cx).value().to_string());
        work(cx, move || async move { chat::view(&files, &tools, chat::inference(&settings), &name, &said).await }, |page, shown, _| match shown {
            Ok(shown) => page.view = Some(shown),
            Err(error) => page.problem = Some(error.to_string()),
        });
    }

    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let said = self.said.read(cx).value().trim().to_string();
        let Some(name) = self.open.clone().filter(|_| !said.is_empty() && !self.busy) else { return };
        self.busy = true;
        self.problem = None;
        self.said.update(cx, |input, cx| input.set_value("", window, cx));
        let (files, tools, settings) = (self.files.clone(), self.tools.clone(), self.settings.clone());
        if let Some(view) = &mut self.view {
            view.history.push(chat::Shown { role: Role::Person, words: said.clone(), think: None, reply: None });
        }
        work(cx, move || async move { chat::send(&files, &tools, chat::inference(&settings), &name, &said, &chat::Stop::default()).await }, |page, sent, cx| {
            page.busy = false;
            if let Err(error) = &sent.reply {
                page.problem = Some(format!("The engine stopped: {error}"));
            }
            page.last = Some(sent);
            page.preview(cx);
        });
    }
}

/// Work that waits for the model: on this Mac on a background thread, in a browser in the page
/// (it awaits the page's fetch). `done` runs on the page once it is over, and the page is drawn again.
fn work<T, F>(cx: &mut Context<Page>, job: impl FnOnce() -> F + Send + 'static, done: impl FnOnce(&mut Page, T, &mut Context<Page>) + 'static)
where
    T: Send + 'static,
    F: Future<Output = T> + 'static,
{
    #[cfg(not(target_family = "wasm"))]
    let waited = cx.background_spawn(async move { pollster::block_on(job()) });
    #[cfg(target_family = "wasm")]
    let waited = job();
    cx.spawn(async move |page, cx| {
        let result = waited.await;
        let _ = page.update(cx, |page, cx| {
            done(page, result, cx);
            cx.notify();
        });
    })
    .detach();
}

// ── Drawing ──────────────────────────────────────────────────────────────

const INK: u32 = 0x1d1d1b;
const SOFT: u32 = 0x6b6a66;
const LINE: u32 = 0xe3e1db;
const BACK: u32 = 0xf6f5f2;
const PANEL: u32 = 0xffffff;
const ACCENT: u32 = 0x2f5d50;
const ACCENT_SOFT: u32 = 0xe4eeea;
const WARN: u32 = 0x8a4b12;
/// A browser lets a page use no installed font, so the app carries its two (SIL Open Font
/// License: fonts/*-LICENSE). On this Mac it draws with the system's.
#[cfg(target_family = "wasm")]
const MONO: &str = "Fira Mono";
#[cfg(not(target_family = "wasm"))]
const MONO: &str = "Menlo";

#[cfg(target_family = "wasm")]
fn fonts(cx: &mut App) {
    use std::borrow::Cow;
    let carried = vec![Cow::Borrowed(include_bytes!("../../../fonts/Inter-Regular.ttf").as_slice()), Cow::Borrowed(include_bytes!("../../../fonts/FiraMono-Medium.ttf").as_slice())];
    if let Err(e) = cx.text_system().add_fonts(carried) {
        web_sys::console::error_1(&format!("the carried fonts did not load: {e}").into());
    }
    gpui_component::Theme::global_mut(cx).font_family = "Inter".into();
    gpui_component::Theme::global_mut(cx).mono_font_family = MONO.into();
}

#[cfg(not(target_family = "wasm"))]
fn fonts(_: &mut App) {}

fn pill(text: impl Into<SharedString>) -> impl IntoElement {
    div().px_2().rounded_full().bg(rgb(ACCENT_SOFT)).text_color(rgb(ACCENT)).text_xs().font_family(MONO).child(text.into())
}

fn note(text: impl Into<SharedString>) -> impl IntoElement {
    div().flex_shrink_0().text_xs().text_color(rgb(SOFT)).child(text.into())
}

fn card(title: &str) -> gpui::Div {
    v_flex().gap_2().p_4().rounded_lg().border_1().border_color(rgb(LINE)).bg(rgb(PANEL)).child(div().font_weight(FontWeight::SEMIBOLD).child(title.to_string()))
}

/// A prompt, one line a row: a section's title in the accent, a hint soft.
fn prompt_lines(text: &str) -> Vec<AnyElement> {
    text.lines()
        .map(|line| {
            let row = div().flex_shrink_0().font_family(MONO).text_xs().min_h(px(16.)).child(line.to_string());
            let row = if line.starts_with("# ") {
                row.text_color(rgb(ACCENT)).font_weight(FontWeight::BOLD)
            } else if line.starts_with("<!--") {
                row.text_color(rgb(SOFT))
            } else {
                row.text_color(rgb(INK))
            };
            row.into_any_element()
        })
        .collect()
}

fn table(rows: Vec<(String, String)>) -> impl IntoElement {
    v_flex().flex_shrink_0().children(rows.into_iter().map(|(what, value)| {
        h_flex().flex_shrink_0().gap_3().py_1().border_b_1().border_color(rgb(LINE)).child(div().w(px(200.)).font_family(MONO).text_xs().child(what)).child(div().flex_1().text_sm().child(value))
    }))
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.settings.model.clone();
        let header = h_flex()
            .gap_2()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(rgb(LINE))
            .bg(rgb(PANEL))
            .child(div().font_weight(FontWeight::BOLD).child("dry"))
            .when_some(self.open.clone(), |row, name| row.child(pill(name)))
            .child(div().flex_1())
            .child(pill(model))
            .child(pill(if cfg!(target_family = "wasm") { "GPUI · browser" } else { "GPUI" }))
            .when(self.open.is_some(), |row| {
                row.child(Button::new("settings").label("Settings").small().on_click(cx.listener(|page, _, _, cx| {
                    page.open = None;
                    page.look_for_models(cx);
                    cx.notify();
                })))
            });
        let body = match self.open.clone() {
            None => self.settings_screen(cx).into_any_element(),
            Some(name) => self.chat_screen(&name, window, cx).into_any_element(),
        };
        v_flex().size_full().bg(rgb(BACK)).text_color(rgb(INK)).child(header).child(div().flex_1().min_h_0().child(body))
    }
}

impl Page {
    fn settings_screen(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let reached = match self.reached {
            None => "Asking the server for its models…".to_string(),
            Some(true) => format!("Reached {}: {} models.", self.settings.base, self.models.len()),
            Some(false) => format!("Could not reach {}. Is oMLX running?", self.settings.base),
        };
        let mut models = self.models.clone();
        if !models.contains(&self.settings.model) {
            models.insert(0, self.settings.model.clone());
        }
        let model_buttons = models.into_iter().enumerate().map(|(n, model)| {
            let picked = model == self.settings.model;
            let button = Button::new(("model", n)).label(model.clone()).small().on_click(cx.listener(move |page, _, _, cx| {
                page.settings.model = model.clone();
                cx.notify();
            }));
            if picked { button.primary() } else { button.ghost() }
        });
        let reasoning_buttons = REASONING.iter().map(|level| {
            let picked = *level == self.settings.reasoning;
            let button = Button::new(*level).label(*level).small().on_click(cx.listener(move |page, _, _, cx| {
                page.settings.reasoning = level.to_string();
                cx.notify();
            }));
            if picked { button.primary() } else { button.ghost() }
        });
        let engines = self.engines.clone().into_iter().map(|name| {
            Button::new(SharedString::from(format!("engine-{name}"))).label(name.clone()).small().on_click(cx.listener(move |page, _, window, cx| page.open_chat(name.clone(), window, cx)))
        });
        div().id("settings").size_full().overflow_y_scroll().child(
            v_flex()
                .w(px(640.))
                .mx_auto()
                .my_6()
                .gap_4()
                .when_some(self.problem.clone(), |column, problem| column.child(div().text_color(rgb(WARN)).child(problem)))
                .child(
                    card("Model")
                        .child(note("Kept in app/settings.md (in a browser, in the page's storage). Glimmer on the local oMLX server is the default."))
                        .child(note("Server"))
                        .child(Input::new(&self.base))
                        .child(note("Model"))
                        .child(h_flex().flex_wrap().gap_1().children(model_buttons))
                        .child(note("Reasoning"))
                        .child(h_flex().gap_1().children(reasoning_buttons))
                        .child(note("Most tokens in an answer"))
                        .child(Input::new(&self.max_tokens))
                        .child(note("Context length: the prompt's length is measured against it. 64K when none is set."))
                        .child(div().w(px(160.)).child(Select::new(&self.context)))
                        .child(note(reached)),
                )
                .child(
                    card("Start a chat")
                        .child(note("A new engine file, engines/{name}.md: no tools but reply, the React response (think, act). An engine already there is opened as it is."))
                        .child(note("Name"))
                        .child(Input::new(&self.chat_name))
                        .child(note("Instructions"))
                        .child(Input::new(&self.instructions))
                        .child(h_flex().child(Button::new("start").label("Start chat").primary().on_click(cx.listener(|page, _, window, cx| page.start(window, cx))))),
                )
                .child(card("Engines").child(note("Every file in engines/. Its history is history/{name}.jsonl.")).child(h_flex().flex_wrap().gap_1().children(engines))),
        )
    }

    fn chat_screen(&mut self, name: &str, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(view) = self.view.clone() else {
            return div().p_6().child(note(self.problem.clone().unwrap_or_else(|| format!("Reading {name}…")))).into_any_element();
        };
        let mut messages: Vec<AnyElement> = Vec::new();
        if view.history.is_empty() {
            messages.push(note(format!("Nothing said yet. The history starts in history/{name}.jsonl.")).into_any_element());
        }
        for message in &view.history {
            messages.push(match (message.role, &message.reply) {
                (Role::Person, _) => h_flex().flex_shrink_0().justify_end().child(div().max_w(px(460.)).px_3().py_2().rounded_lg().bg(rgb(ACCENT)).text_color(rgb(PANEL)).child(message.words.clone())).into_any_element(),
                (Role::Model, Some(reply)) => v_flex()
                    .flex_shrink_0()
                    .max_w(px(460.))
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(LINE))
                    .bg(rgb(PANEL))
                    .when_some(message.think.clone(), |bubble, think| bubble.child(div().text_xs().italic().text_color(rgb(SOFT)).child(think)))
                    .child(reply.clone())
                    .into_any_element(),
                (Role::Engine, _) => div().flex_shrink_0().text_xs().text_color(rgb(WARN)).child(message.words.clone()).into_any_element(),
                _ => div().flex_shrink_0().font_family(MONO).text_xs().text_color(rgb(SOFT)).child(message.words.clone()).into_any_element(),
            });
        }
        if self.busy {
            messages.push(div().text_sm().italic().text_color(rgb(SOFT)).child("thinking…").into_any_element());
        }
        if let Some(sent) = &self.last {
            let prompts = sent.steps.iter().filter(|(what, _)| what == "prompt").count();
            messages.push(note(format!("last request: {prompts} prompt(s) sent; Prompt on the right shows the next one")).into_any_element());
        }
        let talk = v_flex()
            .flex_1()
            .min_w(px(360.))
            .border_r_1()
            .border_color(rgb(LINE))
            .child(v_flex().id("messages").flex_1().min_h_0().overflow_y_scroll().p_4().gap_2().children(messages))
            .child(
                v_flex()
                    .p_3()
                    .gap_2()
                    .border_t_1()
                    .border_color(rgb(LINE))
                    .bg(rgb(PANEL))
                    .when_some(self.problem.clone(), |column, problem| column.child(div().text_xs().text_color(rgb(WARN)).child(problem)))
                    .child(Input::new(&self.said))
                    .child(
                        h_flex()
                            .justify_between()
                            .child(note(format!("Prompt length: {}", view.length)))
                            .child(Button::new("send").label(if self.busy { "Waiting…" } else { "Send" }).primary().disabled(self.busy).on_click(cx.listener(|page, _, window, cx| page.send(window, cx)))),
                    ),
            );
        let tabs = h_flex().gap_1().px_3().pt_2().border_b_1().border_color(rgb(LINE)).children(TABS.iter().map(|(tab, label)| {
            let tab = *tab;
            let button = Button::new(*label).label(*label).small().on_click(cx.listener(move |page, _, _, cx| {
                page.tab = tab;
                cx.notify();
            }));
            if self.tab == tab { button.primary() } else { button.ghost() }
        }));
        let pane: Vec<AnyElement> = match self.tab {
            Tab::Prompt => std::iter::once(note(format!("What the model is sent if you press Send now ({}). It follows what you type.", view.length)).into_any_element()).chain(prompt_lines(&view.rendered)).collect(),
            Tab::Template => std::iter::once(note("The prompt's shape: every section, and what goes in it.").into_any_element()).chain(prompt_lines(&view.template)).collect(),
            Tab::System => {
                let mut pane = vec![note(format!("engines/{name}.md, after its metadata. Sent as # Instructions.")).into_any_element()];
                pane.extend(prompt_lines(&view.instructions));
                pane.push(note(format!("Response: responses/{}.md, written as {}. Sent as # Response Format.", view.response, view.format)).into_any_element());
                pane.push(table(view.keys.clone()).into_any_element());
                pane
            }
            Tab::Inference => {
                let mut rows = view.inference.clone();
                rows.push(("prompt length".into(), view.length.clone()));
                vec![note("Who answers, from the settings. The prompt's length is counted by the model's own tokenizer.").into_any_element(), table(rows).into_any_element()]
            }
            Tab::Tools => {
                let mut pane = vec![note("Sent as # Tools. Every engine has reply.").into_any_element()];
                pane.extend(prompt_lines(&view.tools_section));
                pane.push(table(view.tools.clone()).into_any_element());
                let skills: Vec<(String, String)> = view.skills.iter().map(|(name, about, open)| (name.clone(), format!("{about}{}", if *open { " (open)" } else { "" }))).collect();
                pane.push(note(if skills.is_empty() { "No skills in this engine." } else { "Skills, sent as # Skills; the model opens and closes them." }).into_any_element());
                pane.push(table(skills).into_any_element());
                pane
            }
        };
        let inspect = v_flex().flex_1().min_w(px(420.)).bg(rgb(PANEL)).child(tabs).child(v_flex().id("pane").flex_1().min_h_0().overflow_y_scroll().p_4().gap_1().bg(rgb(BACK)).children(pane));
        h_flex().size_full().items_stretch().child(talk).child(inspect).into_any_element()
    }
}

