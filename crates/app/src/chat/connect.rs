//! connect.rs: the card that connects a model: which kind of API, at which address, with which key if
//! it asks for one, and which of the server's own models. It stands on the chat's first screen until a
//! model is connected, and on the settings screen, with how the model answers under it.
//!
//! ```text
//! typed ── Find its models ──► the server's list ── one is picked ──► settings.md, without the key
//!                                    │                          └──► Held, in memory, with the key
//!                                    └── or why there is none, in words (`explained`)
//! ```
//!
//! Nothing is asked of a network before that press. The key is in memory (`Held`) and in the requests
//! to the server it was typed for; another address typed is asked without it. On a computer the person
//! may have it kept in the system's own store of passwords (on a Mac, the keychain: `kept_key.rs`). A
//! browser page does not offer that: all the pages of one site share its storage, and any of them
//! could read it.

use std::sync::Arc;

use chat::{CONTEXTS, Listed, REASONING, Settings};
use dry_core::ui::{Language, Word, word};
use engine::Store;
use engine::inference::address::is_here;
use engine::inference::key::Key;
use engine::inference::local::{Api, tidy};
use engine::inference::trouble::Trouble;
use gpui::prelude::FluentBuilder;
use gpui::{App, AppContext, Context, Div, Entity, EventEmitter, Global, IntoElement, ParentElement, Render, SharedString, Styled, Window};
use gpui_component::button::{Button, ButtonVariants};
#[cfg(not(target_family = "wasm"))]
use gpui_component::checkbox::Checkbox;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::select::{SearchableVec, Select, SelectEvent, SelectState};
use gpui_component::{Disableable, IndexPath, Sizable, h_flex, v_flex};

use super::PAUSE;
use super::ink::{Changed, Ink, language, work};
#[cfg(not(target_family = "wasm"))]
use super::kept_key;

/// The key the person gave, and the server it is for. In memory only; every page that asks the model
/// takes it from here.
pub(super) struct Held {
    pub base: String,
    pub key: Key,
}
impl Global for Held {}

/// The settings as they are kept, with the key when it is held.
pub fn settings(files: &Arc<dyn Store>, cx: &App) -> Settings {
    let kept = chat::settings(files).unwrap_or_default();
    let key = cx.try_global::<Held>().filter(|held| kept.needs_key && held.base == kept.base).map(|held| held.key.clone());
    Settings { key: key.unwrap_or_default(), ..kept }
}

/// Said when a setting was changed or a model connected: the settings as they are now.
pub struct NowSet(pub Settings);

/// How far the search for the server's models has come.
enum Look {
    NotYet,
    Asking,
    /// The models that are there, to pick from.
    Found(Vec<Listed>),
    Failed(Trouble),
}

pub struct Connect {
    files: Arc<dyn Store>,
    /// As they are kept: what the agents ask with.
    pub(super) settings: Settings,
    /// What the server was last asked with; kept once one of its models is picked.
    pub(super) asked: Settings,
    api: Api,
    base: Entity<InputState>,
    key: Entity<InputState>,
    /// Keep the key in the system's store of passwords.
    #[cfg_attr(target_family = "wasm", allow(dead_code))]
    pub(super) keeps_key: bool,
    model: Entity<SelectState<SearchableVec<SharedString>>>,
    temperature: Entity<InputState>,
    max_tokens: Entity<InputState>,
    context: Entity<SelectState<Vec<&'static str>>>,
    look: Look,
    /// Each search's number: what an earlier one finds is let go.
    searches: usize,
    /// The list to pick from is not yet as `look` has it: that takes the window, which drawing has.
    fills_list: bool,
    /// The key typed is held now, and leaves the box at the next drawing.
    pub(super) empties_key: bool,
    pub(super) problem: Option<String>,
    /// Each keystroke's number, as on the chat's page.
    typed: usize,
    /// On the settings screen: how the model answers stands under it.
    pub is_whole: bool,
}

impl EventEmitter<NowSet> for Connect {}

impl Connect {
    pub fn new(files: Arc<dyn Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let kept = settings(&files, cx);
        let say = language(cx);
        let base = cx.new(|cx| InputState::new(window, cx).placeholder(say.say(word::CONNECT_ADDRESS_HINT)).default_value(kept.base.clone()));
        let key = cx.new(|cx| InputState::new(window, cx).masked(true).placeholder(say.say(word::CONNECT_KEY_HINT)));
        for input in [&base, &key] {
            cx.subscribe(input, |card: &mut Connect, _, event: &InputEvent, cx| match event {
                InputEvent::PressEnter { .. } => card.search(cx),
                // What is said under the boxes depends on the address.
                InputEvent::Change => cx.notify(),
                _ => {}
            })
            .detach();
        }
        let answers = |value: String, window: &mut Window, cx: &mut Context<Self>| {
            let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
            cx.subscribe(&input, |card: &mut Connect, _, event: &InputEvent, cx| match event {
                InputEvent::Change => card.once_typed(cx),
                InputEvent::Blur | InputEvent::PressEnter { .. } => card.answers_typed(cx),
                InputEvent::Focus => {}
            })
            .detach();
            input
        };
        let model = cx.new(|cx| SelectState::new(SearchableVec::new(Vec::<SharedString>::new()), None, window, cx).searchable(true));
        cx.subscribe(&model, |card: &mut Connect, _, event: &SelectEvent<SearchableVec<SharedString>>, cx| {
            let SelectEvent::Confirm(Some(name)) = event else { return };
            let Look::Found(models) = &card.look else { return };
            if let Some(model) = models.iter().find(|model| model.name == name.as_ref()).cloned() {
                card.pick(model, cx);
            }
        })
        .detach();
        let names: Vec<&'static str> = CONTEXTS.iter().map(|(name, _)| *name).collect();
        let at = names.iter().position(|name| *name == kept.context).unwrap_or(1);
        let context = cx.new(|cx| SelectState::new(names, Some(IndexPath::default().row(at)), window, cx));
        cx.subscribe(&context, |card: &mut Connect, _, event: &SelectEvent<Vec<&'static str>>, cx| {
            if let SelectEvent::Confirm(Some(name)) = event {
                card.change(cx, |settings| settings.context = name.to_string());
            }
        })
        .detach();
        #[cfg(not(target_family = "wasm"))]
        kept_key::read(&kept, cx);
        Connect {
            files,
            asked: kept.clone(),
            api: kept.api(),
            base,
            key,
            keeps_key: false,
            model,
            temperature: answers(kept.temperature.clone(), window, cx),
            max_tokens: answers(kept.max_tokens.to_string(), window, cx),
            context,
            settings: kept,
            look: Look::NotYet,
            searches: 0,
            fills_list: false,
            empties_key: false,
            problem: None,
            typed: 0,
            is_whole: false,
        }
    }

    pub fn settings(&self) -> Settings {
        self.settings.clone()
    }

    /// The settings screen was opened: the connected server's models are listed.
    pub fn opened(&mut self, cx: &mut Context<Self>) {
        if self.settings.is_connected() {
            self.search(cx);
        }
    }

    // ── Finding the models ───────────────────────────────────────────────

    /// What is typed, to ask with. The key that is held goes along only to the server it was given for.
    fn typed(&self, cx: &App) -> Result<Settings, String> {
        let base = tidy(&self.base.read(cx).value());
        let typed = Key::of(&self.key.read(cx).value()).map_err(|_| language(cx).say(word::CONNECT_NOT_A_KEY).to_string())?;
        Ok(to_ask(&self.settings, self.api, base, typed))
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        // A browser tells of Enter twice: as a key, and as a line typed.
        if matches!(self.look, Look::Asking) {
            return;
        }
        self.problem = None;
        self.searches += 1;
        let search = self.searches;
        match self.typed(cx) {
            Ok(typed) => self.asked = typed,
            Err(problem) => {
                self.look = Look::NotYet;
                self.problem = Some(problem);
                return cx.notify();
            }
        }
        self.look = Look::Asking;
        let asked = self.asked.clone();
        work(cx, move || async move { chat::models(&asked).await }, move |card, listed, cx| {
            if card.searches == search {
                card.listed(listed, cx);
            }
        });
        cx.notify();
    }

    /// The model that was asked until now is picked again when the server still has it, and one that is
    /// the only one is picked too.
    fn listed(&mut self, listed: Result<Vec<Listed>, Trouble>, cx: &mut Context<Self>) {
        let models = match listed {
            Ok(models) => models,
            Err(trouble) => return self.look = Look::Failed(trouble),
        };
        let is_same = self.asked.base == self.settings.base;
        let again = models.iter().find(|model| is_same && model.name == self.settings.model).or(models.first().filter(|_| models.len() == 1)).cloned();
        self.look = Look::Found(models);
        self.fills_list = true;
        if let Some(model) = again {
            self.pick(model, cx);
        }
    }

    fn pick(&mut self, model: Listed, cx: &mut Context<Self>) {
        let Listed { name, makes } = model;
        #[cfg(not(target_family = "wasm"))]
        if let Some(left) = server_left(&self.settings, &self.asked) {
            kept_key::forget(left, cx);
        }
        self.settings = Settings { model: name, sees_pictures: makes.sees_pictures, makes_pictures: makes.pictures, ..self.asked.clone() };
        cx.set_global(Held { base: self.settings.base.clone(), key: self.settings.key.clone() });
        self.empties_key = true;
        #[cfg(not(target_family = "wasm"))]
        kept_key::keep_or_not(self, cx);
        self.keep(cx);
    }

    /// Forget the server, its model and its key.
    fn disconnect(&mut self, cx: &mut Context<Self>) {
        #[cfg(not(target_family = "wasm"))]
        if let Some(left) = server_left(&self.settings, &Settings::default()) {
            kept_key::forget(left, cx);
        }
        self.settings = Settings { base: String::new(), model: String::new(), sees_pictures: false, makes_pictures: false, needs_key: false, key: Key::default(), ..self.settings.clone() };
        self.asked = self.settings.clone();
        self.keeps_key = false;
        self.look = Look::NotYet;
        self.searches += 1;
        self.empties_key = true;
        cx.set_global(Held { base: String::new(), key: Key::default() });
        self.keep(cx);
    }

    // ── How it answers ───────────────────────────────────────────────────

    fn change(&mut self, cx: &mut Context<Self>, change: impl Fn(&mut Settings)) {
        change(&mut self.settings);
        change(&mut self.asked);
        self.keep(cx);
    }

    fn keep(&mut self, cx: &mut Context<Self>) {
        self.problem = chat::save_settings(&self.files, &self.settings).err().map(|error| error.to_string());
        cx.emit(NowSet(self.settings.clone()));
        cx.set_global(Changed);
        cx.notify();
    }

    /// Once typing pauses, what the boxes hold by then is kept.
    fn once_typed(&mut self, cx: &mut Context<Self>) {
        self.typed += 1;
        let typed = self.typed;
        cx.spawn(async move |card, cx| {
            cx.background_executor().timer(PAUSE).await;
            // The card is gone only when the window is.
            let _ = card.update(cx, |card, cx| {
                if card.typed == typed {
                    card.answers_typed(cx);
                }
            });
        })
        .detach();
    }

    fn answers_typed(&mut self, cx: &mut Context<Self>) {
        let temperature = self.temperature.read(cx).value().trim().to_string();
        let Ok(most) = self.max_tokens.read(cx).value().trim().parse::<u32>() else {
            self.problem = Some(language(cx).say(word::CHAT_NOT_A_NUMBER).into());
            return cx.notify();
        };
        if (&temperature, most) != (&self.settings.temperature, self.settings.max_tokens) {
            self.change(cx, |settings| (settings.temperature, settings.max_tokens) = (temperature.clone(), most));
        }
    }

    // ── Drawn ────────────────────────────────────────────────────────────

    /// The two changes a drawing makes for what happened outside one, as they take the window.
    fn catch_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Look::Found(models) = &self.look
            && std::mem::take(&mut self.fills_list)
        {
            let picked = models.iter().position(|model| model.name == self.settings.model).map(|at| IndexPath::default().row(at));
            let names: Vec<SharedString> = models.iter().map(|model| model.name.clone().into()).collect();
            self.model.update(cx, |model, cx| {
                model.set_items(SearchableVec::new(names), window, cx);
                model.set_selected_index(picked, window, cx);
            });
        }
        if std::mem::take(&mut self.empties_key) {
            let hint = language(cx).say(if self.settings.key.is_set() { word::CONNECT_KEY_IS_SET } else { word::CONNECT_KEY_HINT });
            self.key.update(cx, |key, cx| {
                key.set_value("", window, cx);
                key.set_placeholder(hint, window, cx);
            });
        }
    }

    fn card(&self, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let api = Api::ALL.map(|api| {
            let label = match api {
                Api::Chat => word::CONNECT_CHAT_API,
                Api::Messages => word::CONNECT_MESSAGES_API,
            };
            let button = Button::new(api.name()).label(ink.say.say(label)).small().on_click(cx.listener(move |card, _, _, cx| {
                card.api = api;
                cx.notify();
            }));
            if api == self.api { button.primary() } else { button.ghost() }
        });
        let is_asking = matches!(self.look, Look::Asking);
        let search = Button::new("find-models").label(ink.say.say(word::CONNECT_FIND)).primary().disabled(is_asking).on_click(cx.listener(|card, _, _, cx| card.search(cx)));
        let has_server = !self.settings.base.is_empty();
        let disconnect = Button::new("disconnect").label(ink.say.say(word::CONNECT_DISCONNECT)).ghost().on_click(cx.listener(|card, _, _, cx| card.disconnect(cx)));
        ink.card(word::CONNECT_TITLE)
            .child(ink.hint(word::CONNECT_ABOUT))
            .child(ink.hint(word::CONNECT_KIND))
            .child(h_flex().flex_wrap().gap(ink.gap[0]).children(api))
            .child(ink.note(ink.say.fill(word::CONNECT_ABOUT_KIND, &[("path", self.api.path())])))
            .child(ink.hint(word::CONNECT_ADDRESS))
            .child(Input::new(&self.base))
            .children(before_asking(&tidy(&self.base.read(cx).value()), ink))
            .child(ink.hint(word::CONNECT_KEY))
            .child(Input::new(&self.key))
            .children(self.where_the_key_stays(ink, cx))
            .child(h_flex().flex_wrap().gap(ink.gap[1]).child(search).when(has_server, |row| row.child(disconnect)))
            .children(self.how_it_stands(ink))
            .when(matches!(self.look, Look::Found(_)), |card| card.child(Select::new(&self.model).placeholder(ink.say.say(word::CONNECT_PICK)).search_placeholder(ink.say.say(word::CONNECT_FILTER))))
            .child(ink.hint(word::CONNECT_PRIVACY))
    }

    #[cfg(target_family = "wasm")]
    fn where_the_key_stays(&self, ink: &Ink, _: &mut Context<Self>) -> Vec<Div> {
        vec![ink.note(ink.say.fill(word::CONNECT_KEY_IN_PAGE, &[("site", &engine::inference::page::origin())]))]
    }

    #[cfg(not(target_family = "wasm"))]
    fn where_the_key_stays(&self, ink: &Ink, cx: &mut Context<Self>) -> Vec<Div> {
        let keeps = Checkbox::new("keep-key").label(ink.say.say(word::CONNECT_KEEP_KEY)).checked(self.keeps_key).on_click(cx.listener(|card, keeps: &bool, _, cx| {
            card.keeps_key = *keeps;
            // The key held already is kept, or let go of, at once.
            kept_key::keep_or_not(card, cx);
            cx.notify();
        }));
        vec![ink.hint(word::CONNECT_KEY_IN_APP), h_flex().child(keeps)]
    }

    /// A model was connected, and only the key it is asked with is not at hand.
    fn wants_its_key(&self) -> bool {
        !self.settings.model.is_empty() && !self.settings.is_connected()
    }

    /// Where it stands: asking, found, connected, or what is wrong.
    fn how_it_stands(&self, ink: &Ink) -> Vec<Div> {
        let mut lines = Vec::new();
        if let Some(problem) = &self.problem {
            lines.push(ink.note(problem.clone()).text_color(ink.warn));
        }
        let connected = || ink.note(ink.say.fill(word::CONNECT_CONNECTED, &[("model", &self.settings.model), ("server", &self.settings.base)])).text_color(ink.done);
        let key_again = || ink.note(ink.say.fill(word::CONNECT_KEY_AGAIN, &[("model", &self.settings.model)])).text_color(ink.attention);
        match &self.look {
            Look::Asking => lines.push(ink.hint(word::CONNECT_ASKING)),
            Look::Failed(trouble) => lines.extend(explained(trouble, self.asked.key.is_set(), ink.say).into_iter().map(|line| ink.note(line).text_color(ink.warn))),
            Look::Found(_) if self.settings.is_connected() && self.asked.base == self.settings.base => lines.push(connected()),
            Look::Found(_) if self.wants_its_key() && self.asked.base == self.settings.base => lines.push(key_again()),
            Look::Found(models) => lines.push(ink.note(ink.say.fill(word::CONNECT_FOUND, &[("count", &models.len().to_string())]))),
            Look::NotYet if self.settings.is_connected() => lines.push(connected()),
            Look::NotYet if self.wants_its_key() => lines.push(key_again()),
            Look::NotYet => {}
        }
        lines
    }

    fn answers_card(&self, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let levels = std::iter::once("").chain(REASONING).map(|level| {
            let label = if level.is_empty() { ink.say.say(word::CONNECT_NOT_SET) } else { level };
            let button = Button::new(SharedString::from(format!("reasoning-{level}"))).label(label).small().on_click(cx.listener(move |card, _, _, cx| card.change(cx, |settings| settings.reasoning = level.into())));
            if level == self.settings.reasoning { button.primary() } else { button.ghost() }
        });
        let levels = h_flex().flex_wrap().gap(ink.gap[0]).children(levels.collect::<Vec<Button>>());
        ink.card(word::CONNECT_ANSWERS)
            .child(ink.hint(word::CONNECT_ABOUT_ANSWERS))
            .child(ink.hint(word::CHAT_REASONING))
            .child(levels)
            .child(ink.hint(word::CONNECT_TEMPERATURE))
            .child(Input::new(&self.temperature))
            .child(ink.hint(word::CHAT_MOST_TOKENS))
            .child(Input::new(&self.max_tokens))
            .child(ink.hint(word::CHAT_CONTEXT))
            .child(h_flex().child(Select::new(&self.context)))
    }
}

impl Render for Connect {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.catch_up(window, cx);
        let ink = Ink::of(cx);
        let answers = self.is_whole.then(|| self.answers_card(&ink, cx));
        v_flex().w_full().flex_shrink_0().gap(ink.gap[2]).child(self.card(&ink, cx)).children(answers)
    }
}

/// The server the app no longer asks with these settings after those: a key kept for it goes, as
/// nothing on a page would name it any more.
#[cfg(not(target_family = "wasm"))]
fn server_left<'a>(before: &'a Settings, after: &Settings) -> Option<&'a str> {
    (!before.base.is_empty() && before.base != after.base).then_some(before.base.as_str())
}

/// The settings to ask a server with: the key typed; none typed, the one that is held, if this is the
/// server it was given for. One that needed a key needs it still, though it lists its models without:
/// after a reload the key is gone, and the person is asked for it.
fn to_ask(now: &Settings, api: Api, base: String, typed: Key) -> Settings {
    let is_same = base == now.base && api == now.api();
    let key = if typed.is_set() || !is_same { typed } else { now.key.clone() };
    Settings { api: api.name().into(), base, needs_key: key.is_set() || is_same && now.needs_key, key, ..now.clone() }
}

/// What a browser page says of an address before it is asked: what the browser will ask, and what the
/// server has to allow.
#[cfg(target_family = "wasm")]
fn before_asking(address: &str, ink: &Ink) -> Option<Div> {
    use engine::inference::page::{is_webkit, origin};
    let origin = origin();
    if !is_here(address) {
        return None;
    }
    if is_webkit() && origin.starts_with("https://") {
        return Some(ink.hint(word::CONNECT_NEVER_FROM_HERE).text_color(ink.attention));
    }
    Some(ink.note(ink.say.fill(word::CONNECT_BEFORE_HERE, &[("site", &origin)])))
}

/// On a computer nothing stands between the app and a server.
#[cfg(not(target_family = "wasm"))]
fn before_asking(_: &str, _: &Ink) -> Option<Div> {
    None
}

/// What is wrong and what to do about it, and the server's own words when it said any.
fn explained(trouble: &Trouble, had_key: bool, say: &Language) -> Vec<String> {
    let about = |word: Word, address: &str| say.fill(word, &[("server", address)]);
    let first = match trouble {
        Trouble::NotAnAddress(_) => say.say(word::CONNECT_NOT_AN_ADDRESS).to_string(),
        Trouble::KeyNeedsHttps(address) => about(word::CONNECT_KEY_NEEDS_HTTPS, address),
        Trouble::NothingAnswers { address, .. } if is_here(address) => about(word::CONNECT_NOTHING_HERE, address),
        Trouble::NothingAnswers { address, .. } => about(word::CONNECT_NOTHING_THERE, address),
        Trouble::NotAllowed(address) => about(word::CONNECT_NOT_ALLOWED, address),
        Trouble::NeverFromHere(_) => say.say(word::CONNECT_NEVER_FROM_HERE).to_string(),
        Trouble::PlainFromHttps(address) => about(word::CONNECT_PLAIN_FROM_HTTPS, address),
        Trouble::ClosedToPages { address, origin } => say.fill(word::CONNECT_CLOSED_TO_PAGES, &[("server", address), ("site", origin)]),
        Trouble::Redirected(address) => about(word::CONNECT_REDIRECTED, address),
        Trouble::KeyRefused { address, .. } if !had_key => about(word::CONNECT_KEY_WANTED, address),
        Trouble::KeyRefused { address, .. } => about(word::CONNECT_KEY_REFUSED, address),
        Trouble::Refused { address, status: 404, .. } => about(word::CONNECT_NOT_FOUND, address),
        Trouble::Refused { address, status, .. } => say.fill(word::CONNECT_REFUSED, &[("server", address), ("status", &status.to_string())]),
        Trouble::NotAnAnswer { address, .. } => about(word::CONNECT_NOT_AN_ANSWER, address),
        Trouble::NoModels(address) => about(word::CONNECT_NO_MODELS, address),
    };
    let words = match trouble {
        Trouble::KeyRefused { words, .. } | Trouble::Refused { words, .. } | Trouble::NothingAnswers { why: words, .. } => words.as_str(),
        _ => "",
    };
    let said = (!words.is_empty()).then(|| say.fill(word::CONNECT_SAID, &[("words", words)]));
    std::iter::once(first).chain(said).collect()
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use dry_core::ui::LANGUAGES;

    #[test]
    fn a_key_that_is_held_goes_along_only_to_the_server_it_was_given_for() {
        let here = "https://models.example/v1".to_string();
        let now = Settings { base: here.clone(), needs_key: true, key: Key::of("dummy-key-1").unwrap(), ..Settings::default() };
        assert!(to_ask(&now, Api::Chat, here.clone(), Key::default()).key.is_set());
        let elsewhere = to_ask(&now, Api::Chat, "https://other.example/v1".into(), Key::default());
        assert!(!elsewhere.key.is_set() && !elsewhere.needs_key);
        assert!(!to_ask(&now, Api::Messages, here.clone(), Key::default()).key.is_set(), "another kind of API there is asked anew");
        assert_eq!(to_ask(&now, Api::Chat, here, Key::of("dummy-key-2").unwrap()).key, Key::of("dummy-key-2").unwrap());
    }

    #[test]
    fn a_server_that_needed_a_key_needs_it_still_when_it_is_asked_without_one() {
        let here = "https://models.example/v1".to_string();
        let after_a_reload = Settings { base: here.clone(), model: "m".into(), needs_key: true, ..Settings::default() };
        assert!(!to_ask(&after_a_reload, Api::Chat, here.clone(), Key::default()).is_connected());
        assert!(to_ask(&after_a_reload, Api::Chat, here.clone(), Key::of("dummy-key-1").unwrap()).is_connected());
        let without = Settings { needs_key: false, ..after_a_reload };
        assert!(to_ask(&without, Api::Chat, here, Key::default()).is_connected());
    }

    #[test]
    fn a_key_kept_for_a_server_goes_when_another_is_picked_or_none() {
        let at = |base: &str| Settings { base: base.into(), needs_key: true, ..Settings::default() };
        assert_eq!(server_left(&at("https://a.example"), &at("https://b.example")), Some("https://a.example"));
        assert_eq!(server_left(&at("https://a.example"), &Settings::default()), Some("https://a.example"));
        assert_eq!(server_left(&at("https://a.example"), &at("https://a.example")), None);
        assert_eq!(server_left(&Settings::default(), &at("https://a.example")), None);
    }

    #[test]
    fn every_trouble_says_what_to_do_in_every_language() {
        let at = || "http://127.0.0.1:1234/v1".to_string();
        let troubles = [
            Trouble::NotAnAddress(at()),
            Trouble::KeyNeedsHttps(at()),
            Trouble::NothingAnswers { address: at(), why: String::new() },
            Trouble::NotAllowed(at()),
            Trouble::NeverFromHere(at()),
            Trouble::PlainFromHttps(at()),
            Trouble::ClosedToPages { address: at(), origin: "https://pages.example".into() },
            Trouble::Redirected(at()),
            Trouble::KeyRefused { address: at(), status: 401, words: "no".into() },
            Trouble::Refused { address: at(), status: 404, words: "no".into() },
            Trouble::Refused { address: at(), status: 500, words: "no".into() },
            Trouble::NotAnAnswer { address: at(), why: String::new() },
            Trouble::NoModels(at()),
        ];
        for language in LANGUAGES {
            for trouble in &troubles {
                let lines = explained(trouble, true, language);
                assert!(!lines[0].is_empty() && lines.iter().all(|line| !line.contains('{')), "{trouble:?}: {lines:?}");
            }
            assert!(explained(&troubles[6], true, language)[0].contains("https://pages.example"), "what to set in the server is named");
        }
    }
}
