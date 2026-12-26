//! add.rs: the one way to add a model that thinks, wherever it stands: on the page Models, on the chat's first
//! screen, and on the pages that need one (the element `add-model`).
//!
//! ```text
//!   opened ──► found: servers on this computer, programs, what else your own servers have ─┐
//!          └─► typed: an address, and its key ─► its models, or its model's name ──────────┼─► Use
//!          └─► another program: a name and its line ─► one yes ────────────────────────────┘
//!   Use ──► models/{name}.md, the key in memory ──► it thinks from now on (`swap.rs`)
//! ```
//!
//! Only the ways there are where the app runs are shown; with one alone, that one is open.

use dry_core::engine::Endpoint;
use dry_core::models::{Role, kept_as};
use dry_core::remote::{Thinker, Thinkers};
use dry_core::ui::{Word, word};
use engine::inference::key::Key;
use engine::inference::address::is_here;
use engine::inference::local::Api;
use engine::inference::trouble::Trouble;
use gpui::prelude::FluentBuilder;
use gpui::{AnyElement, App, AppContext as _, Context, Entity, EventEmitter, Focusable as _, Global, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::checkbox::Checkbox;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::{Disableable as _, Sizable as _, h_flex, v_flex};
use serde_json::json;

use super::file::{Offer, free_name};
use super::look::{self, Answered, Away, at, can_look_here, explained, has_no_list, looked_here, why_none};
use super::{CurrentModels, about, called, current, keys, paired, programs, swap, think};
use crate::chat::ink::{self, Changed, Ink, language, work};
use crate::components::Typed;
use crate::view::CurrentSource;
use crate::text::InStyle as _;

/// How many of a list are shown before the person looks for one by its name.
const SHOWN: usize = 6;

/// Which way the person is at.
#[derive(Clone, Debug, PartialEq)]
enum Way {
    /// What was found, and the ways to the others.
    Found,
    Address,
    Program,
    /// The key of this one of theirs, again.
    KeyFor(String),
    /// The yes to the line of this program.
    YesFor(String),
}

/// How far a look has come.
#[derive(Clone, Debug, PartialEq)]
enum Look {
    NotYet,
    Asking,
    Found(Vec<Offer>),
    None(Away),
}

/// How far the asking of the address typed has come.
#[derive(Clone, Debug, PartialEq)]
enum There {
    NotYet,
    Asking,
    Found(Vec<Offer>),
    /// It is there, and has no list or not all in it: the model's name is typed.
    Nameless,
    /// It failed, asked with a key or with none.
    Failed(Trouble, bool),
}

/// The file of a line that was typed. A program that the app knows is shown a picture in its own way, whatever
/// else it is given.
fn typed(file: &str, arguments: &str) -> String {
    let known = dry_core::models::presets().iter().find_map(|preset| preset.program.as_ref().filter(|program| program.file == file));
    let ways = known.map(|program| [("picture", &program.picture), ("picture_says", &program.picture_says)]);
    let picture: String = ways.into_iter().flatten().filter(|(_, way)| !way.is_empty()).map(|(key, way)| format!("- {key}: {way}\n")).collect();
    format!("A program on this computer.\n\n## endpoint\n- api: command\n- program: {file}\n- arguments: {}\n{picture}", arguments.trim())
}

/// The person wants to add one, or to give the one named what it lacks, its key or a yes: whichever card is on the
/// page takes it (`Needs`, or the page Models).
pub struct Wanted(Option<String>);
impl Global for Wanted {}

/// Open the adding where the person is.
pub fn open(id: Option<&str>, cx: &mut App) {
    cx.set_global(Wanted(id.map(str::to_string)));
}

/// What is wanted, once: for the card that is drawn now.
pub fn take_wanted(cx: &mut App) -> Option<Option<String>> {
    cx.has_global::<Wanted>().then(|| cx.remove_global::<Wanted>().0)
}

/// The adding is over: a model was put to use, or the person closed it.
pub struct Closed;
impl EventEmitter<Closed> for Add {}

pub struct Add {
    way: Way,
    here: Look,
    /// What was answered on this computer until now.
    answered: Vec<Answered>,
    /// The app's programs that are here and ready.
    programs: Vec<&'static Endpoint>,
    /// The programs of the computer this page is paired with, and the models of servers beside it.
    computer: Option<Thinkers>,
    beside: Vec<Thinker>,
    /// The program there that the person is asked about.
    asks_there: Option<Thinker>,
    /// What else the servers of the person's models have.
    more: Vec<Offer>,
    there: There,
    base: Entity<InputState>,
    key: Entity<InputState>,
    name: Entity<InputState>,
    line: Entity<InputState>,
    filter: Entity<InputState>,
    /// The key typed goes to the store of passwords too.
    keeps_key: bool,
    /// The program the person is asked about.
    asks: Option<Endpoint>,
    problem: Option<String>,
    /// Each search's number: what an earlier one finds is let go.
    searches: usize,
    /// The key leaves its box at the next drawing, which has the window for it.
    empties_key: bool,
    /// The box to type in first has the focus at the next drawing.
    focuses: bool,
    /// The browser asks the person whether this page may reach their computer.
    browser_asks: bool,
    /// It can be closed: it does not stand there for want of a model.
    pub can_close: bool,
}

impl Add {
    /// Opened by a press: what is on this computer is looked for at once.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Add {
        let mut add = Add::shut(window, cx);
        if can_look_here() {
            add.look_here(cx);
        }
        add.look_there(cx);
        add.look_at_theirs(cx);
        if !finds_any(cx) {
            add.go(Way::Address, cx);
        }
        add
    }

    /// Its largest form, laid out for the check.
    pub fn for_the_check(window: &mut Window, cx: &mut Context<Self>) -> Add {
        Add { way: Way::Address, there: There::Nameless, ..Add::shut(window, cx) }
    }

    /// The same for what one the person knows lacks, its key or a yes: nothing is looked for.
    pub fn for_one(id: &str, window: &mut Window, cx: &mut Context<Self>) -> Add {
        let mut add = Add::shut(window, cx);
        match current(cx).endpoint(id).or(dry_core::models::shipped_endpoint(id)).filter(|endpoint| endpoint.program.is_some()) {
            Some(program) => {
                add.asks = Some(program.clone());
                add.go(Way::YesFor(id.to_string()), cx);
            }
            // (What this page is paired by is typed nowhere: it is paired again, or another is used.)
            None if current(cx).endpoint(id).is_some_and(|endpoint| paired::is_there(&endpoint.address)) => {
                add.others(cx);
                let name = current(cx).model(id).map(|model| called(model, language(cx))).unwrap_or_default();
                add.problem = Some(language(cx).fill(word::MODELS_PAIR_FIRST, &[("model", &name)]));
            }
            None => add.go(Way::KeyFor(id.to_string()), cx),
        }
        add
    }

    /// The question is answered with no: the other ways are there, or it closes where it was only for that.
    fn refuse(&mut self, cx: &mut Context<Self>) {
        (self.asks, self.asks_there) = (None, None);
        if let Way::YesFor(_) = self.way {
            if self.can_close {
                return cx.emit(Closed);
            }
            self.others(cx);
        }
        cx.notify();
    }

    /// Everything there is to use in place of the one it was opened for.
    fn others(&mut self, cx: &mut Context<Self>) {
        self.go(Way::Found, cx);
        if can_look_here() {
            self.look_here(cx);
        }
        self.look_there(cx);
        self.look_at_theirs(cx);
    }

    fn shut(window: &mut Window, cx: &mut Context<Self>) -> Add {
        let input = |window: &mut Window, cx: &mut Context<Self>| {
            let input = cx.new(|cx| InputState::new(window, cx));
            cx.subscribe(&input, |add: &mut Add, _, event: &InputEvent, cx| match event {
                InputEvent::PressEnter { .. } => add.entered(cx),
                // What is said under the boxes, and what is listed, depends on them.
                InputEvent::Change => cx.notify(),
                _ => {}
            })
            .detach();
            input
        };
        let key = input(window, cx);
        key.update(cx, |key, cx| key.set_masked(true, window, cx));
        cx.observe_global::<CurrentModels>(|_, cx| cx.notify()).detach();
        cx.observe_global::<Changed>(|_, cx| cx.notify()).detach();
        Add {
            way: Way::Found,
            here: Look::NotYet,
            answered: Vec::new(),
            programs: Vec::new(),
            computer: None,
            beside: Vec::new(),
            asks_there: None,
            more: Vec::new(),
            there: There::NotYet,
            base: input(window, cx),
            key,
            name: input(window, cx),
            line: input(window, cx),
            filter: input(window, cx),
            keeps_key: false,
            asks: None,
            problem: None,
            searches: 0,
            empties_key: false,
            focuses: false,
            browser_asks: false,
            can_close: true,
        }
    }

    fn go(&mut self, way: Way, cx: &mut Context<Self>) {
        self.focuses = !matches!(way, Way::Found | Way::YesFor(_));
        self.way = way;
        self.problem = None;
        self.there = There::NotYet;
        self.searches += 1;
        cx.notify();
    }

    fn entered(&mut self, cx: &mut Context<Self>) {
        match &self.way {
            Way::Found | Way::YesFor(_) => {}
            Way::Address if self.there == There::Nameless => self.use_typed(None, cx),
            Way::Address => self.ask_there(cx),
            Way::Program => self.use_line(cx),
            Way::KeyFor(id) => self.key_again(id.clone(), cx),
        }
    }

    // ── Looking ──────────────────────────────────────────────────────────

    /// See whether the browser will ask, so that the person is told what for.
    #[cfg(target_family = "wasm")]
    fn see_the_browser(&mut self, cx: &mut Context<Self>) {
        self.browser_asks = false;
        work(cx, || engine::inference::page::will_ask(), |add, asks, _| add.browser_asks = asks);
    }
    #[cfg(not(target_family = "wasm"))]
    fn see_the_browser(&mut self, _: &mut Context<Self>) {}

    /// Every address of this computer at once, with no key; and the programs.
    fn look_here(&mut self, cx: &mut Context<Self>) {
        if self.here == Look::Asking || cx.has_global::<crate::view::Probe>() {
            return;
        }
        self.here = Look::Asking;
        self.see_the_browser(cx);
        self.answered.clear();
        if programs::CAN_BE_RUN {
            work(cx, || async { programs::there() }, |add, there, _| add.programs = there);
        }
        let addresses = look::here();
        let all = addresses.len();
        for base in addresses {
            let asked = chat::Settings { base: base.clone(), ..chat::Settings::default() };
            work(cx, move || async move { chat::models(&asked).await }, move |add, listed, cx| {
                add.answered.push((base, listed));
                if add.answered.len() == all {
                    let mut answered = std::mem::take(&mut add.answered);
                    answered.sort_by(|a, b| a.0.cmp(&b.0));
                    add.looked(looked_here(answered), cx);
                }
            });
        }
        cx.notify();
    }

    fn looked(&mut self, found: Result<Vec<Offer>, Away>, cx: &mut Context<Self>) {
        self.here = match found {
            Ok(offers) => Look::Found(offers),
            Err(away) => Look::None(away),
        };
        // The only one there is, where nobody thinks yet: that is what the person asked for. (A program waits for a
        // yes, so it is none that could have been meant.)
        if let Look::Found(offers) = &self.here
            && let [only] = offers.as_slice()
            && self.way == Way::Found
            && current(cx).picks.think.is_none()
        {
            let only = only.clone();
            self.use_it(&only, cx);
        }
    }

    /// What thinks on the computer this page is paired with.
    fn look_there(&mut self, cx: &mut Context<Self>) {
        let Some((_, token)) = paired::computer(cx) else { return };
        for are_servers in [false, true] {
            let token = token.clone();
            work(cx, move || paired::thinkers(token, are_servers), move |add, found, _| match found {
                Ok(found) if are_servers => add.beside = found.thinkers,
                Ok(found) => add.computer = Some(found),
                Err(problem) => add.problem = Some(problem),
            });
        }
    }

    /// One of that computer's, once the person said yes to its line there.
    fn use_there_too(&mut self, one: &Thinker, cx: &mut Context<Self>) {
        if !one.agreed {
            self.asks_there = Some(one.clone());
            return cx.notify();
        }
        self.use_it(&paired::offer(one), cx);
    }

    fn agree_there(&mut self, one: &Thinker, cx: &mut Context<Self>) {
        self.asks_there = None;
        let Some((_, token)) = paired::computer(cx) else { return };
        let (asked, kept) = (one.clone(), one.clone());
        work(cx, move || paired::allow(token, asked), move |add, allowed, cx| match allowed {
            Ok(()) => add.use_it(&paired::offer(&kept), cx),
            Err(problem) => add.problem = Some(problem),
        });
        cx.notify();
    }

    /// What else the servers of the person's own models have, asked with the key that is held.
    fn look_at_theirs(&mut self, cx: &mut Context<Self>) {
        let now = current(cx);
        let mut asked = Vec::new();
        for (name, endpoint) in now.endpoints.iter().filter(|(_, endpoint)| endpoint.program.is_none() && endpoint.command.is_none()) {
            let Some(settings) = think::of(name, &now, cx).filter(|settings| settings.is_connected() && !asked.contains(&settings.base)) else { continue };
            // (Another server on this computer is found with the rest.)
            if cx.has_global::<crate::view::Probe>() || look::here().contains(&settings.base) || paired::is_there(&settings.base) {
                continue;
            }
            asked.push(settings.base.clone());
            let (base, api, has_key) = (settings.base.clone(), settings.api(), endpoint.asks_key);
            work(cx, move || async move { chat::models(&settings).await }, move |add, listed, _| {
                add.more.extend(listed.unwrap_or_default().into_iter().map(|model| Offer { base: base.clone(), api, has_key, model }));
            });
        }
    }

    /// The key as it is typed; none when that is no key.
    fn typed_key(&mut self, cx: &mut Context<Self>) -> Option<Key> {
        let typed = Key::of(&self.key.read(cx).value());
        if typed.is_err() {
            self.problem = Some(language(cx).say(word::CONNECT_NOT_A_KEY).into());
            cx.notify();
        }
        typed.ok()
    }

    fn ask_there(&mut self, cx: &mut Context<Self>) {
        // A browser tells of Enter twice: as a key, and as a line typed.
        if self.there == There::Asking {
            return;
        }
        self.problem = None;
        let Some(key) = self.typed_key(cx) else { return };
        let had_key = key.is_set();
        self.there = There::Asking;
        self.searches += 1;
        let (search, address) = (self.searches, self.base.read(cx).value().to_string());
        if is_here(&look::whole(&address)) {
            self.see_the_browser(cx);
        }
        work(cx, move || at(address, None, key), move |add, found, _| {
            if add.searches != search {
                return;
            }
            add.there = match found {
                Ok(offers) => There::Found(offers),
                Err(trouble) if has_no_list(&trouble) => There::Nameless,
                // The address stays, and only the key is to be typed again.
                Err(trouble) => {
                    let is_of_the_key = matches!(trouble, Trouble::KeyRefused { .. });
                    (add.empties_key, add.focuses) = (is_of_the_key, is_of_the_key);
                    There::Failed(trouble, had_key)
                }
            };
        });
        cx.notify();
    }

    // ── Using ────────────────────────────────────────────────────────────

    fn use_it(&mut self, offer: &Offer, cx: &mut Context<Self>) {
        let now = current(cx);
        let name = match offer.yours(&now) {
            Some(name) => name,
            None => {
                let name = free_name(&offer.model.name, &now);
                if let Err(problem) = ink::try_keep("save", json!({ "kind": "model", "name": name, "text": offer.text() }), cx) {
                    self.problem = Some(problem);
                    return cx.notify();
                }
                name
            }
        };
        self.is_used(&name, cx);
    }

    /// One of the address typed: the key is held for it first.
    fn use_there(&mut self, offer: &Offer, cx: &mut Context<Self>) {
        let Some(key) = self.typed_key(cx) else { return };
        self.hold(&offer.base, key, cx);
        self.use_it(offer, cx);
    }

    fn hold(&mut self, base: &str, key: Key, cx: &mut Context<Self>) {
        if !key.is_set() {
            return;
        }
        keys::hold(base, key, cx);
        self.empties_key = true;
        if self.keeps_key {
            keys::keep(base, cx, |cx| super::page::tell(language(cx).say(word::CONNECT_KEY_NOT_KEPT).into(), cx));
        }
    }

    /// The model whose name is typed, of a server whose list does not have it: asked one short thing first, the one
    /// way or the other, so that no file is kept of what does not answer.
    fn use_typed(&mut self, api: Option<Api>, cx: &mut Context<Self>) {
        let model = self.name.read(cx).value().trim().to_string();
        if model.is_empty() || self.there == There::Asking {
            return;
        }
        let Some(key) = self.typed_key(cx) else { return };
        self.there = There::Asking;
        self.problem = None;
        self.searches += 1;
        let (search, address) = (self.searches, self.base.read(cx).value().to_string());
        work(cx, move || look::named(address, model, api, key), move |add, answered, cx| {
            if add.searches != search {
                return;
            }
            add.there = There::Nameless;
            match answered {
                Ok(offer) => add.use_there(&offer, cx),
                Err(problem) => add.problem = Some(problem),
            }
        });
        cx.notify();
    }

    fn key_again(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(address) = current(cx).endpoint(&id).map(|endpoint| endpoint.address.clone()) else { return };
        let Some(key) = self.typed_key(cx).filter(Key::is_set) else { return };
        self.hold(&address, key, cx);
        self.is_used(&id, cx);
    }

    /// A program, once the person said yes to its line.
    fn use_program(&mut self, program: &Endpoint, cx: &mut Context<Self>) {
        if !current(cx).agreed(program) {
            self.asks = Some(program.clone());
            return cx.notify();
        }
        self.agree(program, cx);
    }

    fn agree(&mut self, program: &Endpoint, cx: &mut Context<Self>) {
        self.asks = None;
        // (One there is already, of the app's or of theirs, needs no file.)
        let is_there = current(cx).endpoint(&program.name).or(dry_core::models::shipped_endpoint(&program.name)) == Some(program);
        let kept = match is_there {
            true => Ok(()),
            false => ink::try_keep("save", json!({ "kind": "model", "name": program.name, "text": text_of(program) }), cx),
        };
        match kept.and_then(|()| keep_yes(program, cx)) {
            Ok(()) => self.is_used(&program.name, cx),
            Err(problem) => self.problem = Some(problem),
        }
        cx.notify();
    }

    fn use_line(&mut self, cx: &mut Context<Self>) {
        let line = self.line.read(cx).value().trim().to_string();
        let (file, arguments) = line.split_once(char::is_whitespace).unwrap_or((&line, ""));
        if programs::find(file).is_none() {
            self.problem = Some(language(cx).fill(word::MODELS_NO_PROGRAM, &[("program", file)]));
            return cx.notify();
        }
        let name = free_name(file, &current(cx));
        let text = typed(file, arguments);
        match Endpoint::read(&name, &text) {
            Ok(program) => self.use_program(&program, cx),
            Err(problems) => {
                self.problem = Some(problems.join("\n"));
                cx.notify();
            }
        }
    }

    fn is_used(&mut self, name: &str, cx: &mut Context<Self>) {
        swap::to(name, cx);
        cx.emit(Closed);
    }

    // ── Drawn ────────────────────────────────────────────────────────────

    fn offer(&self, at: usize, offer: &Offer, is_typed: bool, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let kept = offer.clone();
        let words = ink.say.say(word::MODELS_USE);
        let id = SharedString::from(format!("use {at} {} {}", offer.base, offer.model.name));
        let button = Button::new(id).debug_selector(move || format!("use-found-{at}")).small().label(words).accessibility_label(format!("{words}: {}", offer.model.name)).on_click(cx.listener(move |add, _, _, cx| match is_typed {
            true => add.use_there(&kept, cx),
            false => add.use_it(&kept, cx),
        }));
        let about = offer.model.holds.map(|holds| super::page::reads(holds, ink.say));
        row(offer.model.name.clone(), about, button.into_any_element(), ink)
    }

    /// The models of a list, the first of them, and a box to find one by its name when there are more.
    fn offers(&self, offers: &[Offer], is_typed: bool, ink: &Ink, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let wanted = self.filter.read(cx).value().trim().to_lowercase();
        let is_long = offers.len() > SHOWN;
        let matching: Vec<&Offer> = offers.iter().filter(|offer| !is_long || offer.model.name.to_lowercase().contains(&wanted)).collect();
        let mut lines: Vec<AnyElement> = Vec::new();
        if is_long {
            lines.push(Input::new(&self.filter).small().into_any_element());
        }
        lines.extend(matching.iter().take(SHOWN).enumerate().map(|(at, offer)| self.offer(at, offer, is_typed, ink, cx)));
        let left = matching.len().saturating_sub(SHOWN);
        lines.extend((left > 0).then(|| ink.note(ink.say.fill(word::MODELS_AND_MORE, &[("count", &left.to_string())])).into_any_element()));
        lines
    }

    fn found(&self, ink: &Ink, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let now = current(cx);
        let mut lines: Vec<AnyElement> = Vec::new();
        let fresh = |offers: &[Offer]| offers.iter().filter(|offer| offer.yours(&now).is_none()).cloned().collect::<Vec<_>>();
        let programs: Vec<&Endpoint> = self.programs.iter().copied().filter(|program| now.endpoint(&program.name).is_none()).collect();
        match &self.here {
            Look::Found(offers) => {
                let new = fresh(offers);
                if !new.is_empty() {
                    lines.push(ink.hint(word::MODELS_ON_THIS_COMPUTER).into_any_element());
                    lines.extend(self.offers(&new, false, ink, cx));
                } else if programs.is_empty() {
                    lines.push(ink.hint(word::MODELS_ALL_YOURS).into_any_element());
                }
            }
            Look::Asking => {
                lines.push(ink.hint(word::MODELS_LOOKING).into_any_element());
                lines.extend(self.browser_asks.then(|| ink.hint(word::CONNECT_BEFORE_HERE).into_any_element()));
            }
            // (Beside a program that can be used, no server is no trouble.)
            Look::None(Away::NoneHere) if !programs.is_empty() => {}
            Look::None(away) => lines.extend(why_none(away, ink.say).into_iter().map(|line| ink.note(line).text_color(ink.ink).into_any_element())),
            Look::NotYet => {}
        }
        let mut servers: Vec<&str> = self.more.iter().map(|offer| offer.base.as_str()).collect();
        servers.dedup();
        for server in servers {
            let new = fresh(&self.more.iter().filter(|offer| offer.base == server).cloned().collect::<Vec<_>>());
            if !new.is_empty() {
                let host = dry_core::models::host(server).unwrap_or(server);
                lines.push(ink.note(ink.say.fill(word::MODELS_MORE_FROM, &[("server", host)])).into_any_element());
                lines.extend(self.offers(&new, false, ink, cx));
            }
        }
        // Below what costs nothing and stays here.
        lines.extend((!programs.is_empty()).then(|| ink.hint(word::MODELS_PROGRAMS_HERE).into_any_element()));
        for program in programs {
            let kept = program.clone();
            let words = ink.say.say(word::MODELS_USE);
            let name = called(&dry_core::models::of_endpoint(program), ink.say);
            let id = SharedString::from(format!("use {}", program.name));
            let button = Button::new(id.clone()).debug_selector(move || id.to_string()).small().label(words).accessibility_label(format!("{words}: {name}")).on_click(cx.listener(move |add, _, _, cx| add.use_program(&kept, cx)));
            lines.push(row(name, None, button.into_any_element(), ink));
        }
        lines.extend(self.on_the_computer(ink, cx));
        let mut ways: Vec<AnyElement> = Vec::new();
        let button = |id: &'static str, says: Word| Button::new(id).debug_selector(move || id.into()).small().label(ink.say.say(says));
        let can_look = can_look_here() && !matches!(self.here, Look::None(Away::Never));
        if can_look {
            let is_first = self.here == Look::NotYet;
            let look = button("look-here", if is_first { word::MODELS_LOOK_HERE } else { word::MODELS_LOOK_AGAIN }).disabled(self.here == Look::Asking);
            ways.push(look.when(is_first, |look| look.primary()).on_click(cx.listener(|add, _, _, cx| add.look_here(cx))).into_any_element());
        }
        ways.push(button("type-address", word::MODELS_TYPE_ADDRESS).on_click(cx.listener(|add, _, _, cx| add.go(Way::Address, cx))).into_any_element());
        if programs::CAN_BE_RUN {
            ways.push(button("type-program", word::MODELS_OTHER_PROGRAM).on_click(cx.listener(|add, _, _, cx| add.go(Way::Program, cx))).into_any_element());
        }
        lines.push(h_flex().flex_wrap().gap(ink.gap[0]).children(ways).into_any_element());
        lines
    }

    /// The same rows for the computer this page is paired with: it runs them, not the browser.
    fn on_the_computer(&self, ink: &Ink, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(computer) = &self.computer else {
            return paired::why_none(cx).map(|why| ink.note(ink.say.say(why)).into_any_element()).into_iter().collect();
        };
        let named = [("computer", computer.computer.as_str())];
        let now = current(cx);
        let mut lines: Vec<AnyElement> = Vec::new();
        for (says, thinkers) in [(word::MODELS_FOUND_THERE, &self.beside), (word::MODELS_PROGRAMS_THERE, &computer.thinkers)] {
            let new: Vec<&Thinker> = thinkers.iter().filter(|one| paired::offer(one).yours(&now).is_none()).collect();
            lines.extend((!new.is_empty()).then(|| ink.note(ink.say.fill(says, &named)).into_any_element()));
            for one in new {
                let words = ink.say.say(word::MODELS_USE);
                let name = dry_core::models::shipped_endpoint(&one.name).map_or(one.name.clone(), |preset| called(&dry_core::models::of_endpoint(preset), ink.say));
                let id = SharedString::from(format!("use there {}", one.name));
                let kept = one.clone();
                let button = Button::new(id.clone()).debug_selector(move || id.to_string()).small().label(words).accessibility_label(format!("{words}: {name}")).disabled(!one.there || !computer.may_use);
                let about = Some(paired::about(one, &computer.computer, ink.say)).filter(|about| !about.is_empty());
                lines.push(row(name, about, button.on_click(cx.listener(move |add, _, _, cx| add.use_there_too(&kept, cx))).into_any_element(), ink));
            }
        }
        if !computer.may_use {
            lines.push(ink.note(ink.say.fill(word::MODELS_ONLY_WATCHES, &named)).text_color(ink.warn).into_any_element());
        }
        lines
    }

    fn address(&self, ink: &Ink, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut lines = vec![ink.hint(word::CONNECT_ADDRESS).into_any_element(), Input::new(&self.base).into_any_element()];
        lines.extend(self.key_box(Some(word::CONNECT_KEY), ink, cx));
        let is_asking = self.there == There::Asking;
        let find = Button::new("find-models").debug_selector(|| "find-models".into()).label(ink.say.say(word::CONNECT_FIND)).primary().disabled(is_asking).on_click(cx.listener(|add, _, _, cx| add.ask_there(cx)));
        lines.push(h_flex().flex_wrap().gap(ink.gap[0]).child(find).children(self.back(ink, cx)).into_any_element());
        match &self.there {
            There::NotYet => {}
            There::Asking => {
                lines.push(ink.hint(word::CONNECT_ASKING).into_any_element());
                lines.extend(self.browser_asks.then(|| ink.hint(word::CONNECT_BEFORE_HERE).into_any_element()));
            }
            // (Its address stands in the box: only the key is missing.)
            There::Failed(Trouble::KeyRefused { .. }, false) => lines.push(ink.hint(word::CONNECT_KEY_NEXT).text_color(ink.warn).into_any_element()),
            There::Found(offers) => {
                lines.extend(self.offers(offers, true, ink, cx));
                // (A server may keep one out of its list, and answer for it all the same.)
                let typed = Button::new("type-name").debug_selector(|| "type-name".into()).small().ghost().label(ink.say.say(word::MODELS_NOT_IN_LIST)).on_click(cx.listener(|add, _, _, cx| {
                    add.there = There::Nameless;
                    add.focuses = true;
                    cx.notify();
                }));
                lines.push(h_flex().child(typed).into_any_element());
            }
            There::Failed(trouble, had_key) => {
                lines.extend(explained(trouble, *had_key, ink.say).into_iter().map(|line| ink.note(line).text_color(ink.warn).into_any_element()));
            }
            There::Nameless => {
                lines.push(ink.hint(word::MODELS_NAMELESS).into_any_element());
                lines.push(Input::new(&self.name).into_any_element());
                lines.push(ink.hint(word::MODELS_ASKED_FIRST).into_any_element());
                let kinds = Api::ALL.map(|api| {
                    let words = match api {
                        Api::Chat => word::CONNECT_CHAT_API,
                        Api::Messages => word::CONNECT_MESSAGES_API,
                    };
                    Button::new(api.name()).small().label(ink.say.fill(word::MODELS_USE_AS, &[("kind", ink.say.say(words))])).on_click(cx.listener(move |add, _, _, cx| add.use_typed(Some(api), cx)))
                });
                lines.push(h_flex().flex_wrap().gap(ink.gap[0]).children(kinds).into_any_element());
            }
        }
        lines
    }

    /// The box for a key, where it stays, and on a Mac whether it is kept.
    fn key_box(&self, says: Option<Word>, ink: &Ink, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let stays = if cfg!(target_family = "wasm") { ink.note(ink.say.fill(word::CONNECT_KEY_IN_PAGE, &[("site", &site())])) } else { ink.hint(word::CONNECT_KEY_IN_APP) };
        let mut lines = Vec::new();
        lines.extend(says.map(|says| ink.hint(says).into_any_element()));
        lines.extend([Input::new(&self.key).into_any_element(), stays.into_any_element()]);
        if keys::CAN_BE_KEPT {
            let keeps = Checkbox::new("keep-key").label(ink.say.say(word::CONNECT_KEEP_KEY)).checked(self.keeps_key).on_click(cx.listener(|add, keeps: &bool, _, cx| {
                add.keeps_key = *keeps;
                cx.notify();
            }));
            lines.push(h_flex().child(keeps).into_any_element());
        }
        lines
    }

    fn back(&self, ink: &Ink, cx: &mut Context<Self>) -> Option<Button> {
        finds_any(cx).then(|| Button::new("add-back").small().ghost().label(ink.say.say(word::MODELS_BACK)).on_click(cx.listener(|add, _, _, cx| add.go(Way::Found, cx))))
    }

    fn program(&self, ink: &Ink, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let use_it = Button::new("use-line").small().primary().label(ink.say.say(word::MODELS_USE)).on_click(cx.listener(|add, _, _, cx| add.use_line(cx)));
        vec![
            ink.hint(word::MODELS_ITS_LINE).into_any_element(),
            Input::new(&self.line).into_any_element(),
            ink.hint(word::MODELS_ABOUT_LINE).into_any_element(),
            h_flex().gap(ink.gap[0]).child(use_it).children(self.back(ink, cx)).into_any_element(),
        ]
    }

    /// The key of one the person has, again.
    fn key_form(&self, id: &str, ink: &Ink, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let now = current(cx);
        let Some(model) = now.model(id).ok() else { return Vec::new() };
        let host = now.endpoint(id).and_then(|endpoint| dry_core::models::host(&endpoint.address)).unwrap_or_default().to_string();
        let kept = id.to_string();
        let go_on = Button::new("key-go-on").debug_selector(|| "key-go-on".into()).small().primary().label(ink.say.say(word::MODELS_GO_ON)).on_click(cx.listener(move |add, _, _, cx| add.key_again(kept.clone(), cx)));
        let another = Button::new("use-another").small().ghost().label(ink.say.say(word::MODELS_USE_ANOTHER)).on_click(cx.listener(|add, _, _, cx| {
            add.others(cx);
        }));
        let mut lines = vec![ink.note(ink.say.fill(word::MODELS_KEY_AGAIN, &[("model", &called(model, ink.say)), ("server", &host)])).text_color(ink.ink).into_any_element()];
        lines.extend(self.key_box(None, ink, cx));
        lines.push(h_flex().flex_wrap().gap(ink.gap[0]).child(go_on).child(another).into_any_element());
        lines
    }

    /// What a program may do, and what is left of its own, before it is started the first time.
    fn question(&self, program: &Endpoint, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let agreed = program.clone();
        self.asked_of(program, None, move |add, cx| add.agree(&agreed, cx), ink, cx)
    }

    /// The question about `program`, that the computer named runs, if it is not this one.
    fn asked_of(&self, program: &Endpoint, there: Option<(&str, String)>, on_yes: impl Fn(&mut Self, &mut Context<Self>) + 'static, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let model = dry_core::models::of_endpoint(program);
        // Whose account pays and where the words go stands in the question itself, not only on the row before it.
        let (name, is) = (called(&model, ink.say), about(&model, ink.say));
        let left = program.program.as_ref().map(|one| one.left.clone()).filter(|left| !left.is_empty());
        let left = left.map_or(ink.say.say(word::MODELS_LEFT_OWN).to_string(), |left| ink.say.of(&left).map(str::to_string).unwrap_or(left));
        let (computer, line) = match there {
            Some((computer, line)) => (Some(computer), line),
            None => (None, program.program.as_ref().map(|one| one.line()).unwrap_or_default()),
        };
        let title = match computer {
            Some(computer) => ink.say.fill(word::MODELS_ASK_THERE, &[("name", &name), ("computer", computer)]),
            None => ink.say.fill(word::MODELS_ASK_PROGRAM, &[("name", &name)]),
        };
        let there = computer.map(|computer| ink.note(ink.say.fill(word::MODELS_RUNS_THERE, &[("computer", computer)])).text_color(ink.ink));
        let yes = Button::new("program-yes").small().primary().label(ink.say.fill(word::MODELS_USE_NAMED, &[("name", &name)])).on_click(cx.listener(move |add, _, _, cx| on_yes(add, cx)));
        let no = Button::new("program-no").small().label(ink.say.say(word::MODELS_NO)).on_click(cx.listener(|add, _, _, cx| {
            add.refuse(cx);
        }));
        ink.panel()
            .id("program-asks")
            .role(gpui::Role::Alert)
            .child(ink.heading(title))
            .child(ink.note(is).text_color(ink.ink))
            .child(ink.note(left).text_color(ink.ink))
            .children(there)
            .child(ink.note(line).in_style(&ink.note_code))
            .child(h_flex().flex_wrap().gap(ink.gap[0]).child(yes).child(no))
            .into_any_element()
    }
}

/// A row: what it is called, what is said of it, and its press.
fn row(name: String, about: Option<String>, press: AnyElement, ink: &Ink) -> AnyElement {
    let words = v_flex().flex_1().min_w(gpui::rems(10.)).child(div().w_full().child(SharedString::from(name))).children(about.map(|about| ink.note(about)));
    h_flex().w_full().gap(ink.gap[1]).justify_between().child(words).child(div().flex_none().child(press)).into_any_element()
}

/// A program of the person's own as its file.
fn text_of(program: &Endpoint) -> String {
    let one = program.program.clone().unwrap_or_default();
    format!("## endpoint\n- api: command\n- program: {}\n- arguments: {}\n", one.file, one.arguments)
}

/// The person's yes to a program's whole line. By no tool: it is theirs alone to give.
fn keep_yes(program: &Endpoint, cx: &mut App) -> Result<(), String> {
    let line = program.program.as_ref().map(|one| one.line()).unwrap_or_default();
    crate::with_store(cx, |store| {
        let mut preferences: dry_core::Preferences = crate::state::changeable(crate::state::read_or_new(store, crate::state::PREFERENCES))?;
        preferences.parameters.insert(kept_as(&program.name, super::AGREED), line.clone());
        crate::state::write(store, crate::state::PREFERENCES, None, &preferences)
    })??;
    crate::reload(cx)
}

/// Whether there is a place where models are found: this computer, or the one this page is paired with.
fn finds_any(cx: &App) -> bool {
    can_look_here() || programs::CAN_BE_RUN || paired::computer(cx).is_some()
}

/// The site the app's page is from; nothing in a window.
fn site() -> String {
    #[cfg(target_family = "wasm")]
    return engine::inference::page::origin();
    #[cfg(not(target_family = "wasm"))]
    String::new()
}

impl Render for Add {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ink = Ink::of(cx);
        if std::mem::take(&mut self.empties_key) {
            self.key.update(cx, |key, cx| key.set_value("", window, cx));
        }
        ink::hint!(self.base, ink.say.say(word::CONNECT_ADDRESS_HINT), window, cx);
        let key_hint = if matches!(self.way, Way::KeyFor(_)) { "" } else { ink.say.say(word::CONNECT_KEY_HINT) };
        ink::hint!(self.key, key_hint, window, cx);
        ink::hint!(self.name, ink.say.say(word::MODELS_ITS_NAME), window, cx);
        ink::hint!(self.filter, ink.say.say(word::CONNECT_FILTER), window, cx);
        if std::mem::take(&mut self.focuses) {
            let first = match self.way {
                Way::Program => &self.line,
                Way::KeyFor(_) => &self.key,
                Way::Address if matches!(self.there, There::Failed(Trouble::KeyRefused { .. }, _)) => &self.key,
                Way::Address if self.there == There::Nameless => &self.name,
                _ => &self.base,
            };
            first.read(cx).focus_handle(cx).focus(window, cx);
        }
        let way = self.way.clone();
        let lines = match &way {
            // The one question alone.
            _ if self.asks.is_some() || self.asks_there.is_some() => Vec::new(),
            Way::Found | Way::YesFor(_) => self.found(&ink, cx),
            Way::Address => self.address(&ink, cx),
            Way::Program => self.program(&ink, cx),
            Way::KeyFor(id) => self.key_form(id, &ink, cx),
        };
        let title = ink.say.say(if matches!(way, Way::KeyFor(_)) { word::MODELS_ITS_KEY } else { word::MODELS_ADD });
        let close = self.can_close.then(|| Button::new("add-close").debug_selector(|| "add-close".into()).small().ghost().label(ink.say.say(word::MODELS_CLOSE)).on_click(cx.listener(|_, _, _, cx| cx.emit(Closed))));
        let asks = self.asks.clone().map(|program| self.question(&program, &ink, cx));
        let asks_there = self.asks_there.clone().and_then(|one| {
            // (The line shown is the one that computer would start: its yes is to that.)
            let program = dry_core::models::shipped_endpoint(&one.name)?;
            let computer = self.computer.as_ref().map(|there| there.computer.clone()).unwrap_or_default();
            Some(self.asked_of(program, Some((&computer, one.line.clone())), move |add, cx| add.agree_there(&one, cx), &ink, cx))
        });
        let problem = self.problem.clone().map(|problem| ink.note(problem).text_color(ink.warn));
        ink.panel()
            .w_full()
            .child(h_flex().w_full().justify_between().child(div().in_style(&ink.heading).child(title)).children(close))
            .children(asks)
            .children(asks_there)
            .children(problem)
            .children(lines)
            .child(ink.hint(word::CONNECT_PRIVACY))
    }
}

// ── Where a model is needed and there is none ────────────────────────────

/// The page of the work that instances do, here or on the computer that is steered.
const HOME: &str = "home";

/// The computer that is steered from here, by its name.
fn steers(cx: &App) -> Option<String> {
    #[cfg(not(target_family = "wasm"))]
    return crate::connect::steers(cx);
    #[cfg(target_family = "wasm")]
    return paired::computer(cx).map(|(name, _)| name);
}

/// The element `add-model`: nothing, while a model can be asked. Nor on the home page or the super agent's while the
/// work it shows is another computer's, which has models of its own.
pub fn draw(id: &str, kept: &mut Typed, cx: &mut App) -> AnyElement {
    let is_of_work = cx.try_global::<CurrentSource>().is_some_and(|source| [HOME, crate::quests::ask::PAGE].contains(&&*source.0.name));
    if is_of_work && steers(cx).is_some() {
        return div().into_any_element();
    }
    let needs: Entity<Needs> = kept.get_or_make(id, || cx.new(Needs::new));
    div().w_full().child(needs).into_any_element()
}

/// Only the key the person types is missing of this one.
pub fn lacks_its_key(now: &super::Current, id: &str, cx: &App) -> bool {
    now.endpoint(id).is_some_and(|endpoint| endpoint.asks_key && think::why_not(endpoint).is_none() && !keys::held(&endpoint.address, cx).is_set())
}

/// The card where a model is wanted: what is missing, and the adding once it is pressed.
pub struct Needs {
    add: Option<Entity<Add>>,
    /// The person asked for it, while a model thinks already.
    is_wanted: bool,
}

impl Needs {
    pub fn new(cx: &mut Context<Self>) -> Needs {
        cx.observe_global::<CurrentModels>(|_, cx| cx.notify()).detach();
        cx.observe_global::<Changed>(Needs::look).detach();
        cx.observe_global::<super::CurrentModels>(Needs::look).detach();
        cx.observe_global::<Wanted>(|_, cx| cx.notify()).detach();
        Needs { add: None, is_wanted: false }
    }

    /// The key may have been typed, or another picked, on another page: what was asked for here is asked no more.
    fn look(&mut self, cx: &mut Context<Self>) {
        if think::in_force(cx).is_connected() && !self.is_open(cx) {
            self.add = None;
        }
        cx.notify();
    }

    /// The adding stands there though a model thinks: somebody wants another.
    pub fn is_open(&self, cx: &App) -> bool {
        cx.has_global::<Wanted>() || self.is_wanted && self.add.is_some()
    }

    fn open(&mut self, one: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let add = cx.new(|cx| match one {
            Some(id) => Add::for_one(id, window, cx),
            None => Add::new(window, cx),
        });
        cx.subscribe(&add, |needs: &mut Needs, _, _: &Closed, cx| {
            (needs.add, needs.is_wanted) = (None, false);
            cx.notify();
        })
        .detach();
        self.add = Some(add);
        cx.notify();
    }
}

impl Render for Needs {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ink = Ink::of(cx);
        let now = current(cx);
        if let Some(one) = take_wanted(cx) {
            self.open(one.as_deref(), window, cx);
            self.is_wanted = true;
        }
        if think::in_force(cx).is_connected() && !self.is_open(cx) {
            self.add = None;
            return swap::told(&ink, cx).unwrap_or_else(|| div().into_any_element());
        }
        let picked = now.picks.think.clone();
        let locked = picked.clone().filter(|id| now.wants_yes(id) || lacks_its_key(&now, id, cx));
        // Its key alone is missing, or a yes: what asks for it is there at once.
        if let Some(id) = locked.filter(|_| self.add.is_none()) {
            self.open(Some(&id), window, cx);
            if let Some(add) = &self.add {
                add.update(cx, |add, _| (add.can_close, add.focuses) = (false, false));
            }
        }
        if let Some(add) = &self.add {
            return add.clone().into_any_element();
        }
        // One of theirs that can be asked is one press away.
        let theirs: Vec<&dry_core::models::Model> = now.models.iter().filter(|model| model.roles.contains(&Role::Think) && Some(&model.id) != picked.as_ref() && think::of(&model.id, &now, cx).is_some_and(|settings| settings.is_connected())).take(3).collect();
        let why = match &picked {
            Some(id) if now.model(id).is_err() => ink.say.fill(word::MODELS_GONE, &[("model", id)]),
            Some(id) => ink.say.fill(word::MODELS_CANNOT_NOW, &[("model", &now.model(id).map_or(id.clone(), |model| called(model, ink.say)))]),
            None => ink.say.say(if theirs.is_empty() { word::MODELS_NEEDS_ONE } else { word::MODELS_NOBODY_NOW }).to_string(),
        };
        let add = Button::new("add-model").debug_selector(|| "add-model".into()).when(theirs.is_empty(), |add| add.primary()).label(ink.say.say(word::MODELS_ADD)).on_click(cx.listener(|needs, _, window, cx| needs.open(None, window, cx)));
        let theirs: Vec<Button> = theirs.into_iter().enumerate().map(|(at, model)| {
            let id = model.id.clone();
            Button::new(SharedString::from(format!("needs {id}"))).when(at == 0, |first| first.primary()).label(ink.say.fill(word::MODELS_USE_NAMED, &[("name", &called(model, ink.say))])).on_click(move |_, _, cx| swap::to(&id, cx))
        }).collect();
        // On a phone that steers a computer full of models, nothing else would tell why.
        let there = steers(cx).map(|server| ink.note(ink.say.fill(word::MODELS_WORK_IS_THERE, &[("server", &server)])));
        ink.panel().w_full().child(ink.note(why).text_color(ink.ink)).children(there).child(h_flex().flex_wrap().gap(ink.gap[0]).children(theirs).child(add)).into_any_element()
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
#[path = "add_tests.rs"]
mod tests;
