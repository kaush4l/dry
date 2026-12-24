//! page.rs: where the person picks who hears, who speaks and who thinks (`ui/elements/models.md`), and
//! sets what each model says can be set of it. No model, no source and no parameter is named here: the
//! rows and the controls are made of the models' own files.
//!
//! | a parameter's kind | its control |
//! |---|---|
//! | `number` | less and more, by its step, with its unit |
//! | `one-of`, `voice` | a menu |
//! | `switch` | on and off |
//! | `words`, a server's `voice` | a box; Enter keeps it |

use std::collections::BTreeMap;
use std::time::Duration;

use dry_core::models::{Kind, Model, Only, Parameter, ROLES, Role, Runs, host as host_of};
use dry_core::ui::word;
use gpui::{AnyElement, App, AppContext as _, Context, Entity, Global, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::{Disableable as _, Sizable as _, h_flex, v_flex};
use serde_json::json;

use super::{Current, CurrentModels, Stand, current, kept, megabytes, said, stand_of};
use crate::chat::ink::{Changed, Ink, keep};
use crate::components::Typed;
use crate::host;
use crate::text::InStyle as _;

/// How often what is fetched or read into memory is looked at, while something is.
pub const LOOKS: Duration = Duration::from_millis(250);

/// What a fetch or a load came to, until the next press.
#[derive(Default)]
pub struct Told(pub Option<String>);
impl Global for Told {}

pub fn tell(problem: String, cx: &mut App) {
    crate::report(&problem);
    cx.set_global(Told(Some(problem)));
}

pub fn draw(id: &str, typed: &mut Typed, cx: &mut App) -> AnyElement {
    typed.get_or_make(id, || cx.new(Models::new)).into_any_element()
}

struct Models {
    current: Current,
    /// How each stands for its role, as it was last looked at: that asks the disk and the device, which
    /// no drawing of a page may do.
    stands: BTreeMap<(&'static str, String), (Stand, bool)>,
    /// The person is asked whether to fetch this one.
    asks: Option<String>,
    /// The boxes for words, by what they are kept under.
    boxes: BTreeMap<String, Entity<InputState>>,
    /// It looks again and again, while something goes on.
    is_watching: bool,
}

impl Models {
    fn new(cx: &mut Context<Self>) -> Models {
        cx.observe_global::<CurrentModels>(Models::look).detach();
        cx.observe_global::<Told>(Models::look).detach();
        // (The chat's server was connected, or left.)
        cx.observe_global::<Changed>(Models::look).detach();
        let mut page = Models { current: Current::default(), stands: BTreeMap::new(), asks: None, boxes: BTreeMap::new(), is_watching: false };
        page.look(cx);
        page
    }

    /// See how each stands now, and go on looking while something is fetched or read into memory.
    fn look(&mut self, cx: &mut Context<Self>) {
        self.current = current(cx);
        let folder = self.current.folder.as_deref();
        let of_role = |role: Role| self.current.models.iter().filter(move |model| model.roles.contains(&role)).map(move |model| (role, model));
        let stands = ROLES.into_iter().flat_map(of_role).map(|(role, model)| ((role.name(), model.id.clone()), (stand_of(&self.current, role, model, cx), kept_some(folder, model))));
        self.stands = stands.collect();
        if goes_on(&self.current) {
            self.watch(cx);
        }
        cx.notify();
    }

    // ── What a press does ────────────────────────────────────────────────

    fn pick(&mut self, role: Role, id: &str, cx: &mut Context<Self>) {
        cx.set_global(Told(None));
        match role {
            Role::Think => keep("change_model", json!({ "model": id }), cx),
            _ => keep("set_voice", json!({ role.name(): id }), cx),
        }
    }

    fn set(role: Role, model: &str, key: &str, value: String, cx: &mut App) {
        let with = json!({ "model": model, "option": key, "value": value });
        keep(if role == Role::Think { "change_model" } else { "set_voice" }, with, cx);
    }

    /// The person said yes to this one.
    fn fetch(&mut self, model: Model, cx: &mut Context<Self>) {
        self.asks = None;
        let Some(folder) = current(cx).folder else { return };
        cx.set_global(Told(None));
        let fetched = cx.background_executor().spawn(async move { host::fetch_model(&folder, &model) });
        cx.spawn(async move |page, cx| {
            let done = fetched.await;
            cx.update(|cx| {
                if let Err(problem) = done {
                    tell(problem, cx);
                }
            });
            // (The page is gone only when the window is.)
            let _ = page.update(cx, Models::look);
        })
        .detach();
        self.watch(cx);
        cx.notify();
    }

    fn stop(&mut self, id: &str, cx: &mut Context<Self>) {
        keep("set_voice", json!({ "model": id, "files": "stop" }), cx);
        self.look(cx);
    }

    fn remove(&mut self, id: &str, cx: &mut Context<Self>) {
        cx.set_global(Told(None));
        keep("set_voice", json!({ "model": id, "files": "remove" }), cx);
        self.look(cx);
    }

    /// Draw again for as long as something is fetched or read into memory.
    fn watch(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.is_watching, true) {
            return;
        }
        cx.spawn(async move |page, cx| {
            cx.background_executor().timer(LOOKS).await;
            // (Looking begins another watch, when there is still something to see.)
            let _ = page.update(cx, |page, cx| {
                page.is_watching = false;
                page.look(cx);
            });
        })
        .detach();
    }

    // ── What is drawn ────────────────────────────────────────────────────

    fn role(&mut self, role: Role, current: &Current, ink: &Ink, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (title, about) = match role {
            Role::Listen => (word::MODELS_LISTEN, word::MODELS_ABOUT_LISTEN),
            Role::Speak => (word::MODELS_SPEAK, word::MODELS_ABOUT_SPEAK),
            Role::Think => (word::MODELS_THINK, word::MODELS_ABOUT_THINK),
        };
        let picked = current.picked(role).id.clone();
        let mut of_role: Vec<Model> = current.models.iter().filter(|model| model.roles.contains(&role)).cloned().collect();
        // What the device brings is first: nothing is to be done for it.
        of_role.sort_by_key(|model| model.runs != Runs::System);
        let rows: Vec<AnyElement> = of_role.iter().map(|model| self.model(role, model, model.id == picked, current, ink, window, cx)).collect();
        v_flex()
            .w_full()
            .gap(ink.gap[1])
            .child(v_flex().child(div().in_style(&ink.heading).child(ink.say.say(title))).child(ink.note(ink.say.say(about).to_string())))
            .children(rows)
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)] // one row's own: who, how it is, and what it is drawn with
    fn model(&mut self, role: Role, model: &Model, is_picked: bool, current: &Current, ink: &Ink, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some((stand, has_some)) = self.stands.get(&(role.name(), model.id.clone())).cloned() else { return div().into_any_element() };
        let kind = ink.say.say(match model.runs {
            Runs::System => word::MODELS_OF_SYSTEM,
            Runs::Here => word::MODELS_OF_HERE,
            Runs::Server => word::MODELS_OF_SERVER,
            Runs::Command => word::MODELS_OF_COMMAND,
        });
        let languages = (!model.languages.is_empty()).then(|| ink.say.fill(word::MODELS_LANGUAGES, &[("languages", &model.languages.join(", "))]));
        let goes_to = current.sends_away(model).then(|| ink.say.fill(word::MODELS_GOES_TO, &[("server", host_of(&model.address).unwrap_or_default())]));
        let state = format!("{}. {}", kind_first(kind), said(&stand, ink.say));
        let words = v_flex()
            .flex_1()
            // Narrower than this, what can be pressed goes under it.
            .min_w(gpui::rems(14.))
            .child(div().child(SharedString::from(model.name.clone())))
            .child(ink.note(model.about.clone()))
            .child(ink.note(state))
            .children([languages, goes_to].into_iter().flatten().map(|line| ink.note(line)));
        let row = h_flex().w_full().flex_wrap().items_start().gap(ink.gap[1]).child(words).child(self.presses(role, model, is_picked, &stand, has_some, ink, cx));
        let asks = (self.asks.as_ref() == Some(&model.id)).then(|| self.question(role, model, ink, cx));
        let settings = if is_picked { self.settings(role, model, current, ink, window, cx) } else { None };
        // The app's own is what the super agent asks anyway; each of the others only where this says so.
        let may = (!is_picked && role == Role::Think && super::think::why_not(model).is_none()).then(|| model.parameters.iter().find(|one| one.key == super::think::MAY_BE_PICKED)).flatten().map(|one| self.parameter(role, model, one, current, ink, window, cx));
        v_flex()
            .id(named(role, model, "row"))
            .w_full()
            .gap(ink.gap[1])
            .p(ink.inset[1])
            .rounded(ink.round)
            .border_1()
            .border_color(if is_picked { ink.accent } else { ink.line })
            .child(row)
            .children(asks)
            .children(settings)
            .children(may)
            .into_any_element()
    }

    /// The buttons of a row: only those that do something for a model that stands so.
    #[allow(clippy::too_many_arguments)] // as `model`
    fn presses(&mut self, role: Role, model: &Model, is_picked: bool, stand: &Stand, has_some: bool, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let say = ink.say;
        // What it does and to whom: the words on it are the same in every row.
        let button = |what: &str, words: String| Button::new(named(role, model, what)).small().accessibility_label(format!("{words}: {}", model.name)).label(words);
        let id = model.id.clone();
        let use_it = |cx: &mut Context<Self>| {
            let id = id.clone();
            button("use", say.say(if is_picked { word::MODELS_USED } else { word::MODELS_USE }).to_string()).disabled(is_picked).on_click(cx.listener(move |page, _, _, cx| page.pick(role, &id, cx)))
        };
        let is_ours = model.runs == Runs::Here;
        let mut presses = Vec::new();
        match stand {
            // The device's own can be gone back to, whatever it lacks now; and who is in use says so.
            Stand::Not(_) if model.runs != Runs::System && !is_picked => {}
            Stand::NotFetched { bytes, have } => {
                let words = if *have > 0 { say.say(word::MODELS_GO_ON).to_string() } else { say.fill(word::MODELS_FETCH, &[("bytes", &megabytes(*bytes))]) };
                let asked = id.clone();
                presses.push(button("fetch", words).on_click(cx.listener(move |page, _, _, cx| {
                    page.asks = Some(asked.clone());
                    cx.notify();
                })));
            }
            Stand::Fetching { .. } => {
                let id = id.clone();
                presses.push(button("stop", say.say(word::MODELS_STOP).to_string()).on_click(cx.listener(move |page, _, _, cx| page.stop(&id, cx))));
            }
            _ => presses.push(use_it(cx)),
        }
        if is_ours && has_some && !is_picked {
            presses.push(button("remove", say.say(word::MODELS_REMOVE).to_string()).ghost().on_click(cx.listener(move |page, _, _, cx| page.remove(&id, cx))));
        }
        h_flex().flex_none().gap(ink.gap[0]).children(presses).into_any_element()
    }

    /// What is fetched, from where, how much of it and under which licence, before the first byte.
    fn question(&mut self, role: Role, model: &Model, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let (bytes, memory) = (megabytes(model.bytes()), format!("{} MB", model.memory));
        let words = ink.say.fill(word::MODELS_ASK, &[("bytes", &bytes), ("hosts", &model.hosts().join(", ")), ("licences", &model.licences().join(", ")), ("memory", &memory)]);
        let fetched = model.clone();
        let yes = Button::new(named(role, model, "yes")).small().primary().label(ink.say.say(word::MODELS_YES)).on_click(cx.listener(move |page, _, _, cx| page.fetch(fetched.clone(), cx)));
        let no = Button::new(named(role, model, "no")).small().label(ink.say.say(word::MODELS_NO)).on_click(cx.listener(|page, _, _, cx| {
            page.asks = None;
            cx.notify();
        }));
        v_flex()
            .id(named(role, model, "asks"))
            .role(gpui::Role::Alert)
            .gap(ink.gap[1])
            .p(ink.inset[1])
            .rounded(ink.round)
            .bg(ink.panel)
            .child(div().in_style(&ink.small).child(words))
            .child(h_flex().gap(ink.gap[0]).child(yes).child(no))
            .into_any_element()
    }

    /// What can be set of the model in use, as its file says; or the way to where it is set.
    fn settings(&mut self, role: Role, model: &Model, current: &Current, ink: &Ink, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        // Where the rest is set on another page, what is said of the server's use is still set here.
        let is_elsewhere = !model.set_at.is_empty();
        let way = is_elsewhere.then(|| {
            let page = model.set_at.clone();
            let open = Button::new(named(role, model, "open")).small().label(ink.say.say(word::MODELS_OPEN_CHAT)).on_click(move |_, _, cx| keep("set_preferences", json!({ "page": page }), cx));
            h_flex().flex_wrap().gap(ink.gap[1]).child(ink.note(ink.say.say(word::MODELS_SET_THERE).to_string()).flex_1().min_w(gpui::rems(14.))).child(open).into_any_element()
        });
        // (What the super agent may pick it for says nothing of the one it asks anyway.)
        let is_shown = |one: &&Parameter| {
            one.key != super::think::MAY_BE_PICKED
                && (!is_elsewhere || super::think::is_of_its_use(&one.key))
                && one.role.is_none_or(|of| of == role)
                && match one.only {
                    None => true,
                    Some(Only::Page) => host::IS_A_PAGE,
                    Some(Only::Device) => !host::IS_A_PAGE,
                }
        };
        let set = model.parameters.iter().filter(is_shown).map(|one| self.parameter(role, model, one, current, ink, window, cx));
        let rows: Vec<AnyElement> = way.into_iter().chain(set).collect();
        (!rows.is_empty()).then(|| v_flex().w_full().gap(ink.gap[1]).pt(ink.gap[1]).border_t_1().border_color(ink.line).children(rows).into_any_element())
    }

    #[allow(clippy::too_many_arguments)] // as `model`
    fn parameter(&mut self, role: Role, model: &Model, one: &Parameter, current: &Current, ink: &Ink, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let now = current.values().of(model, one);
        let sets = {
            let (model, key) = (model.id.clone(), one.key.clone());
            move |value: String, cx: &mut App| Models::set(role, &model, &key, value, cx)
        };
        let name = |what: &str| format!("{}: {what}", one.name);
        let control = match &one.kind {
            Kind::Number { least, most, .. } => {
                let step = |at: &str, words: &str, steps: f32| {
                    let next = one.stepped(&now, steps).filter(|next| *next != now);
                    let sets = sets.clone();
                    let is_end = now.parse::<f32>().is_ok_and(|now| if steps < 0. { now <= *least } else { now >= *most });
                    Button::new(named(role, model, &format!("{} {at}", one.key)))
                        .small()
                        .label(if steps < 0. { "−" } else { "+" })
                        .accessibility_label(name(words))
                        .disabled(is_end)
                        .on_click(move |_, _, cx| next.iter().for_each(|next| sets(next.clone(), cx)))
                };
                let shown = match now.as_str() {
                    "" => ink.say.say(word::MODELS_DEFAULT).to_string(),
                    now => format!("{now} {}", one.unit).trim_end().to_string(),
                };
                h_flex()
                    .gap(ink.gap[0])
                    .child(step("less", ink.say.say(word::MODELS_LESS), -1.))
                    .child(div().min_w(gpui::rems(5.)).text_center().in_style(&ink.small).child(shown))
                    .child(step("more", ink.say.say(word::MODELS_MORE), 1.))
                    .into_any_element()
            }
            Kind::Switch => {
                let is_on = now == "on";
                let words = ink.say.say(if is_on { word::MODELS_ON } else { word::MODELS_OFF });
                let next = if is_on { "off" } else { "on" };
                Button::new(named(role, model, &one.key)).small().label(words).accessibility_label(name(words)).toggled(is_on).on_click(move |_, _, cx| sets(next.to_string(), cx)).into_any_element()
            }
            Kind::OneOf(all) => menu(named(role, model, &one.key), &one.name, all.iter().map(|one| (one.clone(), one.clone())).collect(), &now, sets),
            // A server's voices are known to it alone: the name is typed.
            Kind::Voice if model.runs == Runs::Server => self.words(&dry_core::models::kept_as(&model.id, &one.key), &now, sets, window, cx),
            Kind::Voice => {
                let own = (String::new(), ink.say.say(word::MODELS_OWN).to_string());
                let mut names = crate::voice::known_of(model, &current.language);
                names.extend(Some(now.clone()).filter(|now| !now.is_empty()));
                names.sort();
                names.dedup();
                menu(named(role, model, &one.key), &one.name, std::iter::once(own).chain(names.into_iter().map(|name| (name.clone(), name))).collect(), &now, sets)
            }
            Kind::Words => self.words(&dry_core::models::kept_as(&model.id, &one.key), &now, sets, window, cx),
        };
        h_flex()
            .w_full()
            .flex_wrap()
            .gap(ink.gap[1])
            .child(v_flex().flex_1().min_w(gpui::rems(14.)).child(div().in_style(&ink.small).child(SharedString::from(one.name.clone()))).child(ink.note(one.about.clone())))
            .child(div().flex_none().child(control))
            .into_any_element()
    }

    /// A box for words, kept with Enter or when it is left.
    fn words(&mut self, id: &str, now: &str, sets: impl Fn(String, &mut App) + 'static, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let made = self.boxes.entry(id.to_string()).or_insert_with(|| {
            let input = cx.new(|cx| InputState::new(window, cx).default_value(now.to_string()));
            cx.subscribe(&input, move |_, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    sets(input.read(cx).value().to_string(), cx);
                }
            })
            .detach();
            input
        });
        div().w(gpui::rems(14.)).child(Input::new(made).small()).into_any_element()
    }
}

impl Render for Models {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (current, ink) = (self.current.clone(), Ink::of(cx));
        let told = cx.try_global::<Told>().and_then(|told| told.0.clone());
        let told = told.map(|told| div().id("models-told").role(gpui::Role::Alert).w_full().in_style(&ink.small).text_color(ink.warn).child(told));
        let roles: Vec<AnyElement> = ROLES.into_iter().map(|role| self.role(role, &current, &ink, window, cx)).collect();
        v_flex().w_full().gap(ink.gap[2]).children(told).children(roles)
    }
}

/// Some of its files are here, whole or not.
fn kept_some(folder: Option<&std::path::Path>, model: &Model) -> bool {
    folder.is_some_and(|folder| kept::have(folder, model) > 0 && kept::fetching(folder, &model.id).is_none())
}

/// Something of these goes on now: the page is drawn again until it does not.
fn goes_on(current: &Current) -> bool {
    let is_busy = |model: &Model, folder| kept::fetching(folder, &model.id).is_some() || super::run::stage(folder, &model.id) == super::run::Stage::Loading;
    current.folder.as_ref().is_some_and(|folder| current.models.iter().any(|model| is_busy(model, folder)))
}

fn named(role: Role, model: &Model, what: &str) -> SharedString {
    format!("{} {} {what}", role.name(), model.id).into()
}

/// `of this device` as the beginning of a line.
fn kind_first(kind: &str) -> String {
    let mut letters = kind.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

/// A menu of values, each with the words it is shown by.
fn menu(id: SharedString, name: &str, choices: Vec<(String, String)>, now: &str, sets: impl Fn(String, &mut App) + Clone + 'static) -> AnyElement {
    let shown = choices.iter().find(|(value, _)| value == now).map_or(now.to_string(), |(_, words)| words.clone());
    let now = now.to_string();
    Button::new(id)
        .small()
        .accessibility_label(format!("{name}: {shown}"))
        .label(shown)
        .dropdown_caret(true)
        .dropdown_menu(move |menu, _, _| {
            choices.iter().fold(menu.scrollable(true), |menu, (value, words)| {
                let (sets, picks) = (sets.clone(), value.clone());
                menu.item(PopupMenuItem::new(words.clone()).checked(*value == now).on_click(move |_, _, cx| sets(picks.clone(), cx)))
            })
        })
        .into_any_element()
}
