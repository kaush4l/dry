//! connect.rs: the card that connects a model. With none connected, one press looks for a server on this
//! computer; behind "more" the person says which one: the kind of API, the address, and the key if it
//! asks for one. Then which of the server's own models. It stands on the chat's first screen until a
//! model is connected, and on the settings screen, with how the model answers under it.
//!
//! ```text
//! Look on this computer ──► the ports in `HERE` ─┐
//! typed ── Find its models ──► the server's list ┴─ one is picked ──► settings.md, without the key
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
use dry_core::models::{CHAT, Role};
use dry_core::ui::{Language, Word, word};
use engine::Store;
use engine::inference::address::is_here;
use engine::inference::key::Key;
use engine::inference::local::{Api, tidy};
use engine::inference::trouble::Trouble;
use gpui::prelude::FluentBuilder;
use gpui::{AnyElement, App, AppContext, Context, Div, Entity, EventEmitter, Global, InteractiveElement as _, IntoElement, ParentElement, Render, SharedString, Styled, Window};
use gpui_component::button::{Button, ButtonVariants};
#[cfg(not(target_family = "wasm"))]
use gpui_component::checkbox::Checkbox;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::select::{SearchableVec, Select, SelectEvent, SelectState};
use gpui_component::{Disableable, IndexPath, Sizable, h_flex, v_flex};

use super::PAUSE;
use crate::models::{CurrentModels, current, think};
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

/// The same as a request is asked with: another model may be picked over them.
pub fn in_force(files: &Arc<dyn Store>, cx: &App) -> Settings {
    think::in_force(settings(files, cx), cx)
}

/// Said when a setting was changed or a model connected: the settings as they are now.
pub struct NowSet(pub Settings);

/// The ports a model's server on this computer is looked for at: those such servers open at by
/// themselves, and the one this app's own examples name. One at another port is typed in.
const HERE: [u16; 5] = [1234, 8000, 8080, 8873, 11434];

/// A model that can be picked, and the server that has it.
#[derive(Clone, Debug, PartialEq)]
struct Offer {
    base: String,
    model: Listed,
}

/// How far the search for models has come.
#[derive(Debug, PartialEq)]
enum Look {
    NotYet,
    Asking,
    /// The models that are there, to pick from.
    Found(Vec<Offer>),
    Failed(Trouble),
    /// No server of a model answers on this computer.
    NoneHere,
}

/// What a server at an address answered, when it was asked for its models.
type Answered = (String, Result<Vec<Listed>, Trouble>);

/// What the servers looked for on this computer come to: every model there is; with none, what keeps
/// one that does answer from being used; and otherwise that there is none.
fn looked_here(answered: Vec<Answered>) -> Look {
    let (mut offers, mut troubles) = (Vec::new(), Vec::new());
    for (base, listed) in answered {
        match listed {
            Ok(models) => offers.extend(models.into_iter().map(|model| Offer { base: base.clone(), model })),
            Err(trouble) => troubles.push(trouble),
        }
    }
    if !offers.is_empty() {
        return Look::Found(offers);
    }
    // (Another program at such a port answers too, in its own way: that says nothing of a model.)
    let is_a_models = |trouble: &Trouble| matches!(trouble, Trouble::KeyRefused { .. } | Trouble::NoModels(_) | Trouble::NotAllowed(_) | Trouble::ClosedToPages { .. } | Trouble::NeverFromHere(_));
    troubles.into_iter().find(is_a_models).map_or(Look::NoneHere, Look::Failed)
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
    pub(super) keeps_key: bool,
    model: Entity<SelectState<SearchableVec<SharedString>>>,
    temperature: Entity<InputState>,
    max_tokens: Entity<InputState>,
    context: Entity<SelectState<Vec<&'static str>>>,
    look: Look,
    /// What was answered on this computer until now, while it is looked at.
    answered: Vec<Answered>,
    /// The person opened what stands behind "more", or closed it; none while neither.
    has_more: Option<bool>,
    /// The same of how the model answers.
    has_answers: bool,
    /// An address the box is to hold at the next drawing.
    fills_base: Option<String>,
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
        let base = cx.new(|cx| InputState::new(window, cx).default_value(kept.base.clone()));
        let key = cx.new(|cx| InputState::new(window, cx).masked(true));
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
            let Look::Found(offers) = &card.look else { return };
            if let Some(offer) = labels(offers).iter().position(|label| label == name).map(|at| offers[at].clone()) {
                card.pick(offer, cx);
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
        // Another may be picked in the settings to answer instead, or not any more: the card says so.
        cx.observe_global::<CurrentModels>(|_, cx| cx.notify()).detach();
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
            answered: Vec::new(),
            has_more: None,
            has_answers: false,
            fills_base: None,
            searches: 0,
            fills_list: false,
            empties_key: false,
            problem: None,
            typed: 0,
            is_whole: false,
        }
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

    /// Look for a model's server on this computer, at every port of `HERE` at once, with no key.
    fn search_here(&mut self, cx: &mut Context<Self>) {
        self.search_at(HERE.map(|port| format!("http://127.0.0.1:{port}/v1")).to_vec(), cx);
    }

    fn search_at(&mut self, bases: Vec<String>, cx: &mut Context<Self>) {
        if matches!(self.look, Look::Asking) {
            return;
        }
        self.problem = None;
        self.searches += 1;
        self.look = Look::Asking;
        self.answered.clear();
        self.asked = to_ask(&self.settings, Api::Chat, String::new(), Key::default());
        let (search, all) = (self.searches, bases.len());
        for base in bases {
            let asked = Settings { base: base.clone(), ..self.asked.clone() };
            work(cx, move || async move { chat::models(&asked).await }, move |card, listed, cx| {
                if card.searches != search {
                    return;
                }
                card.answered.push((base, listed));
                if card.answered.len() == all {
                    let mut answered = std::mem::take(&mut card.answered);
                    answered.sort_by(|a, b| a.0.cmp(&b.0));
                    card.ended_here(looked_here(answered), cx);
                }
            });
        }
        cx.notify();
    }

    fn ended_here(&mut self, look: Look, cx: &mut Context<Self>) {
        match look {
            Look::Found(offers) => self.found(offers, cx),
            // There is one, and only its key is missing: the boxes for both are opened.
            Look::Failed(Trouble::KeyRefused { address, status, words }) => {
                self.api = Api::Chat;
                self.fills_base = Some(address.clone());
                self.has_more = Some(true);
                self.look = Look::Failed(Trouble::KeyRefused { address, status, words });
            }
            look => self.look = look,
        }
    }

    fn listed(&mut self, listed: Result<Vec<Listed>, Trouble>, cx: &mut Context<Self>) {
        let base = self.asked.base.clone();
        match listed {
            Ok(models) => self.found(models.into_iter().map(|model| Offer { base: base.clone(), model }).collect(), cx),
            Err(trouble) => self.look = Look::Failed(trouble),
        }
    }

    /// The model that was asked until now is picked again when its server still has it, and one that is
    /// the only one is picked too.
    fn found(&mut self, offers: Vec<Offer>, cx: &mut Context<Self>) {
        let is_now = |offer: &&Offer| offer.base == self.settings.base && offer.model.name == self.settings.model;
        let again = offers.iter().find(is_now).or(offers.first().filter(|_| offers.len() == 1)).cloned();
        self.look = Look::Found(offers);
        self.fills_list = true;
        if let Some(offer) = again {
            self.pick(offer, cx);
        }
    }

    fn pick(&mut self, offer: Offer, cx: &mut Context<Self>) {
        let Offer { base, model: Listed { name, makes } } = offer;
        // Found on this computer: the box holds the address too, and none of it needs to stay open.
        if base != self.asked.base {
            self.api = Api::Chat;
            self.asked = to_ask(&self.settings, Api::Chat, base.clone(), Key::default());
            self.fills_base = Some(base);
        }
        self.has_more = None;
        #[cfg(not(target_family = "wasm"))]
        if let Some(left) = server_left(&self.settings, &self.asked) {
            kept_key::forget(left, cx);
        }
        let is_another = (&self.settings.base, &self.settings.model) != (&self.asked.base, &name);
        self.settings = Settings { model: name, sees_pictures: makes.sees_pictures, makes_pictures: makes.pictures, ..self.asked.clone() };
        cx.set_global(Held { base: self.settings.base.clone(), key: self.settings.key.clone() });
        self.empties_key = true;
        #[cfg(not(target_family = "wasm"))]
        kept_key::keep_or_not(self, cx);
        self.keep(cx);
        // Connected here, by the person: it is who thinks from now on.
        if is_another && current(cx).picks.of(Role::Think) != CHAT {
            super::ink::keep("change_model", serde_json::json!({ "model": CHAT }), cx);
        }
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
        if let Some(base) = self.fills_base.take() {
            self.base.update(cx, |input, cx| input.set_value(base, window, cx));
        }
        if let Look::Found(offers) = &self.look
            && std::mem::take(&mut self.fills_list)
        {
            let picked = offers.iter().position(|offer| offer.base == self.settings.base && offer.model.name == self.settings.model).map(|at| IndexPath::default().row(at));
            let names = labels(offers);
            self.model.update(cx, |model, cx| {
                model.set_items(SearchableVec::new(names), window, cx);
                model.set_selected_index(picked, window, cx);
            });
        }
        if std::mem::take(&mut self.empties_key) {
            self.key.update(cx, |key, cx| key.set_value("", window, cx));
        }
        let say = language(cx);
        crate::chat::ink::hint!(self.base, say.say(word::CONNECT_ADDRESS_HINT), window, cx);
        crate::chat::ink::hint!(self.key, say.say(if self.settings.key.is_set() { word::CONNECT_KEY_IS_SET } else { word::CONNECT_KEY_HINT }), window, cx);
    }

    /// Whether a press can look for a server here: with none connected, where one can be.
    fn may_look_here(&self) -> bool {
        looks_here() && !self.settings.is_connected() && !self.wants_its_key()
    }

    /// Whether what stands behind "more" is shown: as the person has it, and until then where nothing
    /// goes on without it.
    fn shows_more(&self) -> bool {
        self.has_more.unwrap_or_else(|| self.wants_its_key() || !self.settings.is_connected() && !looks_here())
    }

    fn card(&self, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let is_asking = matches!(self.look, Look::Asking);
        let look = self.may_look_here().then(|| {
            let look = Button::new("look-here").debug_selector(|| "look-here".into()).label(ink.say.say(word::CONNECT_LOOK_HERE)).primary().disabled(is_asking);
            h_flex().child(look.on_click(cx.listener(|card, _, _, cx| card.search_here(cx))))
        });
        let is_open = self.shows_more();
        let more = ink.fold("connect-more", word::CONNECT_MORE, is_open).on_click(cx.listener(move |card, _, _, cx| {
            card.has_more = Some(!is_open);
            cx.notify();
        }));
        let has_server = !self.settings.base.is_empty();
        let disconnect = Button::new("disconnect").label(ink.say.say(word::CONNECT_DISCONNECT)).small().ghost().on_click(cx.listener(|card, _, _, cx| card.disconnect(cx)));
        ink.card(word::CONNECT_TITLE)
            .child(ink.hint(word::CONNECT_ABOUT))
            .children(look)
            .child(ink.behind(more, word::CONNECT_ABOUT_MORE).when(has_server, |row| row.child(disconnect)))
            .when(is_open, |card| card.children(self.by_hand(ink, cx)))
            .children(self.how_it_stands(ink))
            .children(self.who_answers_instead(ink, cx))
            .when(matches!(self.look, Look::Found(_)), |card| card.child(Select::new(&self.model).placeholder(ink.say.say(word::CONNECT_PICK)).search_placeholder(ink.say.say(word::CONNECT_FILTER))))
            .child(ink.hint(word::CONNECT_PRIVACY))
    }

    /// Which server, said by the person: its kind of API, its address and its key.
    fn by_hand(&self, ink: &Ink, cx: &mut Context<Self>) -> Vec<AnyElement> {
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
        let search = Button::new("find-models").label(ink.say.say(word::CONNECT_FIND)).primary().disabled(matches!(self.look, Look::Asking)).on_click(cx.listener(|card, _, _, cx| card.search(cx)));
        let mut lines = vec![
            ink.hint(word::CONNECT_ADDRESS).into_any_element(),
            Input::new(&self.base).into_any_element(),
        ];
        lines.extend(before_asking(&tidy(&self.base.read(cx).value()), ink).map(IntoElement::into_any_element));
        lines.extend([ink.hint(word::CONNECT_KEY).into_any_element(), Input::new(&self.key).into_any_element()]);
        lines.extend(self.where_the_key_stays(ink, cx).into_iter().map(IntoElement::into_any_element));
        lines.extend([
            ink.hint(word::CONNECT_KIND),
            h_flex().flex_wrap().gap(ink.gap[0]).children(api),
            ink.note(ink.say.fill(word::CONNECT_ABOUT_KIND, &[("path", self.api.path())])),
            h_flex().child(search),
        ].map(IntoElement::into_any_element));
        lines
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
            Look::NoneHere => lines.push(ink.note(ink.say.fill(word::CONNECT_NONE_HERE, &[("ports", &HERE.map(|port| port.to_string()).join(", "))])).text_color(ink.attention)),
            Look::NotYet if self.settings.is_connected() => lines.push(connected()),
            Look::NotYet if self.wants_its_key() => lines.push(key_again()),
            Look::NotYet => {}
        }
        lines
    }

    /// Another was picked in the settings to answer in the chat: this server is not asked, and can be again.
    fn who_answers_instead(&self, ink: &Ink, cx: &mut Context<Self>) -> Option<Div> {
        let name = answers_instead(cx)?;
        let told = ink.note(ink.say.fill(word::CONNECT_NOT_ASKED, &[("model", &name)])).text_color(ink.attention);
        let again = Button::new("ask-this-again").label(ink.say.say(word::CONNECT_ASK_THIS)).small().on_click(|_, _, cx| super::ink::keep("change_model", serde_json::json!({ "model": CHAT }), cx));
        // (With no server here there is none to go back to.)
        Some(v_flex().gap(ink.gap[0]).child(told).when(!self.settings.base.is_empty(), |lines| lines.child(h_flex().child(again))))
    }

    /// How the model answers: closed until it is opened, since what is not set needs nobody.
    fn answers_card(&self, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let is_open = self.has_answers;
        let fold = ink.fold("how-it-answers", word::CONNECT_ANSWERS, is_open).on_click(cx.listener(move |card, _, _, cx| {
            card.has_answers = !is_open;
            cx.notify();
        }));
        let panel = ink.panel().child(h_flex().child(fold));
        if !is_open {
            return panel;
        }
        // What is set here is for this server alone: the other has its own.
        if let Some(name) = answers_instead(cx) {
            return panel.child(ink.note(ink.say.fill(word::CONNECT_SET_ELSEWHERE, &[("model", &name)])));
        }
        let levels = std::iter::once("").chain(REASONING).map(|level| {
            let label = if level.is_empty() { ink.say.say(word::CONNECT_NOT_SET) } else { level };
            let button = Button::new(SharedString::from(format!("reasoning-{level}"))).label(label).small().on_click(cx.listener(move |card, _, _, cx| card.change(cx, |settings| settings.reasoning = level.into())));
            if level == self.settings.reasoning { button.primary() } else { button.ghost() }
        });
        let levels = h_flex().flex_wrap().gap(ink.gap[0]).children(levels.collect::<Vec<Button>>());
        panel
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

/// What each is called in the list: with its server where more than one has models.
fn labels(offers: &[Offer]) -> Vec<SharedString> {
    let is_one = offers.windows(2).all(|two| two[0].base == two[1].base);
    let label = |offer: &Offer| if is_one { offer.model.name.clone() } else { format!("{} ({})", offer.model.name, offer.base) };
    offers.iter().map(|offer| label(offer).into()).collect()
}

/// Whether the device this runs on can be one that serves a model: a phone is not.
#[cfg(not(target_family = "wasm"))]
fn looks_here() -> bool {
    cfg!(not(target_os = "ios"))
}

/// The same of a browser's page: some let none reach the computer they run on.
#[cfg(target_family = "wasm")]
fn looks_here() -> bool {
    use engine::inference::page::{is_webkit, origin};
    !(is_webkit() && origin().starts_with("https://"))
}

/// The name of the model that answers in the chat in place of the server connected here.
fn answers_instead(cx: &App) -> Option<String> {
    think::instead(&current(cx)).map(|model| model.name.clone())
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

    fn listed(names: &[&str]) -> Result<Vec<Listed>, Trouble> {
        Ok(names.iter().map(|name| Listed { name: name.to_string(), makes: Default::default() }).collect())
    }

    /// A server on this computer that gives this answer each time it is asked, and its address.
    fn serves(status: &'static str, body: &'static str) -> String {
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/v1", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let _ = stream.read(&mut [0; 2048]);
                let _ = write!(stream, "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
            }
        });
        base
    }

    /// The card after a look at these addresses: the model it has, whether "more" is open, what its box
    /// for the address holds, and the models it lists.
    fn after_a_look(bases: Vec<String>, cx: &mut gpui::TestAppContext) -> (String, bool, String, Vec<String>) {
        crate::chat::tests::ready(cx);
        let store = crate::chat::tests::store_over(Arc::new(engine::Memory::default()));
        let card = cx.add_window(|window, cx| Connect::new(store.clone(), window, cx));
        card.update(cx, |card, _, cx| card.search_at(bases, cx)).unwrap();
        cx.run_until_parked();
        let now = card.update(cx, |card, window, cx| {
            card.catch_up(window, cx);
            let names = if let Look::Found(offers) = &card.look { labels(offers).iter().map(|label| label.to_string()).collect() } else { Vec::new() };
            (card.settings.model.clone(), card.shows_more(), card.base.read(cx).value().to_string(), names)
        });
        assert_eq!(chat::settings(&store).unwrap().model, now.as_ref().unwrap().0, "what is picked is kept");
        now.unwrap()
    }

    #[gpui::test]
    fn a_look_on_this_computer_takes_the_one_model_there_is_and_lists_several(cx: &mut gpui::TestAppContext) {
        let nobody = || "http://127.0.0.1:9/v1".to_string();
        let one = serves("200 OK", r#"{"data":[{"id":"small"}]}"#);
        assert_eq!(after_a_look(vec![nobody(), one.clone()], cx), ("small".into(), false, one.clone(), vec!["small".into()]));
        let two = serves("200 OK", r#"{"data":[{"id":"large"},{"id":"tiny"}]}"#);
        let (model, _, _, names) = after_a_look(vec![one, two], cx);
        assert_eq!((model.as_str(), names.len()), ("", 3), "which of several is the person's to say");
        assert!(names.iter().all(|name| name.contains("http://127.0.0.1:")), "each with its server: {names:?}");
    }

    #[gpui::test]
    fn a_server_here_that_asks_for_a_key_has_the_boxes_for_it_opened(cx: &mut gpui::TestAppContext) {
        let locked = serves("401 Unauthorized", r#"{"error":"a key is needed"}"#);
        assert_eq!(after_a_look(vec!["http://127.0.0.1:9/v1".into(), locked.clone()], cx), (String::new(), true, locked, vec![]));
    }

    #[test]
    fn a_look_that_finds_no_model_says_what_keeps_one_away_or_that_there_is_none() {
        let at = |port: u16| format!("http://127.0.0.1:{port}/v1");
        let nothing = |port| (at(port), Err(Trouble::NothingAnswers { address: at(port), why: String::new() }));
        let a_page = (at(8080), Err(Trouble::NotAnAnswer { address: at(8080), why: String::new() }));
        assert_eq!(looked_here(vec![nothing(1), a_page.clone()]), Look::NoneHere, "another program there is no model's server");
        let empty = (at(2), Err(Trouble::NoModels(at(2))));
        assert_eq!(looked_here(vec![a_page, empty.clone()]), Look::Failed(Trouble::NoModels(at(2))));
        let Look::Found(offers) = looked_here(vec![empty, (at(3), listed(&["m"]))]) else { panic!("one was there") };
        assert_eq!(labels(&offers), ["m"], "one server needs no name in the list");
    }

    /// Without its key the model that was connected answers nothing, so the box for it is there.
    #[gpui::test]
    fn more_is_closed_until_a_key_is_missing_or_the_person_opens_it(cx: &mut gpui::TestAppContext) {
        crate::chat::tests::ready(cx);
        let store = crate::chat::tests::store_over(Arc::new(engine::Memory::default()));
        let card = cx.add_window(|window, cx| Connect::new(store, window, cx));
        card.update(cx, |card, _, _| {
            assert!(!card.shows_more() && card.may_look_here());
            card.settings = Settings { base: "https://models.example/v1".into(), model: "m".into(), needs_key: true, ..Settings::default() };
            assert!(card.shows_more() && !card.may_look_here());
            card.has_more = Some(false);
            assert!(!card.shows_more());
        })
        .unwrap();
    }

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

    /// The card says who answers instead of its server, and only while that one does.
    #[gpui::test]
    fn the_card_says_when_another_answers_in_place_of_its_server(cx: &mut gpui::TestAppContext) {
        let endpoint = |api: &str| dry_core::engine::Endpoint::read("local", &format!("Here.\n\n## endpoint\n- api: {api}\n- address: http://127.0.0.1:2/v1\n- model: m\n")).unwrap();
        let instead = |api: &str, picked: &str, cx: &mut gpui::TestAppContext| {
            let mut now = crate::models::Current { models: dry_core::models::shipped().to_vec(), ..Default::default() };
            now.models.push(dry_core::models::of_endpoint(&endpoint(api)));
            now.picks.point(Role::Think, picked);
            cx.update(|cx| {
                cx.set_global(CurrentModels(std::rc::Rc::new(std::cell::RefCell::new(now))));
                answers_instead(cx)
            })
        };
        assert_eq!(instead("chat", CHAT, cx), None);
        assert_eq!(instead("chat", "local", cx), Some("local".into()));
        assert_eq!(instead("responses", "local", cx), None, "that one cannot, so this server is asked");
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
