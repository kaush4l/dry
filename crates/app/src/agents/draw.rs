//! draw.rs: the Agents page: the list of agents, and the open one's overview, its rows in groups.

use chat::{Machine, Note, REASONING};
use dry_core::ui::{Word, icon, measure, pane, word};
use engine::{ArtifactSpec, EngineSpec, Phase};
use gpui::prelude::FluentBuilder;
use gpui::{AnyElement, App, Context, Div, InteractiveElement, IntoElement, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, px};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Input, Textarea};
use gpui_component::resizable::HandleEdge;
use gpui_component::switch::Switch;
use gpui_component::{Disableable, Sizable, h_flex, v_flex};

use super::change::{Change, artifact_names, phase_names, phases_in_order, ships, skill_names};
use super::{Asking, Listed, Page, Row, Shown, Words, folder_of, is_working};
use crate::chat::ink::{Ink, first_line};
use crate::chat::plan;
use crate::elements::measured_px;
use crate::panes;
use crate::text::{InStyle as _, sign};
use crate::view::Probe;

/// What a row says of itself: which it is, its title, and a line that explains it.
type Says = (Row, Word, Word);

/// One of a list that is turned on and off: a skill, a tool, a phase.
struct Choice {
    name: String,
    about: String,
    is_on: bool,
    /// It has this by an artifact: its own switch cannot take it away.
    is_given: bool,
    /// More under it: a phase's goal and checklist.
    more: Option<AnyElement>,
}

/// What an artifact gives of one kind: its tools, its skills.
type Given = fn(&ArtifactSpec) -> Vec<String>;

/// The artifact this agent has `name` from, when its own line does not have it.
fn giver<'a>(agent: &'a EngineSpec, own: &[String], given: Given, name: &String) -> Option<&'a ArtifactSpec> {
    agent.artifacts.iter().find(|artifact| given(artifact).contains(name)).filter(|_| !own.contains(name))
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ink = Ink::of(cx);
        crate::chat::ink::hint!(self.new_name, ink.say.say(word::AGENTS_NEW_NAME), window, cx);
        crate::chat::ink::hint!(self.new_about, ink.say.say(word::AGENTS_NEW_ABOUT), window, cx);
        // How wide it is drawn decides whether the two sides fit; a change is drawn at once.
        let page = cx.entity();
        let sees = panes::sees_size(move |size, cx| {
            page.update(cx, |page, _| {
                page.narrow = !panes::fits(size.width.into(), &[pane::AGENTS_LIST]);
                std::mem::replace(&mut page.across, size.width) != size.width
            })
        });
        let list = if self.narrow { self.names_across(&ink, cx) } else { self.list(&ink, window, cx) };
        let side = match self.asking {
            Some(Asking::New) => self.new_agent(&ink, cx),
            _ => self.overview(&ink, cx),
        };
        let screen = if self.narrow { v_flex() } else { h_flex().items_stretch() };
        v_flex()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .bg(ink.back)
            .text_color(ink.ink)
            .child(sees)
            .child(screen.flex_1().min_h_0().w_full().child(list).child(side))
    }
}

impl Shown {
    /// What its line of this key names and it is without: on, so that it can be turned off.
    fn gone(&self, key: &str, ink: &Ink) -> Vec<Choice> {
        let has = [skill_names(&self.agent.skills), skill_names(&self.agent.always), artifact_names(&self.agent.artifacts), phase_names(&self.agent.phases)].concat();
        let gone = self.gone.iter().filter(|gone| gone.key == key && !has.contains(&gone.name));
        gone.map(|gone| Choice { name: gone.name.clone(), about: ink.say.say(word::AGENTS_GONE).into(), is_on: true, is_given: false, more: None }).collect()
    }
}

impl Page {
    // ── The list ─────────────────────────────────────────────────────────

    fn new_button(&self, ink: &Ink, cx: &mut Context<Self>) -> Button {
        let button = Button::new("new-agent").icon(sign(icon::NEW)).label(ink.say.say(word::AGENTS_NEW)).small();
        button.on_click(cx.listener(|page, _, window, cx| page.ask(Asking::New, window, cx)))
    }

    /// The list on a wide page: each with what it is for.
    fn list(&self, ink: &Ink, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let lines: Vec<AnyElement> = self.listed.iter().map(|listed| self.list_line(listed, ink, cx)).collect();
        let lines = v_flex().id("agents-list").flex_1().min_h_0().overflow_y_scroll().gap(ink.gap[0]).children(lines);
        let list = v_flex()
            .flex_none()
            .min_h_0()
            .p(ink.inset[1])
            .gap(ink.gap[1])
            .border_r_1()
            .border_color(ink.line)
            .bg(ink.panel)
            .child(lines)
            .child(self.new_button(ink, cx).w_full());
        match panes::fit(self.across.into(), &[pane::AGENTS_LIST], cx) {
            Some(fitted) => panes::with_handle(fitted[0], HandleEdge::Trailing, list.w(px(fitted[0].size)), window, cx),
            None => list,
        }
    }

    fn list_line(&self, listed: &Listed, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let is_open = listed.name == self.open && self.asking != Some(Asking::New);
        let about = match &listed.about {
            Ok(about) => ink.note(first_line(about)),
            Err(_) => ink.hint(word::AGENTS_UNREADABLE).text_color(ink.attention),
        };
        let name = listed.name.clone();
        v_flex()
            .id(SharedString::from(format!("agent-{}", listed.name)))
            .flex_shrink_0()
            .w_full()
            .min_w_0()
            .px(ink.inset[1])
            .py(ink.inset[0])
            .rounded(ink.round)
            .cursor_pointer()
            .when(is_open, |line| line.bg(ink.picked))
            .when(!is_open, |line| line.hover(|line| line.bg(ink.hover)))
            .child(div().in_style(&ink.label).truncate().child(listed.name.clone()))
            .child(about.line_clamp(2).text_ellipsis())
            .on_click(cx.listener(move |page, _, _, cx| page.open_agent(name.clone(), cx)))
            .into_any_element()
    }

    /// The list on a narrow page: the names, in a row that wraps.
    fn names_across(&self, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let one = |listed: &Listed| {
            let name = listed.name.clone();
            let is_open = name == self.open && self.asking != Some(Asking::New);
            let button = Button::new(SharedString::from(format!("agent-{name}"))).label(name.clone()).small().on_click(cx.listener(move |page, _, _, cx| page.open_agent(name.clone(), cx)));
            if is_open { button.primary() } else { button.ghost() }
        };
        let names: Vec<Button> = self.listed.iter().map(one).collect();
        h_flex()
            .flex_none()
            .w_full()
            .flex_wrap()
            .gap(ink.gap[0])
            .px(ink.inset[1])
            .py(ink.inset[0])
            .border_b_1()
            .border_color(ink.line)
            .bg(ink.panel)
            .children(names)
            .child(div().flex_1())
            .child(self.new_button(ink, cx).ghost())
    }

    // ── The overview ─────────────────────────────────────────────────────

    /// What the right side shows, scrolling, in a column no wider than reads well.
    fn sheet(&self, id: String, parts: Vec<Div>, ink: &Ink, cx: &Context<Self>) -> AnyElement {
        let inset = if self.narrow { ink.inset[1] } else { ink.inset[2] };
        let column = v_flex().w_full().max_w(measured_px(measure::AGENTS_FORM, cx)).mx_auto().p(inset).gap(ink.gap[2]).children(parts);
        div().id(SharedString::from(id)).flex_1().min_h_0().w_full().overflow_y_scroll().child(column).into_any_element()
    }

    /// The name of what is shown, and what it is.
    fn head(&self, title: String, about: String, ink: &Ink) -> Div {
        let about = (!about.is_empty()).then(|| div().in_style(&ink.small).text_color(ink.soft).child(about));
        v_flex().w_full().gap(ink.gap[0]).child(div().in_style(&ink.section).child(title)).children(about)
    }

    fn overview(&self, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let about = self.shown.as_ref().map(|shown| shown.agent.description.clone()).unwrap_or_default();
        let mut parts = vec![self.head(self.open.clone(), about, ink)];
        parts.extend(self.attention(ink, cx));
        if let Ok(shown) = &self.shown {
            let is_open = self.shows_all(&shown.agent, cx);
            let more = ink.fold("agent-more", word::AGENTS_MORE, is_open).on_click(cx.listener(move |page, _, _, cx| page.show_all(!is_open, cx)));
            parts.extend([self.who(shown, ink, cx), ink.behind(more, word::AGENTS_ABOUT_MORE)]);
            if is_open {
                parts.extend([self.thinks(shown, ink, cx), self.uses(shown, ink, cx), self.works(shown, ink, cx)]);
            }
        }
        // Each agent's overview scrolls on its own: opened, it is seen from its top.
        v_flex().flex_1().min_w_0().min_h_0().child(self.sheet(format!("overview-{}", self.open), parts, ink, cx)).child(self.foot(ink, cx))
    }

    /// Whether all there is to say of it is shown, not only who it is: the person opened it, or a row
    /// there has something to say that needs them.
    pub(super) fn shows_all(&self, agent: &EngineSpec, cx: &App) -> bool {
        let is_first = |row: &Row| matches!(row, Row::Description | Row::Instructions | Row::Memory | Row::Note(_) | Row::Foot);
        self.has_more || crate::view::opens_all(cx) || self.refused.as_ref().is_some_and(|(row, _)| !is_first(row)) || !self.unknown_tools(agent).is_empty() || self.shown.as_ref().is_ok_and(|shown| !shown.gone.is_empty())
    }

    /// What keeps the agent from working, when anything does.
    fn attention(&self, ink: &Ink, cx: &mut Context<Self>) -> Option<Div> {
        let mut lines: Vec<AnyElement> = Vec::new();
        if let Err(problem) = &self.shown {
            lines.push(warning(word::AGENTS_UNREADABLE, problem.clone(), None, ink));
        }
        let unknown = self.shown.as_ref().map(|shown| self.unknown_tools(&shown.agent)).unwrap_or_default();
        if !unknown.is_empty() {
            let about = ink.say.fill(word::AGENTS_ABOUT_UNKNOWN_TOOLS, &[("names", &unknown.join(", "))]);
            lines.push(warning(word::AGENTS_UNKNOWN_TOOLS, about, None, ink));
        }
        // Each file once: first what this agent is without, then what no agent can be given.
        let gone = |stops: bool| self.shown.iter().flat_map(move |shown| shown.gone.iter().filter(move |gone| chat::agents::stops(&shown.agent, gone) == stops)).map(|gone| gone.why.to_string()).collect::<Vec<String>>();
        let (stops, without) = (gone(true), gone(false));
        let unread: Vec<String> = self.given.unread.iter().map(|why| why.to_string()).filter(|why| !stops.iter().chain(&without).any(|said| said.contains(why))).collect();
        for (title, files) in [(word::AGENTS_CANNOT_START, stops), (word::AGENTS_WITHOUT, without), (word::AGENTS_NOT_GIVEN, unread)] {
            if !files.is_empty() {
                lines.push(warning(title, files.join("\n"), None, ink));
            }
        }
        if self.reached == Some(false) {
            let about = ink.say.fill(word::AGENTS_ABOUT_NO_SERVER, &[("server", &self.settings.base)]);
            let again = Button::new("try-again").label(ink.say.say(word::AGENTS_TRY_AGAIN)).small().on_click(cx.listener(|page, _, _, cx| {
                page.look_for_models(cx);
                cx.notify();
            }));
            lines.push(warning(word::AGENTS_NO_SERVER, about, Some(again), ink));
        }
        (!lines.is_empty()).then(|| group(word::AGENTS_ATTENTION, lines, ink))
    }

    /// The tools its file names and the app has not.
    fn unknown_tools(&self, agent: &EngineSpec) -> Vec<String> {
        let tools = super::tools_for(agent, &self.toolbox);
        let is_known = |name: &String| name == "reply" || tools.iter().any(|(known, _)| known == name);
        agent.tools.iter().filter(|name| !is_known(name)).cloned().collect()
    }

    fn who(&self, shown: &Shown, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let agent = &shown.agent;
        let about = ink.say.fill(word::AGENTS_ABOUT_NAME, &[("name", &agent.name)]);
        let name = row_line(row_words(word::AGENTS_NAME, about, ink), ink).child(div().flex_none().in_style(&ink.small).text_color(ink.soft).child(agent.name.clone()));
        let mut rows = vec![
            in_check("Name", name, cx),
            self.opens((Row::Description, word::AGENTS_DESCRIPTION, word::AGENTS_ABOUT_DESCRIPTION), agent.description.clone(), None, ink, cx),
            self.opens((Row::Instructions, word::AGENTS_INSTRUCTIONS, word::AGENTS_ABOUT_INSTRUCTIONS), first_line(&agent.instructions), None, ink, cx),
        ];
        rows.extend(self.memory(shown, ink, cx));
        group(word::AGENTS_WHO, rows, ink)
    }

    /// Whether it remembers, and what it does.
    fn memory(&self, shown: &Shown, ink: &Ink, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let memory = Switch::new("memory")
            .checked(shown.agent.memory)
            .accessibility_label(ink.say.say(word::AGENTS_MEMORY))
            .on_click(cx.listener(|page, on: &bool, _, cx| page.change(Row::Memory, Change::Memory(*on), cx)));
        let memory = row_line(row_words(word::AGENTS_MEMORY, ink.say.say(word::AGENTS_ABOUT_MEMORY).into(), ink), ink).child(memory);
        let mut rows = vec![v_flex().w_full().child(in_check("Memory", memory, cx)).children(self.refusal(Row::Memory, ink)).into_any_element()];
        if shown.agent.memory {
            let noted = |text: &str| if text.trim().is_empty() { ink.say.say(word::AGENTS_NOTE_EMPTY).to_string() } else { first_line(text) };
            let [work, person] = &shown.notes;
            rows.push(self.opens((Row::Note(Note::Work), word::AGENTS_NOTE_WORK, word::AGENTS_ABOUT_NOTE_WORK), noted(work), None, ink, cx));
            rows.push(self.opens((Row::Note(Note::Person), word::AGENTS_NOTE_PERSON, word::AGENTS_ABOUT_NOTE_PERSON), noted(person), None, ink, cx));
        }
        rows
    }

    fn thinks(&self, shown: &Shown, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let agent = &shown.agent;
        let the_apps = |value: &str| ink.say.fill(word::AGENTS_THE_APPS, &[("value", value)]);
        let (apps_model, apps_level) = (the_apps(&self.settings.model), the_apps(&self.settings.reasoning));
        let mut models: Vec<String> = self.models.iter().chain(&self.others).cloned().collect();
        // Its own is there to be seen when its server does not have it now.
        models.extend(agent.model.iter().filter(|own| !self.models.contains(own) && !self.others.contains(own)).cloned());
        let model = self.picks(Row::Model, &apps_model, &models, agent.model.as_ref(), Change::Model, ink, cx);
        let level = self.picks(Row::Reasoning, &apps_level, &REASONING.map(str::to_string), agent.reasoning.as_ref(), Change::Reasoning, ink, cx);
        let rows = vec![
            self.opens((Row::Model, word::AGENTS_MODEL, word::AGENTS_ABOUT_MODEL), agent.model.clone().unwrap_or(apps_model), Some(model), ink, cx),
            self.opens((Row::Reasoning, word::AGENTS_REASONING, word::AGENTS_ABOUT_REASONING), agent.reasoning.clone().unwrap_or(apps_level), Some(level), ink, cx),
        ];
        group(word::AGENTS_HOW_IT_THINKS, rows, ink)
    }

    fn uses(&self, shown: &Shown, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let agent = &shown.agent;
        // On by the agent's own line, which its switch changes; or by an artifact it has, and then only
        // the artifact's switch takes it away.
        let choice = |own: &[String], given: Given, name: String, about: String| {
            let from = giver(agent, own, given, &name);
            let about = from.map_or(about.clone(), |artifact| ink.say.fill(word::AGENTS_FROM_ARTIFACT, &[("name", &artifact.name), ("about", &about)]).to_string());
            Choice { is_on: from.is_some() || own.contains(&name), is_given: from.is_some(), name, about, more: None }
        };
        let (skills, always, artifacts) = (skill_names(&agent.skills), skill_names(&agent.always), artifact_names(&agent.artifacts));
        let given = &self.given;
        let skills = given.skills.iter().map(|skill| choice(&skills, |artifact| skill_names(&artifact.skills), skill.name.clone(), skill.description.clone())).chain(shown.gone("skills", ink)).collect();
        let always = given.skills.iter().map(|skill| choice(&always, |artifact| skill_names(&artifact.always), skill.name.clone(), skill.description.clone())).chain(shown.gone("always", ink)).collect();
        let mut tools: Vec<Choice> = super::tools_for(agent, &self.toolbox).into_iter().map(|(name, about)| choice(&agent.tools, |artifact| artifact.tools.clone(), name, about)).collect();
        tools.extend(self.unknown_tools(agent).into_iter().map(|name| Choice { name, about: ink.say.say(word::AGENTS_NO_SUCH_TOOL).into(), is_on: true, is_given: false, more: None }));
        let artifacts = given.artifacts.iter().map(|artifact| choice(&artifacts, |_| Vec::new(), artifact.name.clone(), artifact.description.clone())).chain(shown.gone("artifacts", ink)).collect();
        let rows = vec![
            self.chooses((Row::Always, word::AGENTS_ALWAYS, word::AGENTS_ABOUT_ALWAYS), always, Change::Always, ink, cx),
            self.chooses((Row::Skills, word::AGENTS_SKILLS, word::AGENTS_ABOUT_SKILLS), skills, Change::Skill, ink, cx),
            self.chooses((Row::Artifacts, word::AGENTS_ARTIFACTS, word::AGENTS_ABOUT_ARTIFACTS), artifacts, Change::Artifact, ink, cx),
            self.chooses((Row::Tools, word::AGENTS_TOOLS, word::AGENTS_ABOUT_TOOLS), tools, Change::Tool, ink, cx),
        ];
        group(word::AGENTS_WHAT_IT_CAN_USE, rows, ink)
    }

    fn works(&self, shown: &Shown, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let agent = &shown.agent;
        let has = phase_names(&agent.phases);
        let find = |name: &String| self.given.phases.iter().find(|phase| phase.name == *name);
        let choice = |phase: &Phase| Choice { name: phase.name.clone(), about: phase.description.clone(), is_on: has.contains(&phase.name), is_given: false, more: Some(v_flex().w_full().gap(ink.gap[0]).child(goal(phase, ink)).children(has.contains(&phase.name).then(|| self.waits(&phase.name, agent, ink, cx))).into_any_element()) };
        let phases: Vec<Choice> = phases_in_order(&has, &phase_names(&self.given.phases)).iter().filter_map(find).map(choice).chain(shown.gone("phases", ink)).collect();
        let place = self.place(agent, ink, cx);
        let rows = vec![
            place,
            self.chooses((Row::Phases, word::AGENTS_PHASES, word::AGENTS_ABOUT_PHASES), phases, Change::Phase, ink, cx),
            self.opens((Row::Retries, word::AGENTS_RETRIES, word::AGENTS_ABOUT_RETRIES), agent.retries.to_string(), None, ink, cx),
            self.opens((Row::Folder, word::AGENTS_FOLDER, word::AGENTS_ABOUT_FOLDER), folder_of(agent), None, ink, cx),
        ];
        group(word::AGENTS_HOW_IT_WORKS, rows, ink)
    }

    /// Where it works: what this app has, by the words of the page, and the settings' own choice first.
    fn place(&self, agent: &EngineSpec, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let machines = crate::with_store(cx, crate::place::machines).unwrap_or_default();
        let called = |machine: Machine| ink.say.say(match machine {
            Machine::Sandbox => word::AGENTS_PLACE_SANDBOX,
            Machine::Computer => word::AGENTS_PLACE_COMPUTER,
        });
        let the_apps = ink.say.fill(word::AGENTS_THE_APPS_PLACE, &[("name", &called(machines.chosen))]).to_string();
        let own = agent.place.as_deref();
        // One this app does not have is offered only where the file names it already, so that it can be left.
        let is_offered = |machine: &Machine| machines.known(*machine).is_ok() || own == Some(machine.name());
        let choices = Machine::EVERY.into_iter().filter(is_offered).map(|machine| (called(machine).to_string(), Some(machine.name().to_string())));
        let inside = self.buttons(Row::Place, std::iter::once((the_apps.clone(), None)).chain(choices).collect(), agent.place.as_ref(), Change::Place, ink, cx);
        let value = own.map_or(the_apps, |own| Machine::named(own).map_or(own.to_string(), |machine| called(machine).to_string()));
        let about = if machines.known(Machine::Computer).is_ok() { word::AGENTS_ABOUT_PLACE } else { word::AGENTS_ABOUT_PLACE_SANDBOX };
        self.opens((Row::Place, word::AGENTS_PLACE, about), value, Some(inside), ink, cx)
    }

    /// Whether it waits for the person's word after a phase.
    fn waits(&self, phase: &str, agent: &EngineSpec, ink: &Ink, cx: &Context<Self>) -> Div {
        let (name, says) = (phase.to_string(), ink.say.say(word::AGENTS_WAIT_FOR_ME));
        let turn = Switch::new(SharedString::from(format!("ask-{phase}")))
            .checked(agent.ask.contains(&name))
            .small()
            .accessibility_label(format!("{phase}: {says}"))
            .on_click(cx.listener(move |page, on: &bool, _, cx| page.change(Row::Phases, Change::Ask(name.clone(), *on), cx)));
        h_flex().gap(ink.gap[1]).child(turn).child(ink.hint(word::AGENTS_WAIT_FOR_ME))
    }

    // ── Rows ─────────────────────────────────────────────────────────────

    /// A row that opens in place: `inside` when it is given, else the box its words are typed in.
    fn opens(&self, (row, title, about): Says, value: String, inside: Option<AnyElement>, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let is_open = self.row == Some(row);
        let icon = ink.icon(if is_open { icon::OPEN } else { icon::CLOSED }, ink.soft);
        let words = row_words(title, ink.say.say(about).into(), ink);
        let value = div().min_w_0().in_style(&ink.small).text_color(ink.soft).truncate().child(value);
        let line = match (is_open, self.narrow) {
            // Open, its value is in what it opened to.
            (true, _) => row_line(words, ink),
            (false, false) => row_line(words, ink).child(value.flex_none().max_w(measured_px(measure::AGENTS_VALUE, cx))),
            // On a narrow page the value has a line of its own.
            (false, true) => row_line(words.child(value.w_full()), ink),
        };
        let line = in_check(&format!("{row:?}"), line.child(icon), cx);
        let pressed = div()
            .id(SharedString::from(format!("row-{row:?}")))
            .w_full()
            .cursor_pointer()
            .hover(|line| line.bg(ink.hover))
            .on_click(cx.listener(move |page, _, window, cx| page.press_row(row, window, cx)))
            .child(line);
        let inside = is_open.then(|| inside.or_else(|| self.editor_of(row, ink, cx))).flatten();
        let inside = inside.map(|inside| div().w_full().px(ink.inset[1]).pb(ink.inset[1]).child(inside));
        v_flex().w_full().child(pressed).children(inside).children(self.refusal(row, ink)).into_any_element()
    }

    /// Why the row's last change was refused, in its own place.
    fn refusal(&self, row: Row, ink: &Ink) -> Option<Div> {
        let (_, why) = self.refused.as_ref().filter(|(refused, _)| *refused == row)?;
        Some(div().px(ink.inset[1]).pb(ink.inset[0]).in_style(&ink.note).text_color(ink.warn).child(why.clone()))
    }

    /// The box the open row's words are typed in, with a word once they are kept.
    fn editor_of(&self, row: Row, ink: &Ink, cx: &mut Context<Self>) -> Option<AnyElement> {
        let typed_in = match &self.editor.as_ref()?.words {
            Words::Line(line) => Input::new(line).into_any_element(),
            Words::Lines(lines) => Textarea::new(lines).into_any_element(),
        };
        let kept = (self.kept == Some(row)).then(|| h_flex().gap(ink.gap[0]).child(ink.icon(icon::DONE, ink.done)).child(ink.hint(word::AGENTS_SAVED)));
        let clear = match row {
            Row::Note(note) => Some(Button::new("clear-note").label(ink.say.say(word::AGENTS_CLEAR)).small().ghost().on_click(cx.listener(move |page, _, window, cx| page.clear_note(note, window, cx)))),
            _ => None,
        };
        let has_foot = kept.is_some() || clear.is_some();
        let foot = has_foot.then(|| h_flex().w_full().justify_between().child(div().children(kept)).children(clear));
        Some(v_flex().w_full().gap(ink.gap[0]).child(typed_in).children(foot).into_any_element())
    }

    /// The app's own, or one of `every`: a press picks it.
    #[allow(clippy::too_many_arguments)]
    fn picks(&self, row: Row, the_apps: &str, every: &[String], own: Option<&String>, change: fn(Option<String>) -> Change, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let choices = std::iter::once((the_apps.to_string(), None)).chain(every.iter().map(|one| (one.clone(), Some(one.clone()))));
        self.buttons(row, choices.collect(), own, change, ink, cx)
    }

    /// The same, each by the words it is shown by and the value that is kept.
    fn buttons(&self, row: Row, choices: Vec<(String, Option<String>)>, own: Option<&String>, change: fn(Option<String>) -> Change, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let button = |(at, (label, value)): (usize, (String, Option<String>))| {
            let is_picked = value.as_ref() == own;
            let button = Button::new(SharedString::from(format!("{row:?}-{at}"))).label(label).small().on_click(cx.listener(move |page, _, _, cx| page.change(row, change(value.clone()), cx)));
            if is_picked { button.primary() } else { button.outline() }
        };
        h_flex().w_full().flex_wrap().gap(ink.gap[0]).children(choices.into_iter().enumerate().map(button)).into_any_element()
    }

    /// A row that says how many of a list are on, and opens to the list.
    fn chooses(&self, says: Says, choices: Vec<Choice>, change: fn(String, bool) -> Change, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let row = says.0;
        let on = choices.iter().filter(|choice| choice.is_on).count();
        let value = ink.say.fill(word::AGENTS_SOME_ON, &[("on", &on.to_string()), ("all", &choices.len().to_string())]);
        let line = |choice: Choice| {
            let name = choice.name.clone();
            let turn = Switch::new(SharedString::from(format!("{row:?}-{}", choice.name)))
                .checked(choice.is_on)
                .disabled(choice.is_given)
                .accessibility_label(choice.name.clone())
                .on_click(cx.listener(move |page, on: &bool, _, cx| page.change(row, change(name.clone(), *on), cx)));
            let words = v_flex().flex_1().min_w_0().gap(ink.gap[0]).child(ink.code(choice.name)).child(ink.note(choice.about)).children(choice.more);
            h_flex().w_full().items_start().gap(ink.gap[2]).child(words).child(turn)
        };
        let list = v_flex().w_full().p(ink.inset[1]).gap(ink.gap[2]).rounded(ink.round).bg(ink.quiet).children(choices.into_iter().map(line)).into_any_element();
        self.opens(says, value, Some(list), ink, cx)
    }

    // ── The foot, and what is asked ──────────────────────────────────────

    fn foot(&self, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let is_needed = self.is_needed();
        let inside = match self.asking {
            Some(Asking::Duplicate) => self.asked(ink.say.say(word::AGENTS_ABOUT_DUPLICATE).into(), word::AGENTS_DUPLICATE, ink, cx),
            Some(Asking::Delete) => {
                let asks = if ships(&self.open) { word::AGENTS_ABOUT_DELETE_SHIPPED } else { word::AGENTS_ABOUT_DELETE };
                self.asked(ink.say.fill(asks, &[("name", &self.open)]), self.deletes(), ink, cx)
            }
            _ => self.actions(is_needed, ink, cx),
        };
        let why = match &self.in_quest {
            _ if is_working(&self.files, &self.open) => Some(ink.say.say(word::AGENTS_IS_WORKING).to_string()),
            Some(quest) => Some(ink.say.fill(word::AGENTS_IN_A_QUEST, &[("quest", quest)])),
            None => None,
        };
        let inside = inside.max_w(measured_px(measure::AGENTS_FORM, cx)).mx_auto().px(if self.narrow { ink.inset[1] } else { ink.inset[2] }).py(ink.inset[1]).children(why.map(|why| ink.note(why)));
        v_flex().flex_none().w_full().border_t_1().border_color(ink.line).bg(ink.panel).child(inside)
    }

    /// What taking away the open agent is called: one the app ships is put back.
    fn deletes(&self) -> Word {
        if ships(&self.open) { word::PARTS_PUT_BACK } else { word::AGENTS_DELETE }
    }

    fn actions(&self, is_needed: bool, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let chat = Button::new("chat-with").label(ink.say.say(word::AGENTS_CHAT)).primary().on_click(cx.listener(|page, _, _, cx| page.chat_with(cx)));
        let asks = |id: &'static str, label: Word, asking: Asking, cx: &mut Context<Self>| Button::new(id).label(ink.say.say(label)).ghost().on_click(cx.listener(move |page, _, window, cx| page.ask(asking, window, cx)));
        let buttons = h_flex()
            .w_full()
            .flex_wrap()
            .gap(ink.gap[1])
            .child(chat)
            .child(div().flex_1())
            .child(asks("duplicate", word::AGENTS_DUPLICATE, Asking::Duplicate, cx))
            // (One that is as the app ships it stays: there is nothing to take away.)
            .children((!crate::kinds::is_as_shipped(&self.files, "agent", &self.open)).then(|| asks("delete", self.deletes(), Asking::Delete, cx).disabled(is_needed)));
        v_flex().w_full().gap(ink.gap[1]).child(buttons)
    }

    /// A question in the foot's place, with what answers it.
    fn asked(&self, question: String, does: Word, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let name = (self.asking != Some(Asking::Delete)).then(|| Input::new(&self.new_name));
        v_flex().w_full().gap(ink.gap[1]).child(div().in_style(&ink.small).child(question)).children(name).children(self.why_not(ink)).child(self.answers(does, ink, cx))
    }

    fn answers(&self, does: Word, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let is_delete = self.asking == Some(Asking::Delete);
        let button = Button::new("do-asked").label(ink.say.say(does)).disabled(is_delete && self.is_needed()).on_click(cx.listener(|page, _, _, cx| page.do_asked(cx)));
        let leave = Button::new("leave-asked").label(ink.say.say(if is_delete { word::AGENTS_KEEP } else { word::AGENTS_CANCEL })).ghost().on_click(cx.listener(|page, _, _, cx| {
            (page.asking, page.refused) = (None, None);
            cx.notify();
        }));
        h_flex().gap(ink.gap[1]).child(if is_delete { button.danger() } else { button.primary() }).child(leave)
    }

    /// Why what was asked about could not be done.
    fn why_not(&self, ink: &Ink) -> Option<Div> {
        let (_, why) = self.refused.as_ref().filter(|(row, _)| *row == Row::Foot)?;
        Some(div().in_style(&ink.note).text_color(ink.warn).child(why.clone()))
    }

    fn new_agent(&self, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let field = |title: Word, input: Input| v_flex().w_full().gap(ink.gap[0]).child(div().in_style(&ink.label).child(ink.say.say(title))).child(input);
        let mut parts = vec![
            self.head(ink.say.say(word::AGENTS_NEW).into(), ink.say.say(word::AGENTS_ABOUT_NEW).into(), ink),
            field(word::AGENTS_NAME, Input::new(&self.new_name)),
            field(word::AGENTS_DESCRIPTION, Input::new(&self.new_about)),
        ];
        parts.extend(self.why_not(ink));
        parts.push(self.answers(word::AGENTS_MAKE, ink, cx));
        v_flex().flex_1().min_w_0().min_h_0().child(self.sheet("new".into(), parts, ink, cx))
    }
}

/// A title, and its rows in one panel with a hairline between them.
fn group(title: Word, rows: Vec<AnyElement>, ink: &Ink) -> Div {
    let row = |(at, row): (usize, AnyElement)| div().w_full().when(at > 0, |place| place.border_t_1().border_color(ink.line)).child(row);
    let panel = v_flex().w_full().rounded(ink.round).border_1().border_color(ink.line).bg(ink.surface).overflow_hidden().children(rows.into_iter().enumerate().map(row));
    v_flex().flex_shrink_0().w_full().gap(ink.gap[0]).child(ink.heading(ink.say.say(title)).text_color(ink.soft)).child(panel)
}

/// A row's title, and under it what it is.
fn row_words(title: Word, about: String, ink: &Ink) -> Div {
    v_flex().flex_1().min_w_0().child(div().in_style(&ink.label).child(ink.say.say(title))).child(ink.note(about))
}

/// A row's own line, with room after its words for what stands at its end.
fn row_line(words: Div, ink: &Ink) -> Div {
    h_flex().w_full().gap(ink.gap[1]).px(ink.inset[1]).py(ink.inset[0]).child(words)
}

/// Something that needs the person, and what may help.
fn warning(title: Word, about: String, helps: Option<Button>, ink: &Ink) -> AnyElement {
    let words = row_words(title, about, ink).gap(ink.gap[0]).children(helps.map(|button| h_flex().child(button)));
    h_flex().w_full().items_start().gap(ink.gap[1]).p(ink.inset[1]).child(ink.level().child(ink.icon(icon::WARNING, ink.attention))).child(words).into_any_element()
}

/// While `dry --check` lays the page out, a row's line records its box, so the check sees one that
/// leaves the page.
fn in_check(id: &str, line: Div, cx: &Context<Page>) -> AnyElement {
    let id = format!("agents/{id} (row)");
    let probe = cx.has_global::<Probe>().then(|| canvas(move |bounds, _, cx| cx.global_mut::<Probe>().boxes.push((id, bounds)), |_, _, _, _| {}).absolute().inset_0());
    div().relative().w_full().child(line).children(probe).into_any_element()
}

/// A phase's goal, and the checklist it starts with.
fn goal(phase: &Phase, ink: &Ink) -> AnyElement {
    let items = phase.items();
    v_flex().w_full().gap(ink.gap[0]).child(div().in_style(&ink.small).child(phase.goal())).children(items.iter().map(|item| plan::item(item, false, ink))).into_any_element()
}

// (The chat of the tests is there only on a computer.)
#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn a_tool_an_artifact_gives_is_on_by_that_artifact_until_the_agents_own_line_has_it() {
        let files = crate::chat::tests::store_over(Arc::new(engine::Memory::default()));
        let builder = chat::agents::agent(&files, "builder").unwrap();
        let tools: Given = |artifact| artifact.tools.clone();
        let terminal = "terminal".to_string();
        assert_eq!(giver(&builder, &builder.tools, tools, &terminal).map(|artifact| artifact.name.as_str()), Some("workspace"));
        assert!(giver(&builder, &[terminal.clone()], tools, &terminal).is_none());
        assert!(giver(&builder, &builder.tools, tools, &"no-such-tool".to_string()).is_none());
    }
}
