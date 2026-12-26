//! ink.rs: what the chat page and the Agents page share: what they are drawn with (`Ink`), the files
//! both read and change (`files`), work done off the page (`work`), and what one tells the other.
//!
//! ```text
//! the Agents page ── writes agents/{name}/… ──► Changed ──► the chat page reads the agents again
//! the Agents page ── Chat with it ──► ChatWith(name) ─────► the chat page opens that agent
//! the chat page ──── a request ended ──► Changed ─────────► the Agents page reads them again
//! ```

#[cfg(not(target_family = "wasm"))]
use std::collections::BTreeMap;
use std::future::Future;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use dry_core::id;
use chat::quest::moment::Moments;
use dry_core::ui::{Icon, Language, Word, icon, word};
use engine::Store;
use gpui::{
    AnyElement, App, Context, Div, Global, Hsla, InteractiveElement as _, IntoElement, ParentElement, Pixels, SharedString, Styled, div, px, relative,
};
#[cfg(not(target_family = "wasm"))]
use gpui::AppContext as _;
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{Sizable, h_flex, v_flex};
use serde_json::Value;

use crate::bridge::{CurrentLook, hsla};
use crate::models::think;
use crate::running::{Running, State};
use crate::sessions;
use crate::text::{self, InStyle as _, TextStyle, sign};

/// Set when a file of an agent was changed: whoever shows one reads it again.
pub struct Changed;
impl Global for Changed {}

/// The agent the person asked to talk with, on another page.
pub struct ChatWith(pub String);
impl Global for ChatWith {}

/// Set when an agent begins or ends its answer to a request: whoever shows one looks again.
pub struct Working;
impl Global for Working {}

/// A request that is answered now: its number, the agent that answers it, and where that one is kept.
struct AtWork {
    request: usize,
    agent: String,
    files: Arc<dyn Store>,
    /// The tool it wants a yes for, while the person is asked.
    asks: Option<String>,
    /// The model it asks, by its short name: the agent's own, or the app's.
    model: Option<String>,
}

/// All of them: each pane may have one, and two may be the same agent's. Beside the app and not in it, since
/// whoever takes an agent away has only the store: it is not taken away meanwhile.
static AT_WORK: Mutex<Vec<AtWork>> = Mutex::new(Vec::new());

fn all_at_work() -> MutexGuard<'static, Vec<AtWork>> {
    AT_WORK.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The agents kept in `files` that answer a request now.
pub fn at_work(files: &Arc<dyn Store>) -> Vec<String> {
    all_at_work().iter().filter(|one| Arc::ptr_eq(&one.files, files)).map(|one| one.agent.clone()).collect()
}

/// What goes on in each request that is answered now, by its number.
pub fn moments() -> &'static Moments {
    static MOMENTS: OnceLock<Moments> = OnceLock::new();
    MOMENTS.get_or_init(Moments::default)
}

/// This request waits for the person's yes to this tool, or no longer does.
pub fn asks(request: usize, tool: Option<String>, cx: &mut App) {
    all_at_work().iter_mut().filter(|one| one.request == request).for_each(|one| one.asks = tool.clone());
    cx.set_global(Working);
}

/// The chats that answer now, as the frame's list has them.
pub fn running(say: &'static Language) -> Vec<Running> {
    running_of(say, |_| true)
}

/// Those of them whose agents are kept with this state.
pub fn running_in(store: &dyn crate::store::Store, say: &'static Language) -> Vec<Running> {
    store.agents().map_or_else(|_| Vec::new(), |files| running_of(say, |one| Arc::ptr_eq(&one.files, &files)))
}

fn running_of(say: &'static Language, is_of_them: impl Fn(&AtWork) -> bool) -> Vec<Running> {
    let of = |one: &AtWork| {
        let moment = moments().request(one.request);
        let needs = one.asks.is_some() || moment.as_ref().is_some_and(crate::moments::is_quiet);
        let doing = match (&one.asks, moment) {
            (Some(tool), _) => say.fill(word::RUNNING_ASKS, &[("what", tool)]),
            (None, Some(moment)) => crate::moments::now(&moment, one.model.as_deref(), say),
            (None, None) => say.say(word::QUESTS_GETS_READY).to_string(),
        };
        Running {
            id: format!("chat-{}", one.request),
            name: if one.agent == chat::agents::FIRST { say.say(word::RUNNING_CHAT).to_string() } else { one.agent.clone() },
            what: "chat".to_string(),
            place: String::new(),
            state: if needs { State::NeedsYou } else { State::Working },
            doing,
            page: "chat",
            changed: None,
            number: one.request as u32,
            is_open: false,
        }
    };
    all_at_work().iter().filter(|one| is_of_them(one)).map(of).collect()
}

/// The model this request is answered by.
pub fn model_of(request: usize) -> Option<String> {
    all_at_work().iter().find(|one| one.request == request)?.model.clone()
}

/// This request is answered still.
pub fn goes_on(request: usize) -> bool {
    all_at_work().iter().any(|one| one.request == request)
}

/// This agent begins its answer to a request. Gives the request's number, by which it ends: in all of the
/// app no other has it, and none has 0.
pub fn begins(files: &Arc<dyn Store>, agent: &str, cx: &mut App) -> usize {
    static LAST: AtomicUsize = AtomicUsize::new(0);
    let request = LAST.fetch_add(1, Ordering::Relaxed) + 1;
    // (As `Among::of` picks: the agent's own model, or the app's where that one cannot be asked.)
    let model = Some(think::choices(cx).choose(crate::models::chip::pin_of(agent).as_deref(), None).name).filter(|name| !name.is_empty());
    all_at_work().push(AtWork { request, agent: agent.to_string(), files: files.clone(), asks: None, model });
    sessions::work::begins(request, cx);
    cx.set_global(Working);
    request
}

/// This request has ended, and no other with it: what it held, its place, the yes given to it and
/// the servers of the person's tools that were started for it, goes too.
pub fn ends(request: usize, cx: &mut App) {
    let over = {
        let mut at_work = all_at_work();
        let over = at_work.iter().find(|one| one.request == request).map(|one| one.agent.clone());
        at_work.retain(|one| one.request != request);
        over.filter(|agent| !at_work.iter().any(|one| one.agent == *agent))
    };
    if let Some(agent) = over {
        crate::tools::own::end(&agent);
    }
    sessions::work::ends(request, cx);
    cx.set_global(Working);
}

/// Where the agents are kept: one for the whole app, so that every page reads what another wrote.
#[cfg(not(target_family = "wasm"))]
pub fn files() -> Arc<dyn Store> {
    files_in(&crate::state::folder())
}

#[cfg(target_family = "wasm")]
pub fn files() -> Arc<dyn Store> {
    static KEPT: OnceLock<Arc<dyn Store>> = OnceLock::new();
    KEPT.get_or_init(chat::kept).clone()
}

/// Those of the state in this folder, opened once for all of the app.
#[cfg(not(target_family = "wasm"))]
pub fn files_in(folder: &std::path::Path) -> Arc<dyn Store> {
    static KEPT: Mutex<BTreeMap<std::path::PathBuf, Arc<dyn Store>>> = Mutex::new(BTreeMap::new());
    let whole = std::path::absolute(folder).unwrap_or_else(|_| folder.to_path_buf());
    KEPT.lock().unwrap_or_else(PoisonError::into_inner).entry(whole).or_insert_with(|| chat::kept_beside(folder.join("chat"), crate::store::personal::of(folder))).clone()
}

/// The first line that says anything, with `…` when there is more.
pub fn first_line(words: &str) -> String {
    let mut lines = words.lines().map(str::trim).filter(|line| !line.is_empty());
    let first = lines.next().unwrap_or_default();
    if lines.next().is_some() { format!("{first} …") } else { first.to_string() }
}

/// The language the app speaks now.
pub fn language(cx: &App) -> &'static Language {
    cx.global::<CurrentLook>().0.language
}

/// Give a box (of one line, of several, or an editor) the hint it has now. A box is made once and outlives the
/// language it was made in, so whoever draws it says its hint each time.
macro_rules! hint {
    ($state:expr, $hint:expr, $window:ident, $cx:ident) => {{
        let (state, hint) = (&$state, gpui::SharedString::from($hint));
        if state.read($cx).presentation().placeholder() != &hint {
            state.update($cx, |state, cx| state.set_placeholder(hint, $window, cx));
        }
    }};
}
pub(crate) use hint;

/// Keep one of the person's picks (a theme, a page) as a press keeps it, by set_preferences, and show it.
pub fn pick(with: Value, cx: &mut App) {
    keep("set_preferences", with, cx);
}

/// The same, by any tool that keeps what the person chose.
pub fn keep(tool: &str, with: Value, cx: &mut App) {
    if let Err(problem) = try_keep(tool, with, cx) {
        crate::report(&format!("{tool}: {problem}"));
    }
}

/// The same, for who says the refusal to the person.
pub fn try_keep(tool: &str, with: Value, cx: &mut App) -> Result<(), String> {
    let picks = (tool.to_string(), with);
    crate::with_store(cx, |store| crate::tools::call(store, &picks.0, picks.1.clone())).and_then(|said| said)?;
    crate::show_change(&picks, cx)
}

/// Work that waits for a server and belongs to no page, as `work`.
pub fn work_beside<T, F>(cx: &mut App, job: impl FnOnce() -> F + Send + 'static, done: impl FnOnce(T, &mut App) + 'static)
where
    T: Send + 'static,
    F: Future<Output = T> + 'static,
{
    #[cfg(not(target_family = "wasm"))]
    let waited = cx.background_executor().spawn(async move { pollster::block_on(job()) });
    #[cfg(target_family = "wasm")]
    let waited = job();
    cx.spawn(async move |cx| {
        let result = waited.await;
        cx.background_executor().timer(Duration::ZERO).await;
        cx.update(|cx| done(result, cx));
    })
    .detach();
}

/// Work that waits for the model: on this Mac on a background thread, in a browser in the page
/// (it awaits the page's fetch). `done` runs on the page once it is over, and the page is drawn again.
pub fn work<V, T, F>(cx: &mut Context<V>, job: impl FnOnce() -> F + Send + 'static, done: impl FnOnce(&mut V, T, &mut Context<V>) + 'static)
where
    V: 'static,
    T: Send + 'static,
    F: Future<Output = T> + 'static,
{
    #[cfg(not(target_family = "wasm"))]
    let waited = cx.background_spawn(async move { pollster::block_on(job()) });
    #[cfg(target_family = "wasm")]
    let waited = job();
    cx.spawn(async move |page, cx| {
        let result = waited.await;
        // In a browser the page's fetch can wake this while the app is busy drawing; a timer of
        // no length lets that finish, so the page is changed from a turn of its own.
        cx.background_executor().timer(Duration::ZERO).await;
        let _ = page.update(cx, |page, cx| {
            done(page, result, cx);
            cx.notify();
        });
    })
    .detach();
}

/// What the two pages are drawn with, read from the theme at each drawing, so it looks as the rest of
/// the app does; and the language it speaks.
#[derive(Clone)]
pub struct Ink {
    pub say: &'static Language,
    /// The text styles (`text.rs`).
    pub small: TextStyle,
    pub note: TextStyle,
    pub note_code: TextStyle,
    pub label: TextStyle,
    pub heading: TextStyle,
    pub section: TextStyle,
    pub code: TextStyle,
    pub ink: Hsla,
    pub soft: Hsla,
    pub line: Hsla,
    pub back: Hsla,
    pub panel: Hsla,
    pub accent: Hsla,
    /// What is alive: the caret, a waveform, the step that goes on.
    pub alive: Hsla,
    /// The edge of a box to type in.
    pub edge: Hsla,
    pub quiet: Hsla,
    pub warn: Hsla,
    /// What needs the person's attention, and what is done.
    pub attention: Hsla,
    pub done: Hsla,
    /// A panel's own ground, the wash of what the pointer is on, and of what is picked.
    pub surface: Hsla,
    pub hover: Hsla,
    pub picked: Hsla,
    /// Padding, and the space between things, small to large.
    pub inset: [Pixels; 3],
    pub gap: [Pixels; 3],
    pub round: Pixels,
}

impl Ink {
    pub fn of(cx: &App) -> Ink {
        let look = &cx.global::<CurrentLook>().0;
        let colour = |token| hsla(look.color(token));
        let size = |token| px(look.size(token));
        let words = |named| TextStyle::read(named, look);
        Ink {
            say: look.language,
            small: words(text::SMALL),
            note: words(text::NOTE),
            note_code: words(text::NOTE_CODE),
            label: words(text::LABEL),
            heading: words(text::HEADING),
            section: words(text::SECTION),
            code: TextStyle::code(look),
            ink: colour(id::COLOR_TEXT_PRIMARY),
            soft: colour(id::COLOR_TEXT_SECONDARY),
            line: colour(id::COLOR_BORDER),
            back: colour(id::COLOR_BACKGROUND_BODY),
            panel: colour(id::COLOR_BACKGROUND_MUTED),
            accent: colour(id::COLOR_ACCENT),
            alive: colour(id::COLOR_GLOW),
            edge: colour(id::COLOR_BORDER_CONTROL),
            quiet: colour(id::COLOR_BACKGROUND_MUTED),
            warn: colour(id::COLOR_ERROR),
            attention: colour(id::COLOR_WARNING),
            done: colour(id::COLOR_SUCCESS),
            surface: colour(id::COLOR_BACKGROUND_SURFACE),
            hover: colour(id::COLOR_OVERLAY_HOVER),
            picked: colour(id::COLOR_ACCENT_MUTED),
            inset: [size(id::SPACE_INSET_SM), size(id::SPACE_INSET_MD), size(id::SPACE_INSET_LG)],
            gap: [size(id::SPACE_GAP_SM), size(id::SPACE_GAP_MD), size(id::SPACE_GAP_LG)],
            round: size(id::RADIUS_MD),
        }
    }

    pub fn pill(&self, text: impl Into<SharedString>) -> Div {
        div().px(self.inset[0]).rounded_full().py(px(2.)).bg(self.quiet).text_color(self.soft).in_style(&self.note_code).truncate().child(text.into())
    }

    pub fn note(&self, text: impl Into<SharedString>) -> Div {
        div().flex_shrink_0().in_style(&self.note).text_color(self.soft).child(text.into())
    }

    /// One of the app's words, quietly.
    pub fn hint(&self, word: Word) -> Div {
        self.note(self.say.say(word))
    }

    /// What stands over a group of rows or lines.
    pub fn heading(&self, text: impl Into<SharedString>) -> Div {
        div().flex_shrink_0().in_style(&self.label).child(text.into())
    }

    pub fn code(&self, text: impl Into<SharedString>) -> Div {
        div().flex_shrink_0().in_style(&self.code).child(text.into())
    }

    /// What stands together, on its own ground.
    pub fn panel(&self) -> Div {
        v_flex().gap(self.gap[1]).p(self.inset[2]).rounded(self.round).border_1().border_color(self.line).bg(self.panel)
    }

    /// The button that opens and closes what few need, and beside it what that is.
    pub fn behind(&self, fold: Button, about: Word) -> Div {
        h_flex().w_full().gap(self.gap[1]).child(fold).child(self.hint(about).flex_1().min_w_0())
    }

    /// The button that opens and closes a part.
    pub fn fold(&self, id: &'static str, says: Word, is_open: bool) -> Button {
        Button::new(id).debug_selector(|| id.into()).icon(sign(if is_open { icon::OPEN } else { icon::CLOSED })).label(self.say.say(says)).small().ghost()
    }

    /// A prompt, one line a row: a section's title in the accent, a hint soft.
    pub fn prompt_lines(&self, text: &str) -> Vec<AnyElement> {
        let line = |line: &str| {
            // (A line with no words still takes a line's height.)
            let row = self.code(if line.is_empty() { " ".to_string() } else { line.to_string() });
            match line {
                line if line.starts_with("# ") => row.text_color(self.accent).in_style(&self.code.clone().bold()),
                line if line.starts_with("<!--") => row.text_color(self.soft),
                _ => row,
            }
            .into_any_element()
        };
        text.lines().map(line).collect()
    }

    pub fn table(&self, rows: Vec<(String, String)>) -> AnyElement {
        let row = |(what, value): (String, String)| {
            h_flex()
                .flex_shrink_0()
                .flex_wrap()
                .gap_x(self.gap[2])
                .py(self.gap[0])
                .border_b_1()
                .border_color(self.line)
                .child(self.code(what).w(relative(0.3)).min_w_0())
                .child(div().flex_1().min_w_0().in_style(&self.small).child(value))
        };
        v_flex().flex_shrink_0().children(rows.into_iter().map(row)).into_any_element()
    }

    /// A box as tall as a line of a page's words, so what is in it stands level with the first.
    pub fn level(&self) -> Div {
        h_flex().flex_none().h_6().w_5().justify_center()
    }

    /// A small mark, before or after words, as high as a line of them.
    pub fn icon(&self, icon: Icon, colour: Hsla) -> Div {
        div().flex_none().text_color(colour).child(sign(icon).small())
    }
}
