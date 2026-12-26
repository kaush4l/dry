//! page.rs: the page of the models (`ui/elements/models.md`): who thinks, who hears and who speaks, what can be
//! set of each, and the one way to add another (`add.rs`). No model, no source and no parameter is named here:
//! the rows and the controls are made of the models' own files.
//!
//! | a parameter's kind | its control |
//! |---|---|
//! | `number` | less and more, by its step, with its unit; a box where the steps would be too many |
//! | `one-of`, `voice` | a menu |
//! | `switch` | on and off |
//! | `words`, a server's `voice` | a box; Enter keeps it |

use std::collections::BTreeMap;
use std::time::Duration;

use dry_core::models::{Kind, Model, Only, Parameter, Role, Runs, host as host_of};
use dry_core::ui::{Language, word};
use engine::inference::length::From;
use gpui::prelude::FluentBuilder as _;
use gpui::{AnyElement, App, AppContext as _, Context, Entity, Global, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::{Disableable as _, Sizable as _, h_flex, v_flex};
use serde_json::json;

use super::add::{Add, Closed, Wanted, take_wanted};
use super::{Current, CurrentModels, Stand, about, called, current, kept, megabytes, said, shown, stand_of, swap};
use crate::chat::ink::{self, Changed, Ink, keep, try_keep};
use crate::components::Typed;
use crate::host;
use crate::text::InStyle as _;
use crate::view::Probe;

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

/// The roles in the order of the page: who thinks is what is changed most.
const IN_ORDER: [Role; 3] = [Role::Think, Role::Listen, Role::Speak];

/// More steps than this from end to end, and a number is typed.
const MOST_STEPS: f32 = 100.;

pub fn draw(id: &str, typed: &mut Typed, cx: &mut App) -> AnyElement {
    typed.get_or_make(id, || cx.new(Models::new)).into_any_element()
}

struct Models {
    current: Current,
    /// How each stands for its role, as it was last looked at: that asks the disk and the device, which
    /// no drawing of a page may do.
    stands: BTreeMap<(&'static str, String), (Stand, bool)>,
    /// The runs of the engines, each with the model it began with: read from the state, so looked at as `stands` is.
    runs: Vec<(String, String)>,
    /// The person is asked whether to fetch this one.
    asks: Option<String>,
    /// The adding, while it is open: nothing else is shown then.
    add: Option<Entity<Add>>,
    /// The row whose settings are open, and the one the person is asked whether to take away.
    open: Option<(&'static str, String)>,
    asks_remove: Option<String>,
    /// The boxes for words, by what they are kept under.
    boxes: BTreeMap<String, Entity<InputState>>,
    /// It looks again and again, while something goes on.
    is_watching: bool,
}

impl Models {
    fn new(cx: &mut Context<Self>) -> Models {
        cx.observe_global::<CurrentModels>(Models::look).detach();
        cx.observe_global::<Told>(Models::look).detach();
        // (A key was typed, or an agent was set to another.)
        cx.observe_global::<Changed>(Models::look).detach();
        cx.observe_global::<swap::LastSwap>(|_, cx| cx.notify()).detach();
        cx.observe_global::<Wanted>(|_, cx| cx.notify()).detach();
        let mut page = Models { current: Current::default(), stands: BTreeMap::new(), runs: Vec::new(), asks: None, add: None, open: None, asks_remove: None, boxes: BTreeMap::new(), is_watching: false };
        page.look(cx);
        page
    }

    /// See how each stands now, and go on looking while something is fetched or read into memory.
    fn look(&mut self, cx: &mut Context<Self>) {
        self.current = current(cx);
        let folder = self.current.folder.as_deref();
        let of_role = |role: Role| self.current.models.iter().filter(move |model| model.roles.contains(&role)).map(move |model| (role, model));
        let stands = IN_ORDER.into_iter().flat_map(of_role).map(|(role, model)| ((role.name(), model.id.clone()), (stand_of(&self.current, role, model, cx), kept_some(folder, model))));
        self.stands = stands.collect();
        self.runs = every_run(cx);
        if goes_on(&self.current) {
            self.watch(cx);
        }
        cx.notify();
    }

    // ── What a press does ────────────────────────────────────────────────

    fn pick(&mut self, role: Role, id: &str, cx: &mut Context<Self>) {
        cx.set_global(Told(None));
        match role {
            Role::Think => swap::to(id, cx),
            _ => keep("set_voice", json!({ role.name(): id }), cx),
        }
    }

    /// What was refused is said on the page.
    fn set(role: Role, model: &str, key: &str, value: String, cx: &mut App) {
        let with = json!({ "model": model, "option": key, "value": value });
        let kept = try_keep(if role == Role::Think { "change_model" } else { "set_voice" }, with, cx);
        cx.set_global(Told(kept.err()));
    }

    /// The adding, or what asks for the key of this one, or for a yes to it.
    fn open_add(&mut self, one: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        swap::is_past(cx);
        cx.set_global(Told(None));
        let add = cx.new(|cx| match one {
            Some(id) => Add::for_one(id, window, cx),
            None => Add::new(window, cx),
        });
        cx.subscribe(&add, |page: &mut Models, _, _: &Closed, cx| {
            page.add = None;
            cx.notify();
        })
        .detach();
        self.add = Some(add);
        cx.notify();
    }

    /// One of the person's own is taken away: its file, what was set of it, and its key.
    fn take_away(&mut self, id: &str, cx: &mut Context<Self>) {
        self.asks_remove = None;
        let before = current(cx);
        if let Err(problem) = super::choose::take_away(id, cx) {
            tell(problem, cx);
        }
        super::keys::forget_the_unused(&before, &current(cx), cx);
        self.look(cx);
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
        // A page in a browser can run none of the app's own: nothing is to be done with them there.
        of_role.retain(|model| !(host::IS_A_PAGE && model.runs == Runs::Here && model.id != picked && matches!(self.stands.get(&(role.name(), model.id.clone())), Some((Stand::Not(_), _)))));
        // Who is in use is first, then what the device brings: nothing is to be done for it.
        of_role.sort_by_key(|model| (model.id != picked, model.runs != Runs::System));
        let rows: Vec<AnyElement> = of_role.iter().map(|model| self.model(role, model, model.id == picked, current, ink, window, cx)).collect();
        // One list, a line between each two.
        let list = (!rows.is_empty()).then(|| {
            let rows = rows.into_iter().enumerate().map(|(at, row)| div().w_full().when(at > 0, |row| row.border_t_1().border_color(ink.line)).child(row));
            v_flex().w_full().rounded(ink.round).border_1().border_color(ink.line).bg(ink.quiet).children(rows)
        });
        v_flex()
            .w_full()
            .gap(ink.gap[1])
            .child(v_flex().child(div().in_style(&ink.heading).child(ink.say.say(title))).child(ink.note(ink.say.say(about).to_string())))
            .children(list)
            .children((role == Role::Think && of_role.is_empty()).then(|| ink.hint(word::MODELS_NEEDS_ONE)))
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)] // one row's own: who, how it is, and what it is drawn with
    fn model(&mut self, role: Role, model: &Model, is_picked: bool, current: &Current, ink: &Ink, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some((stand, has_some)) = self.stands.get(&(role.name(), model.id.clone())).cloned() else { return div().into_any_element() };
        let kind = ink.say.say(match model.runs {
            Runs::System => word::MODELS_OF_SYSTEM,
            Runs::Here => word::MODELS_OF_HERE,
            Runs::Server => word::MODELS_OF_SERVER,
            Runs::Command | Runs::Plug => word::MODELS_OF_COMMAND,
        });
        // (What stands behind a press is laid out for the check too.)
        let is_open = cx.has_global::<Probe>() || self.open.as_ref().is_some_and(|(of, id)| *of == role.name() && *id == model.id);
        let languages = (is_open && !model.languages.is_empty()).then(|| ink.say.fill(word::MODELS_LANGUAGES, &[("languages", &model.languages.join(", "))]));
        let goes_to = current.sends_away(model).then(|| ink.say.fill(word::MODELS_GOES_TO, &[("server", host_of(&model.address).unwrap_or_default())]));
        // The person sees what will run before they pick it.
        let program = Some(&model.program).filter(|line| !line.is_empty()).cloned();
        let state = match current.endpoint(&model.id) {
            Some(endpoint) => {
                // (More than one may answer on this computer.)
                let server = Some(&endpoint.address).filter(|address| engine::inference::address::is_here(address) && !super::paired::is_there(address)).and_then(|address| dry_core::models::host(address));
                let place = [Some(super::chip::where_it_is(current, model, ink, cx)), server.map(str::to_string)].into_iter().flatten().collect::<Vec<_>>().join(", ");
                format!("{}. {}", kind_first(&place), self.length(model, current, ink))
            }
            None => format!("{}. {}", kind_first(kind), said(&stand, ink.say)),
        };
        let words = v_flex()
            .flex_1()
            // Narrower than this, what can be pressed goes under it.
            .min_w(gpui::rems(14.))
            .child(div().child(SharedString::from(called(model, ink.say))))
            .children(Some(about(model, ink.say)).filter(|about| !about.is_empty()).map(|about| ink.note(about)))
            .child(ink.note(state))
            .children([languages, goes_to, program].into_iter().flatten().map(|line| ink.note(line)));
        let row = h_flex().w_full().flex_wrap().items_start().gap(ink.gap[1]).child(words).child(self.presses(role, model, is_picked, is_open, &stand, has_some, ink, cx));
        let asks = (self.asks.as_ref() == Some(&model.id)).then(|| self.question(role, model, ink, cx));
        let removes = (self.asks_remove.as_ref() == Some(&model.id)).then(|| self.removing(model, is_picked, ink, cx));
        let settings = if is_open { self.settings(role, model, is_picked, current, ink, window, cx) } else { None };
        v_flex()
            .id(named(role, model, "row"))
            .w_full()
            .gap(ink.gap[1])
            .p(ink.inset[2])
            .child(row)
            .children(asks)
            .children(removes)
            .children(settings)
            .into_any_element()
    }

    /// The buttons of a row: only those that do something for a model that stands so.
    #[allow(clippy::too_many_arguments)] // as `model`
    fn presses(&mut self, role: Role, model: &Model, is_picked: bool, is_open: bool, stand: &Stand, has_some: bool, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let say = ink.say;
        // What it does and to whom: the words on it are the same in every row.
        let button = |what: &str, words: String| Button::new(named(role, model, what)).small().accessibility_label(format!("{words}: {}", called(model, say))).label(words);
        let id = model.id.clone();
        let use_it = |cx: &mut Context<Self>| {
            let id = id.clone();
            button("use", say.say(word::MODELS_USE).to_string()).on_click(cx.listener(move |page, _, _, cx| page.pick(role, &id, cx))).into_any_element()
        };
        // Who is in use has a mark in place of the button: there is nothing to press.
        let in_use = || {
            let dot = div().flex_none().size(ink.gap[1]).rounded_full().bg(ink.alive);
            h_flex().gap(ink.gap[0]).px(ink.inset[0]).in_style(&ink.small).child(dot).child(say.say(word::MODELS_USED)).into_any_element()
        };
        let is_ours = model.runs == Runs::Here;
        let mut presses: Vec<AnyElement> = Vec::new();
        match stand {
            // The device's own can be gone back to, whatever it lacks now; and who is in use says so.
            Stand::Not(_) | Stand::ThinksNot(_) if model.runs != Runs::System && !is_picked => {}
            Stand::NotFetched { bytes, have } => {
                let words = if *have > 0 { say.say(word::MODELS_GO_ON).to_string() } else { say.fill(word::MODELS_FETCH, &[("bytes", &megabytes(*bytes))]) };
                let asked = id.clone();
                presses.push(button("fetch", words).on_click(cx.listener(move |page, _, _, cx| {
                    page.asks = Some(asked.clone());
                    cx.notify();
                })).into_any_element());
            }
            Stand::Fetching { .. } => {
                let id = id.clone();
                presses.push(button("stop", say.say(word::MODELS_STOP).to_string()).on_click(cx.listener(move |page, _, _, cx| page.stop(&id, cx))).into_any_element());
            }
            Stand::WantsKey | Stand::WantsYes => {
                let id = id.clone();
                // (Who is in use stays so while it waits for that.)
                presses.extend(is_picked.then(in_use));
                let words = match stand {
                    Stand::WantsKey => word::MODELS_TYPE_KEY,
                    _ if is_picked => word::MODELS_SAY_YES,
                    _ => word::MODELS_USE,
                };
                presses.push(button("key", say.say(words).to_string()).on_click(cx.listener(move |page, _, window, cx| page.open_add(Some(&id), window, cx))).into_any_element());
            }
            _ => presses.push(if is_picked { in_use() } else { use_it(cx) }),
        }
        let is_theirs = current(cx).endpoint(&model.id).is_some() && dry_core::models::shipped_endpoint(&model.id).is_none();
        if is_theirs {
            let id = id.clone();
            presses.push(button("take away", say.say(word::MODELS_REMOVE).to_string()).ghost().on_click(cx.listener(move |page, _, _, cx| {
                page.asks_remove = Some(id.clone());
                cx.notify();
            })).into_any_element());
        }
        if model.parameters.iter().any(|one| is_shown(role, is_picked, one)) {
            let this = (role.name(), id.clone());
            let words = say.say(word::MODELS_SETTINGS).to_string();
            let icon = crate::text::sign(if is_open { dry_core::ui::icon::OPEN } else { dry_core::ui::icon::CLOSED });
            presses.push(button("settings", words).ghost().icon(icon).on_click(cx.listener(move |page, _, _, cx| {
                page.open = (page.open.as_ref() != Some(&this)).then(|| this.clone());
                cx.notify();
            })).into_any_element());
        }
        if is_ours && has_some && !is_picked {
            presses.push(button("remove", say.say(word::MODELS_REMOVE).to_string()).ghost().on_click(cx.listener(move |page, _, _, cx| page.remove(&id, cx))).into_any_element());
        }
        h_flex().flex_none().flex_wrap().gap(ink.gap[0]).children(presses).into_any_element()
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

    /// How much it reads at once, as a person counts: its words, and who says so when nobody but the app does.
    fn length(&self, model: &Model, current: &Current, ink: &Ink) -> String {
        let Some(length) = current.length(&model.id) else { return String::new() };
        // (A guess is said where it is read, not only under the settings.)
        let more = match length.from {
            From::Nobody => format!(" {}", ink.say.say(word::MODELS_SAID_BY_NOBODY)),
            _ if length.tokens <= SHORT => format!(" {}", ink.say.say(word::MODELS_SHORT_TASKS)),
            _ => String::new(),
        };
        format!("{}{more}", reads(length.tokens, ink.say))
    }

    /// What goes with a model that is taken away, before it is.
    fn removing(&mut self, model: &Model, is_picked: bool, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let mut lines = vec![ink.say.fill(word::MODELS_ASK_REMOVE, &[("model", &called(model, ink.say))])];
        lines.extend(is_picked.then(|| ink.say.say(word::MODELS_NOBODY_THEN).to_string()));
        let agents: Vec<String> = super::think::pinned(&ink::files()).into_iter().filter(|(_, pin)| *pin == model.id).map(|(agent, _)| agent).collect();
        lines.extend((!agents.is_empty()).then(|| ink.say.fill(word::MODELS_ALSO_SET, &[("agents", &agents.join(", "))])));
        let quests = crate::with_store(cx, |store| swap::who_keeps(store, &model.id)).unwrap_or_default();
        lines.extend(swap::counted(quests.len(), word::MODELS_ONE_QUEST_KEEPS, word::MODELS_QUESTS_KEEP, ink.say));
        let id = model.id.clone();
        let yes = Button::new(SharedString::from(format!("remove yes {id}"))).debug_selector(|| "remove-yes".into()).small().danger().label(ink.say.say(word::MODELS_REMOVE)).on_click(cx.listener(move |page, _, _, cx| page.take_away(&id, cx)));
        let no = Button::new("remove no").small().label(ink.say.say(word::MODELS_NO)).on_click(cx.listener(|page, _, _, cx| {
            page.asks_remove = None;
            cx.notify();
        }));
        ink.panel().id("remove-asks").role(gpui::Role::Alert).child(ink.note(lines.join(" ")).text_color(ink.ink)).child(h_flex().gap(ink.gap[0]).child(yes).child(no)).into_any_element()
    }

    /// What can be set of a model, as its file says.
    #[allow(clippy::too_many_arguments)] // as `model`
    fn settings(&mut self, role: Role, model: &Model, is_picked: bool, current: &Current, ink: &Ink, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let mut rows: Vec<AnyElement> = model.parameters.iter().filter(|one| is_shown(role, is_picked, one)).map(|one| self.parameter(role, model, one, current, ink, window, cx)).collect();
        if let Some(endpoint) = current.endpoint(&model.id) {
            let at = endpoint.program.as_ref().map_or_else(|| format!("{}  {}", endpoint.address, endpoint.model), |program| program.line());
            rows.push(ink.note(at).into_any_element());
        }
        (!rows.is_empty()).then(|| v_flex().w_full().gap(ink.gap[1]).pt(ink.gap[1]).border_t_1().border_color(ink.line).children(rows).into_any_element())
    }

    /// The runs that go on with a model that is not the app's: they keep the one they began with.
    fn left_behind(&self, ink: &Ink, cx: &mut Context<Self>) -> Option<AnyElement> {
        let picked = self.current.picks.think.clone()?;
        let runs: Vec<(String, String)> = self.runs.iter().filter(|(_, model)| *model != picked).cloned().collect();
        let line = swap::counted(runs.len(), word::MODELS_ONE_RUN_ELSEWHERE, word::MODELS_RUNS_ELSEWHERE, ink.say)?;
        // (One that a run cannot ask by itself is not offered to them.)
        let can_ask = crate::with_store(cx, |store| crate::instances::models::for_an_instance(store, &picked).is_ok()).unwrap_or(false);
        let moves = can_ask.then(|| {
            Button::new("move-runs").small().ghost().label(ink.say.say(word::MODELS_MOVE_RUNS)).on_click(cx.listener(move |page, _, _, cx| {
                for (id, _) in &runs {
                    if let Err(problem) = try_keep("change_model", json!({ "id": id, "model": picked }), cx) {
                        tell(problem, cx);
                    }
                }
                page.look(cx);
            }))
        });
        Some(h_flex().w_full().flex_wrap().gap(ink.gap[1]).child(ink.note(line)).children(moves).into_any_element())
    }

    #[allow(clippy::too_many_arguments)] // as `model`
    fn parameter(&mut self, role: Role, model: &Model, one: &Parameter, current: &Current, ink: &Ink, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let now = current.values().of(model, one);
        let sets = {
            let (model, key) = (model.id.clone(), one.key.clone());
            move |value: String, cx: &mut App| Models::set(role, &model, &key, value, cx)
        };
        let title = shown(&one.name, ink.say);
        let name = |what: &str| format!("{title}: {what}");
        let control = match &one.kind {
            // How much it holds: what is in force is in the box, whoever says it.
            Kind::Number { least, most, step, .. } if (most - least) / step > MOST_STEPS => {
                let shown = match current.length(&model.id).filter(|_| one.key == "context") {
                    Some(length) => length.tokens.to_string(),
                    None => now.clone(),
                };
                let was = shown.clone();
                let sets = move |value: String, cx: &mut App| {
                    if value.trim() != was {
                        sets(value, cx);
                    }
                };
                self.words(&format!("{} {shown}", dry_core::models::kept_as(&model.id, &one.key)), &shown, sets, window, cx)
            }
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
                    now => format!("{now} {}", shown(&one.unit, ink.say)).trim_end().to_string(),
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
            Kind::OneOf(all) => menu(named(role, model, &one.key), &title, all.iter().map(|one| (one.clone(), one.clone())).collect(), &now, sets),
            // A server's voices are known to it alone: the name is typed.
            Kind::Voice if model.runs == Runs::Server => self.words(&dry_core::models::kept_as(&model.id, &one.key), &now, sets, window, cx),
            Kind::Voice => {
                let own = (String::new(), ink.say.say(word::MODELS_OWN).to_string());
                let mut names = crate::voice::known_of(model, &current.language);
                names.extend(Some(now.clone()).filter(|now| !now.is_empty()));
                names.sort();
                names.dedup();
                menu(named(role, model, &one.key), &title, std::iter::once(own).chain(names.into_iter().map(|name| (name.clone(), name))).collect(), &now, sets)
            }
            Kind::Words => self.words(&dry_core::models::kept_as(&model.id, &one.key), &now, sets, window, cx),
        };
        let who = current.length(&model.id).filter(|_| one.key == "context").map(|length| ink.note(ink.say.say(who_says(length.from))).text_color(if length.from == From::Nobody { ink.attention } else { ink.soft }));
        h_flex()
            .w_full()
            .flex_wrap()
            .gap(ink.gap[1])
            .child(v_flex().flex_1().min_w(gpui::rems(14.)).child(div().in_style(&ink.small).child(SharedString::from(title))).child(ink.note(shown(&one.about, ink.say))).children(who))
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
        if let Some(one) = take_wanted(cx) {
            self.open_add(one.as_deref(), window, cx);
        }
        let swapped = swap::told(&ink, cx);
        // While one is added there is nothing else to look at.
        if let Some(add) = &self.add {
            return v_flex().w_full().gap(ink.gap[2]).children(told).child(add.clone());
        }
        let add = Button::new("add-model").debug_selector(|| "add-model".into()).primary().label(ink.say.say(word::MODELS_ADD)).on_click(cx.listener(|page, _, window, cx| page.open_add(None, window, cx)));
        let runs = self.left_behind(&ink, cx);
        let checked = cx.has_global::<Probe>().then(|| cx.new(|cx| Add::for_the_check(window, cx)));
        let roles: Vec<AnyElement> = IN_ORDER.into_iter().map(|role| self.role(role, &current, &ink, window, cx)).collect();
        v_flex().w_full().gap(ink.gap[2]).children(told).child(h_flex().child(add)).children(swapped).children(runs).children(roles).children(checked)
    }
}

/// At most this many tokens, and a model is one for short tasks.
const SHORT: usize = 16_384;

/// What stands in every prompt whatever is asked, in tokens: what the chat's agent is told, and its tools.
const ALWAYS_SENT: usize = 3_000;

/// How much one that holds this many tokens reads at once, in words: what is left of it beside the answer and what
/// is always sent, three words to four tokens.
pub fn reads(tokens: usize, say: &Language) -> String {
    let left = tokens.saturating_sub((tokens / 4).min(8_192)).saturating_sub(ALWAYS_SENT) * 3 / 4;
    let words = if left >= 10_000 { left / 1_000 * 1_000 } else { left / 100 * 100 };
    say.fill(word::MODELS_READS, &[("words", &words.to_string())])
}

/// Who says how much a model holds.
fn who_says(from: From) -> dry_core::ui::Word {
    match from {
        From::Person => word::MODELS_SAID_BY_YOU,
        From::Server => word::MODELS_SAID_BY_SERVER,
        From::File => word::MODELS_SAID_BY_FILE,
        From::Nobody => word::MODELS_SAID_BY_NOBODY,
    }
}

/// Whether this can be set where the page is, and of a model in this place. (What the super agent may pick one for
/// says nothing of the one it asks anyway.)
fn is_shown(role: Role, is_picked: bool, one: &Parameter) -> bool {
    !(is_picked && one.key == super::think::MAY_BE_PICKED)
        && one.role.is_none_or(|of| of == role)
        && match one.only {
            None => true,
            Some(Only::Page) => host::IS_A_PAGE,
            Some(Only::Device) => !host::IS_A_PAGE,
        }
}

/// The runs of the engines that were not stopped, each with the model it asks.
fn every_run(cx: &App) -> Vec<(String, String)> {
    let runs = |store: &dyn crate::store::Store| crate::instances::all(store, &mut Vec::new());
    let runs = crate::with_store(cx, runs).unwrap_or_default();
    runs.iter().filter(|run| run.shown().instance.doing != dry_core::instances::Doing::Stopped).map(|run| (run.instance.id.clone(), run.instance.model.clone())).collect()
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
