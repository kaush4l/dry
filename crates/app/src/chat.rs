//! chat.rs: the chat page's one element (`ui/elements/chat.md`): a chat with an agent
//! (crates/chat), its work as it goes, and beside it everything the model would be sent now. Two
//! screens: the chat, and the settings of what every agent asks (the server, its key, the model, and
//! how it answers). Agents are made and changed on another page (`agents.rs`).
//!
//! ```text
//! chat.rs         what the page holds, and what is done with it
//! chat/draw.rs    the two screens
//! chat/first.rs   what stands there before anything is said, or with no model to ask
//! chat/steps.rs   one step of the agent's work, a line among the messages
//! chat/project.rs its folder in the instance: the files, what goes on there, the app it serves
//! chat/side.rs    how those are drawn
//! chat/voice.rs   dictating into the box, replies read aloud, and the wake word
//! chat/voice_row.rs how that is drawn, at the box
//! chat/ink.rs     what this page and the Agents page share
//! ```
//!
//! On a computer the agent runs on a background thread and asks the model there; in a browser it
//! runs in the page and asks with the page's fetch. Its files: `state/chat/` on a computer, the
//! page's storage in a browser, both over the files the chat ships with. What it does is written to
//! them as it goes, so a request is followed by reading them again (`follow`).
//!
//! The tools that need the app (`chat::desk`) put their wishes on a desk; this page takes
//! them one at a time (`take_wishes`), asks the person where a change needs them, has `desk.rs` do
//! it or `picture.rs` look, and answers.
//!
//! Every colour, space and corner here is the theme's (`Ink`), every width and height a measure of
//! `ui/elements/chat.md`, and every word one of `ui/words/`.

mod draw;
mod first;
pub mod ink;
mod size;
mod project;
mod side;
mod steps;
pub use steps::step;
pub(crate) mod voice;
pub(crate) mod voice_row;

use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use chat::agents::FIRST;
use chat::{Request, Sent, Settings, Stop, Themes, View};
use dry_core::Event;
use dry_core::ui::{measure, word};
use engine::inference::{Asked, Inference};
use engine::inference::line::Rank;
use engine::tool::Made;
use engine::{Error, Holds, Picture, Role, Store, Toolbox};
use futures_channel::{mpsc, oneshot};
use gpui::{AnyElement, AnyWindowHandle, App, AppContext, AsyncApp, Context, Entity, Image, ImageFormat, IntoElement, ParentElement, ScrollHandle, Styled, WeakEntity, Window, div, px};
use gpui_component::input::{InputEvent, TextareaState};

use crate::agents::ships;
use crate::bridge::CurrentLook;
use crate::components::Typed;
use crate::desk::turn::{self, Who};
use crate::desk::{self, Question};
use crate::elements::measured_px;
use crate::models::add::{Needs, lacks_its_key};
use crate::models::{current, keys, swap, think};
use crate::sessions::work::Stands;
use crate::tools::may::{self, May};
use crate::{events, genui, view};
use draw::Room;
use ink::{Changed, ChatWith, Working, language, work};
use project::Project;
use voice::{HasBox, Mender, Voice};

/// How many lines the box to type in has at most, before it scrolls.
const MOST_LINES: usize = 6;

/// The page the chat is on.
pub const CHAT_PAGE: &str = "chat";

/// How often a request that runs is looked at.
const FOLLOW: Duration = Duration::from_millis(700);
/// How long typing pauses before what was typed is used.
pub const PAUSE: Duration = Duration::from_millis(450);

/// The chat, kept by the page under its element's id.
pub fn draw(id: &str, kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let page: Entity<Page> = kept.get_or_make(id, || cx.new(|cx| Page::new(ink::files(), window, cx)));
    // The column stretches this box to the height it has left. The chat is laid over the box
    // (absolute), so how long its messages or its prompt are never makes the box taller: they
    // scroll inside it, and the box to type in stays at its foot.
    div().relative().w_full().min_h(measured_px(measure::CHAT_LEAST_HEIGHT, cx)).child(div().absolute().inset_0().flex().flex_col().child(page)).into_any_element()
}

/// What stands beside the messages, one at a time.
#[derive(Clone, Copy, PartialEq)]
enum Tab {
    /// The messages themselves, where nothing fits beside them.
    Chat,
    /// Its design canvas: only while there is something on it.
    Design,
    /// The app it serves.
    Preview,
    /// Its folder, and the file open in the editor.
    Files,
    /// That file alone, where the folder stands beside it.
    File,
    /// The terminal in its folder, and what goes on there.
    Terminal,
    /// What the model is sent.
    Prompt,
}

/// The parts of what the model is sent.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Prompt,
    Template,
    System,
    Inference,
    Tools,
}

/// The request being answered.
struct Running {
    /// The agent that answers it: another may be looked at meanwhile.
    agent: String,
    stop: Stop,
    /// Which request it is (`ink::begins`), so that what looks after one that ended lets go.
    number: usize,
    /// What the person said, and how many messages of theirs were kept before it.
    said: String,
    kept_before: usize,
}

/// What the person says while the agent works goes along: it is kept, and told to it with its next step.
fn is_told(files: &Arc<dyn Store>, running: &Running, open: &str, said: &str) -> Result<bool, Error> {
    let goes_along = running.agent == open && !running.stop.is_set();
    if goes_along {
        files.append(open, &[engine::Message::now(Role::Person, said)])?;
    }
    Ok(goes_along)
}

/// What the person is asked: which question it is, so that a press on one that is gone answers no other.
struct Asking {
    number: usize,
    question: Question,
    answer: oneshot::Sender<bool>,
}

/// What a request that ended with a problem left for its agent, until the next one.
struct Stopped {
    problem: String,
    /// More of it, behind a press: what the model wrote that is no answer.
    why: Option<String>,
    /// What the person said, when it could not be kept: it goes back in the box.
    unsent: Option<String>,
}

struct Page {
    files: Arc<dyn Store>,
    /// The agent talked with.
    open: String,
    agents: Vec<String>,
    /// There is more than the first agent to talk with: one of the person's own is there, or another
    /// was talked with. Until then the strip asks for no choice; the Agents page has them all.
    has_strip: bool,
    /// What the model is sent stands with the messages: the line that says how long it is shows it and puts it away.
    shows_prompt: bool,
    /// Of the app's one model; not connected while there is none.
    settings: Settings,
    /// What stands on the first screen while no model can be asked.
    needs: Entity<Needs>,
    /// The app's themes, as the theme tools see and pick them; filled from the look shown.
    themes: Arc<Mutex<Themes>>,
    /// The tools built in, over `themes`.
    tools: Toolbox,
    /// Where they ask things of the app; it is told where agents work.
    desk: chat::Desk,
    said: Entity<TextareaState>,
    voice: Voice,
    view: Option<View>,
    last: Option<Sent>,
    /// Each message's reply, read; none for one that is not a model's, or that shows no elements.
    replies: Vec<Option<genui::Reply>>,
    /// The steps shown whole, by their message's place.
    unfolded: HashSet<usize>,
    /// What the person set in the replies' sliders, boxes and the like.
    set: Typed,
    /// The pieces of UI that stay in this chat, and the one kept in view.
    live: genui::live::Board,
    pinned: Option<String>,
    /// The pictures the model took in the last request, in order.
    pictures: Vec<Arc<Image>>,
    /// What the person is asked before a tool goes on, and where their answer goes.
    asking: Option<Asking>,
    /// How many times this page asked them: the number of the last question.
    asked: usize,
    /// What fits side by side.
    room: Room,
    /// How large what is under its strip is.
    size: gpui::Size<gpui::Pixels>,
    /// Each agent's project, by its name: what is typed in one is there when the person comes back.
    projects: BTreeMap<String, Project>,
    /// How the place the agent shown works in stands.
    stands: Stands,
    /// Why the agent shown can work nowhere: there is no such place in this app.
    nowhere: Option<String>,
    /// The terminals drawn, each kept with where it is scrolled.
    terminals: Typed,
    /// Under the project: what goes on, not the terminal.
    shows_runs: bool,
    /// How far the messages are scrolled: to the last one, whenever one comes.
    messages: ScrollHandle,
    tab: Tab,
    part: Part,
    running: Option<Running>,
    /// How many requests there were.
    requests: usize,
    /// The files are being read for the request that runs.
    is_following: bool,
    /// The agent whose place to work in is being got ready.
    waking: Option<String>,
    problem: Option<String>,
    /// The person wants to see why the model's answers could not be used.
    shows_why: bool,
    /// Why each agent's last request stopped, by its name: another may be shown when it does.
    stopped: BTreeMap<String, Stopped>,
    /// Each keystroke's number: a preview runs only for the last one, once typing pauses.
    typed: usize,
    /// This page was the one shown, when the app last said which is.
    is_shown: bool,
}

impl Page {
    fn new(files: Arc<dyn Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let themes = Arc::new(Mutex::new(Themes::of(Vec::new())));
        let said = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, MOST_LINES).submit_on_enter(true));
        cx.subscribe_in(&said, window, |page: &mut Page, _, event: &InputEvent, window, cx| match event {
            InputEvent::Change => {
                let typed = page.said.read(cx).value().to_string();
                page.voice.senses.typed(&typed);
                page.once_typed(cx, Page::preview);
            }
            // (With shift it is a line break.)
            InputEvent::PressEnter { shift: false, .. } => page.send(window, cx),
            _ => {}
        })
        .detach();
        cx.observe_global_in::<ChatWith>(window, |page, window, cx| {
            let name = cx.global::<ChatWith>().0.clone();
            page.open_chat(name, window, cx);
        })
        .detach();
        cx.observe_global_in::<Changed>(window, |page, window, cx| page.read_again(window, cx)).detach();
        cx.observe_global_in::<view::CurrentSource>(window, |page, window, cx| {
            let is_shown = is_on_its_page(cx);
            // Shown again: its files may have been changed meanwhile, here or by hand.
            if is_shown && !std::mem::replace(&mut page.is_shown, is_shown) {
                page.read_again(window, cx);
            }
            page.is_shown = is_shown;
            if !is_shown {
                page.left(window, cx);
            }
        })
        .detach();
        cx.observe_global_in::<crate::voice::CurrentVoice>(window, |page, window, cx| page.follow_choices(window, cx)).detach();
        // Another was picked to think: the next request is its.
        cx.observe_global::<crate::models::CurrentModels>(|page, cx| {
            page.model_changed(cx);
        })
        .detach();
        cx.on_release(|page, cx| page.voice.unmark(cx)).detach();
        let (desk, wishes) = chat::desk::desk();
        let (pieces, canvases) = (genui::live::pieces(), crate::canvas::canvases());
        // Who hears and speaks is asked at each turn, so another that is picked takes its place there.
        let models = cx.try_global::<crate::models::CurrentModels>().cloned().unwrap_or_default().0;
        let settings = think::in_force(cx);
        let needs = cx.new(Needs::new);
        // (Its card stands at the end of the messages: there one is wanted.)
        cx.observe(&needs, |page: &mut Page, needs, cx| {
            if needs.read(cx).is_open(cx) {
                page.messages.scroll_to_bottom();
            }
            cx.notify();
        })
        .detach();
        let mut page = Page {
            said,
            settings,
            voice: Voice::new(crate::models::sources::listener(models.clone()), crate::models::sources::speaker(models), voice::chosen(cx), cx),
            agents: Vec::new(),
            has_strip: false,
            shows_prompt: false,
            tools: toolbox(themes.clone(), &desk, &pieces, &canvases),
            desk,
            themes,
            files,
            open: cx.try_global::<ChatWith>().map_or(FIRST.to_string(), |asked| asked.0.clone()),
            needs,
            view: None,
            last: None,
            replies: Vec::new(),
            unfolded: HashSet::new(),
            set: Typed::default(),
            live: genui::live::Board::new(pieces),
            pinned: None,
            pictures: Vec::new(),
            asking: None,
            asked: 0,
            room: Room::Two,
            size: gpui::Size::default(),
            projects: BTreeMap::new(),
            stands: Stands::None,
            nowhere: None,
            terminals: Typed::default(),
            shows_runs: false,
            messages: ScrollHandle::new(),
            tab: Tab::Chat,
            part: Part::Prompt,
            running: None,
            requests: 0,
            is_following: false,
            waking: None,
            problem: None,
            shows_why: false,
            stopped: BTreeMap::new(),
            typed: 0,
            is_shown: is_on_its_page(cx),
        };
        page.see_agents();
        page.read_keys(cx);
        page.preview(cx);
        page.wake(cx);
        page.keep_looking(cx);
        let window = window.window_handle();
        cx.spawn(async move |page, cx| take_wishes(page, wishes, window, cx).await).detach();
        // Its request goes with it, and so does its turn to change the app.
        let goes = |page: &mut Page, cx: &mut App| {
            if let Some(running) = &page.running {
                ink::ends(running.number, cx);
                turn::look(cx);
            }
        };
        cx.on_release(goes).detach();
        page
    }

    // ── Which agent ──────────────────────────────────────────────────────

    /// The agents as their files have them now. The strip once there stays until the app is closed.
    fn see_agents(&mut self) {
        self.agents = chat::agents(&self.files);
        let is_anothers = |name: &&String| *name != FIRST && (!ships(name) || said_by_the_person(&self.files, name) > 0);
        self.has_strip = self.has_strip || self.open != FIRST || self.agents.iter().any(|name| is_anothers(&name));
    }

    fn open_chat(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.said.update(cx, |said, cx| said.focus(window, cx));
        if self.open == name && self.view.is_some() {
            return self.read_again(window, cx);
        }
        self.live.put_away(&self.set, cx);
        self.open = name;
        self.shows_why = false;
        swap::is_past(cx);
        self.see_agents();
        self.view = None;
        self.problem = self.stopped.get(&self.open).map(|stopped| stopped.problem.clone());
        self.give_back(window, cx);
        self.tab = Tab::Chat;
        self.forget_the_last();
        self.preview(cx);
        self.wake(cx);
        cx.notify();
    }

    /// Another thinks, or the key of one came: what is shown of it, and what waited for it.
    fn model_changed(&mut self, cx: &mut Context<Self>) {
        self.see_model(cx);
        self.wake(cx);
        cx.notify();
    }

    /// Who thinks now. With the first that can be asked, nothing is said any more of there being none.
    fn see_model(&mut self, cx: &App) {
        let is_first = !self.settings.is_connected();
        self.settings = think::in_force(cx);
        if is_first && self.settings.is_connected() {
            self.problem = None;
        }
    }

    /// What was kept of the last request and of the messages shown.
    fn forget_the_last(&mut self) {
        self.set.forget_inside(CHAT_PAGE);
        self.unfolded.clear();
        self.pinned = None;
        self.last = None;
        self.pictures.clear();
    }

    /// The agents and the open one as their files have them now.
    fn read_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.see_model(cx);
        self.read_keys(cx);
        self.see_agents();
        self.stopped.retain(|name, _| self.agents.contains(name));
        // One that was deleted has no files here either: another of its name would find them.
        self.projects.retain(|agent, _| self.agents.contains(agent));
        self.give_back(window, cx);
        if !self.agents.contains(&self.open) {
            return self.open_chat(FIRST.to_string(), window, cx);
        }
        if !self.is_busy_here() {
            self.preview(cx);
        }
        cx.notify();
    }

    /// The kept key of who thinks here: read now that somebody is about to talk.
    fn read_keys(&self, cx: &mut Context<Self>) {
        if self.is_shown {
            let pin = chat::agents::agent(&self.files, &self.open).ok().and_then(|agent| agent.model);
            keys::read_for(&current(cx), pin.as_slice(), cx);
        }
    }

    /// See how the folder of the agent is, when it works in one. That starts nothing: a machine starts
    /// with the first command. Not from the gallery, nor while the page is only measured.
    fn wake(&mut self, cx: &mut Context<Self>) {
        if self.settings.is_connected() {
            self.start(false, cx);
        }
    }

    /// The same; asked for by the person, the place it works in is started too, with or without a model,
    /// and also for an agent that has not worked there yet.
    fn start(&mut self, is_asked: bool, cx: &mut Context<Self>) {
        let works_there = chat::agents::agent(&self.files, &self.open).is_ok_and(|agent| agent.has_tool("files") || agent.has_tool("terminal"));
        if !works_there || !is_on_its_page(cx) || cx.has_global::<view::Probe>() {
            return;
        }
        self.see_places(cx);
        let (files, tools, name) = (self.files.clone(), self.tools.clone(), self.open.clone());
        let woken = name.clone();
        if is_asked {
            self.waking = Some(woken.clone());
        }
        let ready = move || async move {
            if is_asked {
                chat::start(&files, &tools, &name).await?;
            }
            chat::wake(&files, &tools, &name).await
        };
        work(cx, ready, move |page, ready, cx| {
            if page.waking.as_ref() == Some(&woken) {
                page.waking = None;
            }
            if page.open != woken {
                return;
            }
            // (That another tab has the instance is said where it can be had back.)
            if let Err(error) = ready
                && !matches!(page.stands_now(cx), Stands::InAnotherTab(_))
            {
                page.problem = Some(error.to_string());
            }
            if !page.is_busy_here() {
                page.preview(cx);
            }
        });
    }

    fn is_waking_here(&self) -> bool {
        self.waking.as_ref() == Some(&self.open)
    }

    /// Once typing pauses, `then`: with what the box holds by then.
    fn once_typed(&mut self, cx: &mut Context<Self>, then: fn(&mut Page, &mut Context<Page>)) {
        self.typed += 1;
        let typed = self.typed;
        cx.spawn(async move |page, cx| {
            cx.background_executor().timer(PAUSE).await;
            // The page is gone only when the window is.
            let _ = page.update(cx, |page, cx| {
                if page.typed == typed {
                    then(page, cx);
                }
            });
        })
        .detach();
    }

    /// The next engine is told where agents work, as the person has it now.
    fn see_places(&self, cx: &App) {
        // (Without a state, as in some tests, the sandbox alone.)
        if let Ok(machines) = crate::with_store(cx, crate::place::machines) {
            self.desk.works_in(machines);
        }
    }

    // ── The themes the tools see ─────────────────────────────────────────

    /// The themes the app's state holds and the one it shows, for the theme tools.
    fn see_themes(&self, cx: &App) {
        see_themes(&self.themes, cx);
    }

    /// A theme the model picked, to be shown (`show_theme`); none when it picked none.
    fn picked_theme(&self) -> Option<(String, String)> {
        picked_theme(&self.themes)
    }

    // ── The chat ─────────────────────────────────────────────────────────

    /// The agent shown is the one that works.
    fn is_busy_here(&self) -> bool {
        self.running.as_ref().is_some_and(|running| running.agent == self.open)
    }

    /// The agent shown works, or is on the team of the one that does and may be at work for it: what
    /// it said is what it goes on from.
    fn is_needed_here(&self) -> bool {
        self.running.as_ref().is_some_and(|running| chat::agents::with_team(&self.files, &running.agent).contains(&self.open))
    }

    /// Forget everything said in this chat. The agent, and what its tools changed, stay.
    fn clear(&mut self, cx: &mut Context<Self>) {
        if self.is_needed_here() {
            return;
        }
        self.problem = chat::clear(&self.files, &self.open).err().map(|error| error.to_string());
        self.stopped.remove(&self.open);
        self.forget_the_last();
        self.live.forget(&self.open);
        if let Some(view) = self.view.as_mut().filter(|_| self.problem.is_none()) {
            view.history.clear();
        }
        self.preview(cx);
        cx.notify();
    }

    /// Show the person this question, whose answer goes there. Gives its number.
    fn ask_the_person(&mut self, question: Question, answer: oneshot::Sender<bool>, cx: &mut Context<Self>) -> usize {
        self.asked += 1;
        if let Some(running) = &self.running {
            ink::asks(running.number, Some(question.tool.clone()), cx);
        }
        self.asking = Some(Asking { number: self.asked, question, answer });
        events::tell(Event::Waiting, cx);
        self.messages.scroll_to_bottom();
        cx.notify();
        self.asked
    }

    /// The person's answer to the question of this number; none to one that is asked by now.
    fn answer(&mut self, number: usize, yes: bool, cx: &mut Context<Self>) {
        if let Some(asking) = self.asking.take_if(|asking| asking.number == number) {
            // Nobody waits any more when the request ended meanwhile.
            let _ = asking.answer.send(yes);
            if let Some(running) = &self.running {
                ink::asks(running.number, None, cx);
            }
            events::tell(Event::Replied, cx);
        }
        cx.notify();
    }

    /// Show a step whole, or in a line again.
    fn unfold(&mut self, at: usize, cx: &mut Context<Self>) {
        if !self.unfolded.remove(&at) {
            self.unfolded.insert(at);
        }
        cx.notify();
    }

    /// The prompt as it would be sent now, with what is typed as the quest.
    pub(super) fn preview(&mut self, cx: &mut Context<Self>) {
        // While a request runs its tools may have picked a theme not shown yet.
        if self.running.is_none() {
            self.see_themes(cx);
        }
        self.see_places(cx);
        self.live.hold(&self.set, cx);
        let (files, tools, choices, said, name) = (self.files.clone(), self.tools.clone(), think::choices(cx), self.said.read(cx).value().to_string(), self.open.clone());
        let read = name.clone();
        // In a browser nothing is asked of a network before the person sends something.
        let may_ask = self.settings.is_connected() && (cfg!(not(target_family = "wasm")) || self.requests > 0);
        let job = move || async move {
            let inference = if may_ask { chat::inference_of(&files, &choices, &name)? } else { Arc::new(NotAsked) };
            chat::view(&files, &tools, inference, &name, &said).await
        };
        work(cx, job, move |page, shown: Result<View, Error>, cx| {
            // Another was opened meanwhile, or it works now and is followed.
            if page.open != read || (page.is_busy_here() && page.view.is_some()) {
                return;
            }
            match shown {
                // Opened, or answered: the last message is the one to see.
                Ok(shown) => {
                    events::agent(page.view.as_ref(), &shown, false, cx);
                    page.show(shown, true, cx);
                }
                Err(error) => page.problem = Some(error.to_string()),
            }
        });
    }

    /// `to_the_end`: a new message is scrolled to.
    fn show(&mut self, shown: View, to_the_end: bool, cx: &App) {
        self.see_folder(shown.folder.as_ref());
        let read = |message: &chat::Shown| genui::read(message.reply.as_deref()?).ok().filter(|reply| !reply.is_plain());
        self.live.follow(&shown.name, &shown.live, &self.set, cx);
        self.replies = shown.history.iter().map(read).collect();
        // The first screen is read from its top.
        if to_the_end && !shown.history.is_empty() && self.view.as_ref().is_none_or(|view| view.history.len() < shown.history.len()) {
            self.messages.scroll_to_bottom();
        }
        // A part it just put on its canvas is there to be looked at, where the messages stay beside it.
        if self.room != Room::One && self.view.as_ref().is_some_and(|view| view.canvas.len() < shown.canvas.len()) {
            self.tab = Tab::Design;
        }
        self.view = Some(shown);
    }

    /// Say this to the agent: what the person typed, or what a button in a reply says for them.
    /// False when it is not said: another request runs, or no model can be asked.
    fn say_to_the_agent(&mut self, said: String, cx: &mut Context<Self>) -> bool {
        if let Some(running) = &self.running {
            let is_told = is_told(&self.files, running, &self.open, &said);
            if let Err(problem) = &is_told {
                self.problem = Some(problem.to_string());
            }
            let is_told = is_told.unwrap_or(false);
            if let Some(view) = self.view.as_mut().filter(|_| is_told) {
                view.history.push(chat::Shown { role: Role::Person, words: said, think: None, reply: None });
                self.messages.scroll_to_bottom();
            }
            cx.notify();
            return is_told;
        }
        if !self.settings.is_connected() {
            let now = current(cx);
            let picked = now.picks.think.as_deref();
            let first = match picked {
                Some(id) if lacks_its_key(&now, id, cx) => word::CONNECT_FIRST_KEY,
                Some(id) if now.wants_yes(id) => word::CONNECT_FIRST_YES,
                _ => word::CONNECT_FIRST,
            };
            self.problem = Some(language(cx).say(first).into());
            cx.notify();
            return false;
        }
        self.requests += 1;
        swap::is_past(cx);
        let (name, stop) = (self.open.clone(), Stop::default());
        let number = ink::begins(&self.files, &name, cx);
        let kept_before = said_by_the_person(&self.files, &name);
        self.running = Some(Running { agent: name.clone(), stop: stop.clone(), number, said: said.clone(), kept_before });
        self.stopped.remove(&name);
        events::tell_all(&[Event::Asked, Event::Thinking], cx);
        (self.problem, self.shows_why) = (None, false);
        self.last = None;
        self.pictures.clear();
        self.messages.scroll_to_bottom();
        self.see_themes(cx);
        self.see_places(cx);
        self.live.hold(&self.set, cx);
        let (files, tools, choices) = (self.files.clone(), self.tools.clone(), think::choices(cx));
        if let Some(view) = &mut self.view {
            view.history.push(chat::Shown { role: Role::Person, words: said.clone(), think: None, reply: None });
        }
        let job = move || async move {
            // Whoever looks sees at each moment what goes on, until this ends.
            let works = Arc::new(ink::moments().of_request(number, &name));
            match chat::inference_as(&files, &choices, &name, works.stand(Rank::Person, |_| {})) {
                Ok(inference) => chat::send_seen(&files, &tools, inference, &name, &said, &stop, Some(works)).await,
                Err(error) => Sent { reply: Err(error), steps: Vec::new() },
            }
        };
        work(cx, job, |page, sent, cx| page.ended(sent, cx));
        cx.spawn(async move |page, cx| {
            loop {
                cx.background_executor().timer(FOLLOW).await;
                let goes_on = page.update(cx, |page, cx| {
                    page.follow(cx);
                    // The clock of what goes on stands here and in the frame.
                    cx.notify();
                    cx.set_global(Working);
                    crate::follow::count_who_needs(cx);
                    page.running.as_ref().is_some_and(|running| running.number == number)
                });
                if !goes_on.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
        cx.notify();
        true
    }

    fn ended(&mut self, sent: Sent, cx: &mut Context<Self>) {
        let was_here = self.is_busy_here();
        let ran = self.running.take();
        let was_stopped = ran.as_ref().is_some_and(|running| running.stop.is_set());
        self.asking = None;
        events::tell(events::ending(sent.reply.is_ok(), was_stopped), cx);
        if let Some(running) = &ran {
            ink::ends(running.number, cx);
        }
        turn::look(cx);
        if let Some(project) = ran.as_ref().and_then(|ran| self.projects.get_mut(&ran.agent)) {
            project.is_stale = true;
        }
        // Kept by the agent's name, before anyone reads again: another may be the one shown.
        if let (Some(ran), Err(error)) = (ran, &sent.reply) {
            let (problem, why) = match error {
                Error::Unread(why) => (language(cx).say(word::CHAT_NOT_AN_AGENT).to_string(), Some(why.clone())),
                error => (language(cx).fill(word::CHAT_ENGINE_STOPPED, &[("problem", &error.to_string())]), None),
            };
            let was_kept = said_by_the_person(&self.files, &ran.agent) > ran.kept_before;
            self.stopped.insert(ran.agent, Stopped { problem, why, unsent: (!was_kept).then_some(ran.said) });
        }
        // The theme is shown from a turn of its own: it draws this page too.
        if let Some(picked) = self.picked_theme() {
            cx.defer(move |cx| show_theme(picked, cx));
        }
        cx.defer(crate::models::file::have_heard_kept);
        // What it remembers may have changed. (This page hears it too, and reads its files again.)
        cx.set_global(Changed);
        if !was_here {
            return;
        }
        self.problem = self.stopped.get(&self.open).map(|stopped| stopped.problem.clone());
        // Said in the moment in which it ended: nobody read that, so it is asked now.
        let missed = sent.reply.is_ok().then(|| missed(&self.files, &self.open)).flatten();
        if let Ok(reply) = &sent.reply {
            self.replied(reply, cx);
        }
        self.last = Some(sent);
        if let Some(missed) = missed {
            self.say_to_the_agent(missed, cx);
        }
        self.messages.scroll_to_bottom();
    }

    /// What the person said to the open agent and could not be kept, back in the box they typed it in:
    /// unless they have typed something else there.
    fn give_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_empty = self.said.read(cx).value().trim().is_empty();
        let Some(unsent) = self.stopped.get_mut(&self.open).filter(|_| is_empty).and_then(|stopped| stopped.unsent.take()) else { return };
        self.put_in_box(unsent, window, cx);
    }

    /// What the agent that works has done until now, read from its files: its messages and
    /// its folder. The model is asked nothing.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let Some(running) = self.running.as_ref().filter(|running| running.agent == self.open && !self.is_following) else { return };
        let (files, tools, name, number) = (self.files.clone(), self.tools.clone(), running.agent.clone(), running.number);
        self.is_following = true;
        self.live.hold(&self.set, cx);
        let job = move || async move { chat::view(&files, &tools, Arc::new(NotAsked), &name, "").await };
        work(cx, job, move |page, now: Result<View, Error>, cx| {
            page.is_following = false;
            let still_runs = page.is_busy_here() && page.running.as_ref().is_some_and(|running| running.number == number);
            // One that cannot be read now is read at the next look; the request says what is wrong.
            let (true, Ok(now)) = (still_runs, now) else { return };
            // The prompt's length and who answers stay as the last preview had them.
            let shown = match &page.view {
                Some(view) => View { inference: view.inference.clone(), length: view.length.clone(), holds: Holds { goal: now.holds.goal.clone(), open: now.holds.open.clone(), ..view.holds.clone() }, ..now },
                None => now,
            };
            // Someone who scrolled up to read is left there.
            let to_the_end = page.is_at_the_end();
            events::agent(page.view.as_ref(), &shown, true, cx);
            page.show(shown, to_the_end, cx);
        });
    }

    fn is_at_the_end(&self) -> bool {
        self.messages.max_offset().y + self.messages.offset().y < px(NEAR_THE_END)
    }

    /// End the request before its next step, and the command it waits for now: the work asked of the
    /// machine is let go of, and ends there (`sessions/work.rs`). What the person was asked is answered with no.
    fn stop(&mut self, cx: &mut Context<Self>) {
        if let Some(running) = &self.running {
            running.stop.now();
        }
        self.answer(self.asked, false, cx);
    }
}

impl HasBox for Page {
    const PAGE: &'static str = CHAT_PAGE;

    fn voice(&self) -> &Voice {
        &self.voice
    }

    fn voice_mut(&mut self) -> &mut Voice {
        &mut self.voice
    }

    fn said(&self) -> &Entity<TextareaState> {
        &self.said
    }

    fn say(&mut self, words: String, cx: &mut Context<Self>) -> bool {
        self.say_to_the_agent(words, cx)
    }

    fn mender(&self, _: &App) -> Option<Mender> {
        self.settings.is_connected().then(|| Mender { files: self.files.clone(), agent: self.open.clone(), server: self.settings.place().to_string() })
    }

    fn is_busy(&self) -> bool {
        self.running.is_some()
    }

    fn last_reply(&self) -> Option<String> {
        self.view.as_ref()?.history.last()?.reply.clone()
    }
}

/// How many messages of the person's an agent's chat keeps.
fn said_by_the_person(files: &Arc<dyn Store>, agent: &str) -> usize {
    files.messages(agent).unwrap_or_default().iter().filter(|message| message.role == Role::Person).count()
}

/// What the person said last, where the request had ended by then.
fn missed(files: &Arc<dyn Store>, agent: &str) -> Option<String> {
    let messages = files.messages(agent).ok()?;
    let ended = messages.iter().rposition(|message| message.role == Role::Ended)?;
    messages[ended..].iter().rev().find(|message| message.role == Role::Person).map(|message| message.words.clone())
}

/// How far from their end the messages still follow the last one, in px: a line or two.
const NEAR_THE_END: f32 = 48.;

/// The page shown is the chat's own, not one that holds a chat too (the gallery, a pane).
fn is_on_its_page(cx: &App) -> bool {
    cx.try_global::<view::CurrentSource>().is_some_and(|source| &*source.0.name == CHAT_PAGE)
}

/// Stands in for the model where nothing is asked of it: an agent's files are only read.
struct NotAsked;

impl Inference for NotAsked {
    fn ask<'a>(&'a self, _prompt: &'a str, _picture: Option<&'a Picture>) -> Asked<'a, Result<String, Error>> {
        Box::pin(async { Err(Error::Model("nothing is asked while an agent is only looked at".into())) })
    }

    fn about(&self) -> Vec<(String, String)> {
        Vec::new()
    }
}

/// The themes the app's state holds and the one it shows, for the theme tools over these.
pub(crate) fn see_themes(seen: &Mutex<Themes>, cx: &App) {
    let Some(CurrentLook(look)) = cx.try_global::<CurrentLook>() else { return };
    let themes = look.themes.iter().map(|theme| (theme.name.clone(), theme.variations().into_iter().map(str::to_string).collect())).collect();
    let current = (look.current().name.clone(), look.variation_name().to_string());
    if let Ok(mut kept) = seen.lock() {
        *kept = Themes { themes, current, picked: false, closed: closed_to_agents() };
    }
}

/// A theme the model picked over these, to be shown (`show_theme`); none when it picked none.
pub(crate) fn picked_theme(seen: &Mutex<Themes>) -> Option<(String, String)> {
    let mut themes = seen.lock().ok()?;
    std::mem::take(&mut themes.picked).then(|| themes.current.clone())
}

/// Why an agent picks no theme by itself: the person has it ask them, or not do it. The same tool as
/// `app.call(set_preferences, …)` calls keeps the pick, so the same mark is over both.
fn closed_to_agents() -> Option<String> {
    match may::in_force().of("set_preferences") {
        May::Open => None,
        May::Asks => Some("The person wants to be asked before the theme is changed. Call app.call(set_preferences, theme: <its name>), and they are asked.".to_string()),
        May::Person => Some("The person changes the theme themself, and lets no agent do it. Say which one you would pick.".to_string()),
    }
}

/// A theme the model picked is shown as a press would show it, so it is kept and stays at the next start.
pub(crate) fn show_theme((theme, variation): (String, String), cx: &mut App) {
    // (Closed since the agent began.)
    if closed_to_agents().is_some() {
        return;
    }
    ink::pick(serde_json::json!({ "theme": theme, "variation": variation }), cx);
}

/// The tools an agent may name; and their reply, live pieces and canvas, which may show the app's elements.
pub fn toolbox(themes: Arc<Mutex<Themes>>, desk: &chat::Desk, pieces: &Arc<chat::live::Pieces>, canvases: &Arc<chat::canvas::Canvases>) -> Toolbox {
    let mut tools = chat::toolbox(themes, desk);
    tools.made.push(Made { name: "reply".into(), make: Arc::new(|spec| genui::tool(spec).into()) });
    // Before the one that draws nothing: the first of a name is taken.
    tools.made.insert(0, pieces.made());
    tools.made.insert(0, canvases.made(desk));
    tools
}

/// Take what an agent's tools ask of the app, one at a time, until the page is gone.
async fn take_wishes(page: WeakEntity<Page>, mut wishes: mpsc::UnboundedReceiver<Request>, window: AnyWindowHandle, cx: &mut AsyncApp) {
    while let Ok(Request { wish, mut answer, .. }) = wishes.recv().await {
        // Asked for behind another that took long, and stopped meanwhile.
        if answer.is_let_go() {
            continue;
        }
        // In a browser the agent runs in the page, and can ask while the app is drawing (`work`).
        cx.background_executor().timer(Duration::ZERO).await;
        // A theme picked before this is shown first, so that a picture shows it.
        let Ok(picked) = page.update(cx, |page, _| page.picked_theme()) else { return };
        if let Some(picked) = picked {
            cx.update(|cx| show_theme(picked, cx));
        }
        // (The page gone, nobody can say yes.)
        let ask = async |question, cx: &mut AsyncApp| asked(&page, question, cx).await.unwrap_or(false);
        let Ok(running) = page.update(cx, |page, _| page.running.as_ref().map(|running| (running.agent.clone(), running.number))) else { return };
        let (agent, request) = running.unwrap_or_default();
        let who = Who::Chat { agent, request };
        let said = desk::fulfil(&wish, &who, &mut answer, ask, Some(window), cx).await;
        let seen = said.as_ref().ok().and_then(|said| said.picture.as_ref()).and_then(shown);
        let told = page.update(cx, |page, cx| {
            page.see_themes(cx);
            if page.is_busy_here() {
                page.pictures.extend(seen);
            }
            page.follow(cx);
            cx.notify();
        });
        answer.give(said);
        if told.is_err() {
            return;
        }
    }
}

/// Ask the person, on the chat's page, and wait for their answer. An error: the page is gone.
async fn asked(page: &WeakEntity<Page>, question: Question, cx: &mut AsyncApp) -> Result<bool, ()> {
    let (answer, waited) = oneshot::channel();
    page.update(cx, |page, cx| page.ask_the_person(question, answer, cx)).map_err(|_| ())?;
    // The question is on the chat's page: another page shown would hide it.
    cx.update(|cx| {
        if &*cx.global::<view::CurrentSource>().0.name == CHAT_PAGE {
            return;
        }
        let Ok(chat) = cx.global::<view::CurrentUi>().ui.page(CHAT_PAGE).cloned() else { return };
        cx.set_global(view::Asked(Some(chat)));
        if let Err(problem) = crate::reload(cx) {
            crate::report(&format!("the chat could not be shown: {problem}"));
        }
    });
    // Let go of without an answer (the request ended), it is a no.
    Ok(waited.await.unwrap_or(false))
}

/// A picture the model was sent, for the page to show too.
fn shown(picture: &Picture) -> Option<Arc<Image>> {
    let png = picture.address.strip_prefix("data:image/png;base64,")?;
    Some(Arc::new(Image::from_bytes(ImageFormat::Png, BASE64_STANDARD.decode(png).ok()?)))
}

// (GPUI brings its test window only on a computer.)
#[cfg(all(test, not(target_family = "wasm")))]
pub(crate) mod tests;

#[cfg(all(test, not(target_family = "wasm")))]
mod project_tests;

#[cfg(all(test, not(target_family = "wasm")))]
mod side_tests;
