//! side.rs: how an agent's project is drawn: a row of tabs with one pane under it, or, where there
//! is room, all of it at once.
//!
//! ```text
//! Room::Project            Room::Two                      Room::One
//! ┌─────┬────────┬──────┐  ┌──────────┬────────────────┐  ┌──────────────────────┐
//! │files│ tabs   │ the  │  │ messages │ tabs           │  │ Chat Work Preview …  │
//! │     │ pane   │ mes- │  │          │ pane           │  │ one of them          │
//! │     ├────────┤ sages│  │          │                │  │                      │
//! │     │terminal│      │  │          │                │  │                      │
//! └─────┴────────┴──────┘  └──────────┴────────────────┘  └──────────────────────┘
//! ```

use chat::{Machine, View};
use dry_core::ui::{Icon, Pane, Word, icon, pane, word};
use gpui::prelude::FluentBuilder;
use gpui::{AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, px};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::Editor as EditorBox;
use gpui_component::resizable::HandleEdge;
use gpui_component::{Disableable, Selectable as _, Sizable, h_flex, v_flex};

use super::draw::{Room, on_say};
use super::ink::Ink;
use super::project::{Asks, Entry, Open, Project, Run};
use super::{Page, Tab, plan};
use crate::panes;
use crate::sessions::work::Stands;
use crate::terminal;
use crate::text::{InStyle as _, sign};

/// A path's last part: the file's own name.
fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The button that puts a pane away, or brings it back.
fn folds(pane: &'static Pane, is_away: bool, icon: Icon, told: Word, ink: &Ink) -> Button {
    let told = ink.say.say(told);
    Button::new(SharedString::from(format!("fold-{}", pane.name))).icon(sign(icon)).xsmall().ghost().accessibility_label(told).tooltip(told).on_click(move |_, _, cx| panes::fold(pane.name, is_away, cx))
}

impl Page {
    // ── Which pane ───────────────────────────────────────────────────────

    /// The files and the terminal stand beside the pane, so they are no tabs.
    fn is_whole(&self) -> bool {
        self.room == Room::Project && self.project().is_some()
    }

    /// Nothing is there to stand over the terminal, so it has the room of both.
    fn is_terminal_alone(&self, view: &View) -> bool {
        self.tabs_there(view).is_empty() && self.project().is_some_and(|project| !project.open.iter().any(|open| open.is_persons))
    }

    /// The tabs there are now, in their order.
    pub(super) fn tabs_there(&self, view: &View) -> Vec<(Tab, Word)> {
        let (has_project, is_whole) = (self.project().is_some(), self.is_whole());
        let all = [
            (Tab::Chat, word::CHAT_TAB_CHAT, self.room == Room::One),
            (Tab::Design, word::CHAT_TAB_DESIGN, !view.canvas.is_empty()),
            (Tab::Work, word::CHAT_TAB_WORK, view.plan.is_some()),
            (Tab::Preview, word::CHAT_TAB_PREVIEW, self.has_preview()),
            (Tab::Files, word::CHAT_TAB_FILES, has_project && !is_whole),
            (Tab::Terminal, word::CHAT_TAB_TERMINAL, has_project && !is_whole),
            (Tab::Prompt, word::CHAT_TAB_PROMPT, self.shows_prompt),
        ];
        all.into_iter().filter(|(_, _, is_there)| *is_there).map(|(tab, word, _)| (tab, word)).collect()
    }

    /// The tab shown: the one picked, or the first where that one is not there. The messages' own, where
    /// they are not among the tabs, says that nothing is to be shown beside them.
    pub(super) fn shown_tab(&self, view: &View) -> Tab {
        let has_file = self.project().is_some_and(|project| project.shown.is_some());
        let tab = match self.tab {
            // What the person is asked is among the messages.
            _ if self.room == Room::One && self.asking.is_some() => return Tab::Chat,
            Tab::Files | Tab::File if self.is_whole() && has_file => return Tab::File,
            Tab::File => Tab::Files,
            tab => tab,
        };
        let there = self.tabs_there(view);
        let first = there.first().map_or(if self.is_whole() && has_file { Tab::File } else { Tab::Chat }, |(first, _)| *first);
        if there.iter().any(|(one, _)| *one == tab) { tab } else { first }
    }

    pub(super) fn tabs(&self, shown: Tab, view: &View, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let mut row: Vec<AnyElement> = Vec::new();
        for (tab, label) in self.tabs_there(view) {
            let name = ink.say.say(label);
            // Where the messages are not beside it, the tab says how far the work is.
            let at = view.plan.as_ref().filter(|_| tab == Tab::Work && self.room == Room::One).and_then(|plan| plan::at(plan, ink.say));
            let button = Button::new(SharedString::from(format!("tab-{name}"))).label(at.unwrap_or_else(|| name.to_string())).small().on_click(cx.listener(move |page, _, _, cx| page.pick_tab(tab, cx)));
            row.push(if shown == tab { button.ghost().selected(true) } else { button.ghost() }.into_any_element());
        }
        if self.is_whole() {
            // The prompt stays last.
            let at = row.len() - usize::from(self.shows_prompt);
            row.splice(at..at, self.file_tabs(shown == Tab::File, ink, cx));
        }
        // The files are put away: here they are brought back.
        let files = (self.is_whole() && panes::is_folded(&pane::CHAT_FILES, cx)).then(|| folds(&pane::CHAT_FILES, false, icon::SHOW_FILES, word::CHAT_UNFOLD_FILES, ink));
        self.bar(ink).children(files).children(row)
    }

    fn pick_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.tab = tab;
        if tab == Tab::Preview {
            self.see_app(cx);
        }
        cx.notify();
    }

    /// The preview is looked at: what answers is opened, when nothing is yet.
    fn see_app(&mut self, cx: &mut Context<Self>) {
        let Some(project) = self.project_mut() else { return };
        project.offered = None;
        let shown = project.preview.port.filter(|port| project.listening.contains(port));
        let first = project.listening.first().copied().filter(|_| project.machine == Machine::Sandbox);
        if let (None, Some(port)) = (shown, first) {
            self.show_port(port, cx);
        }
    }

    /// The files the person looks at, a tab each; one that is not saved has a dot.
    fn file_tabs(&self, is_shown: bool, _ink: &Ink, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(project) = self.project() else { return Vec::new() };
        let tab = |open: &Open| {
            let (opens, closes) = (open.path.clone(), open.path.clone());
            let is_this = is_shown && project.shown.as_ref() == Some(&open.path);
            let name = Button::new(SharedString::from(format!("file-{}", open.path))).label(told(open)).small().on_click(cx.listener(move |page, _, window, cx| page.open_file(&opens, window, cx)));
            let close = Button::new(SharedString::from(format!("close-{}", open.path))).icon(sign(icon::CLOSE)).xsmall().ghost().on_click(cx.listener(move |page, _, _, cx| page.close_file(&closes, false, cx)));
            h_flex().flex_none().child(if is_this { name.ghost().selected(true) } else { name.ghost() }).child(close).into_any_element()
        };
        project.open.iter().filter(|open| open.is_persons).map(tab).collect()
    }

    pub(super) fn pane(&mut self, tab: Tab, view: &View, ink: &Ink, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match tab {
            Tab::Chat => div().into_any_element(), // (`chat_screen` draws the messages)
            Tab::Work => {
                let phases = view.plan.as_ref().map(|plan| plan::phases(plan, ink));
                v_flex().id("pane").flex_1().min_h_0().overflow_y_scroll().p(ink.inset[2]).gap(ink.gap[2]).children(phases).into_any_element()
            }
            Tab::Design => {
                // (Pressed while the agent works, a button could not be heard.)
                let on_say = self.running.is_none().then(|| on_say(cx));
                let canvas = crate::canvas::draw(&view.canvas, &mut self.set, on_say, window, cx);
                v_flex().id("pane").flex_1().min_h_0().overflow_y_scroll().p(ink.inset[2]).child(canvas).into_any_element()
            }
            Tab::Prompt => self.sent(view, ink, cx),
            Tab::Preview => self.app(ink, cx),
            Tab::File => self.file(ink, cx),
            Tab::Files if self.project().is_some_and(|project| project.shown.is_some()) => {
                let back = Button::new("all-files").icon(sign(icon::BACK)).small().ghost().on_click(cx.listener(|page, _, _, cx| page.show_folder(cx)));
                let bar = self.bar(ink).child(back).children(self.file_tabs(true, ink, cx));
                v_flex().flex_1().min_h_0().w_full().child(bar).child(self.file(ink, cx)).into_any_element()
            }
            Tab::Files => self.files(ink, cx),
            Tab::Terminal => self.terminal(ink, cx),
        }
    }

    fn show_folder(&mut self, cx: &mut Context<Self>) {
        if let Some(project) = self.project_mut() {
            project.shown = None;
        }
        cx.notify();
    }

    /// The files, the pane over the terminal, and the messages.
    pub(super) fn project_screen(&mut self, view: &View, ink: &Ink, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let tab = self.shown_tab(view);
        // Put away, the files take no room; the row of tabs brings them back.
        let has_files = !panes::is_folded(&pane::CHAT_FILES, cx);
        let across = if has_files { &[pane::CHAT_TALK, pane::CHAT_FILES][..] } else { &[pane::CHAT_TALK] };
        // (`Room::of` found that they fit; while the window narrows they may not, until the next drawing.)
        let across = panes::fit(self.size.width.into(), across, cx).unwrap_or_default();
        let files = across.get(1).map(|fitted| {
            let bar = self.bar(ink).child(ink.heading(ink.say.say(word::CHAT_TAB_FILES).to_string()).flex_1().min_w_0().truncate()).child(folds(&pane::CHAT_FILES, true, icon::HIDE_FILES, word::CHAT_FOLD_FILES, ink));
            let files = v_flex().flex_none().w(px(fitted.size)).min_h_0().border_r_1().border_color(ink.line).child(bar).child(self.files(ink, cx));
            panes::with_handle(*fitted, HandleEdge::Trailing, files, window, cx)
        });
        let middle = v_flex().flex_1().min_w_0().min_h_0().overflow_hidden();
        let middle = if self.is_terminal_alone(view) {
            // (The row above it is there only to bring the files back.)
            middle.children((!has_files).then(|| self.tabs(tab, view, ink, cx))).child(self.terminal(ink, cx))
        } else {
            let under = self.under(ink, window, cx);
            middle.child(self.tabs(tab, view, ink, cx)).child(self.pane(tab, view, ink, window, cx)).child(under)
        };
        let talk = self.talk(view, ink, window, cx).border_l_1().border_color(ink.line);
        let talk = match across.first() {
            Some(fitted) => panes::with_handle(*fitted, HandleEdge::Leading, talk.flex_none().w(px(fitted.size)), window, cx),
            None => talk,
        };
        h_flex().items_stretch().flex_1().min_h_0().w_full().children(files).child(middle).child(talk).into_any_element()
    }

    /// The terminal under the pane. Put away, or where the page is too low for it, its bar alone, and
    /// what the terminal says of an instance that does not run: nothing else here says it.
    fn under(&mut self, ink: &Ink, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let under = v_flex().flex_none().border_t_1().border_color(ink.line);
        let bar = match panes::fit(self.size.height.into(), &[pane::CHAT_TERMINAL], cx) {
            Some(fitted) if !panes::is_folded(&pane::CHAT_TERMINAL, cx) => {
                let under = under.h(px(fitted[0].size)).child(self.terminal(ink, cx));
                return panes::with_handle(fitted[0], HandleEdge::Leading, under, window, cx);
            }
            Some(_) => self.terminal_bar(true, ink, cx),
            // No button could open it here.
            None => self.bar(ink).child(ink.heading(ink.say.say(word::CHAT_TAB_TERMINAL).to_string())),
        };
        under.child(bar.border_b_0()).children(self.not_running("use-instance", ink, cx))
    }

    // ── What the panes share ─────────────────────────────────────────────

    /// The instance does not run: why, and what the person can do. None while it runs. Each pane that says so
    /// gives its button a name of its own: of two drawn at once with one name, one press does nothing.
    fn not_running(&self, id: &'static str, ink: &Ink, cx: &mut Context<Self>) -> Option<Div> {
        let word = |word: Word| ink.say.say(word).to_string();
        let start = Some((word::CHAT_INSTANCE_START, None));
        let (said, button) = match &self.stands {
            Stands::Runs(_) | Stands::Here => return None,
            Stands::Nowhere(why) => (why.clone(), None),
            Stands::Starting => (word(word::CHAT_GETTING_READY), None),
            Stands::None if self.is_waking_here() => (word(word::CHAT_GETTING_READY), None),
            Stands::None => (word(word::CHAT_NO_INSTANCE), start),
            Stands::InAnotherTab(id) => (word(word::CHAT_IN_ANOTHER_TAB), Some((word::CHAT_USE_IT_HERE, Some(id.clone())))),
            Stands::Stopped(why) => (why.clone().unwrap_or_else(|| word(word::CHAT_INSTANCE_STOPPED)), start),
        };
        let button = button.map(|(label, instance)| Button::new(id).debug_selector(|| id.into()).label(ink.say.say(label)).small().primary().on_click(cx.listener(move |page, _, _, cx| page.use_instance(instance.clone(), cx))));
        Some(v_flex().p(ink.inset[2]).gap(ink.gap[1]).items_start().child(div().in_style(&ink.small).child(said)).children(button))
    }

    /// Over the box to type in: the instance is in another tab, or the app has something to show.
    pub(super) fn offered(&self, ink: &Ink, cx: &mut Context<Self>) -> Option<Div> {
        let project = self.project()?;
        let row = |said: String| v_flex().items_start().gap(ink.gap[0]).in_style(&ink.small).child(div().w_full().child(said));
        // (Beside the terminal, that one says it.)
        if let (Stands::InAnotherTab(id), false) = (&self.stands, self.is_whole()) {
            let id = id.clone();
            let here = Button::new("use-it-here").label(ink.say.say(word::CHAT_USE_IT_HERE)).small().primary().on_click(cx.listener(move |page, _, _, cx| page.use_instance(Some(id.clone()), cx)));
            return Some(row(ink.say.say(word::CHAT_IN_ANOTHER_TAB).to_string()).child(here));
        }
        let port = project.offered?;
        if project.machine == Machine::Computer {
            return Some(row(ink.say.fill(word::CHAT_ANSWERS_HERE, &[("port", &port.to_string())]).to_string()).child(self.in_the_browser(port, ink)));
        }
        let port = port.to_string();
        let open = Button::new("see-app").label(ink.say.say(word::CHAT_PREVIEW_OPEN)).small().primary().on_click(cx.listener(|page, _, _, cx| page.pick_tab(Tab::Preview, cx)));
        Some(row(ink.say.fill(word::CHAT_PREVIEW_READY, &[("port", &port)])).child(open))
    }

    /// A strip of buttons over a pane.
    fn bar(&self, ink: &Ink) -> Div {
        h_flex().flex_none().flex_wrap().gap(ink.gap[0]).px(ink.inset[1]).py(ink.inset[0]).border_b_1().border_color(ink.line)
    }

    // ── The files ────────────────────────────────────────────────────────

    fn files(&mut self, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        // (Beside the terminal, that one says it.)
        let not_running = self.not_running("use-instance-files", ink, cx).filter(|_| !self.is_whole());
        let Some(project) = self.project() else { return div().into_any_element() };
        let mut column: Vec<AnyElement> = Vec::new();
        column.extend(not_running.map(IntoElement::into_any_element));
        if !project.open.is_empty() {
            column.push(ink.hint(word::CHAT_OPEN_FILES).into_any_element());
            for open in &project.open {
                column.push(self.open_line(open, project, ink, cx));
            }
        }
        // In the sandbox every folder is in the same home; on this computer the whole path says which.
        let folder = match project.machine {
            Machine::Sandbox => project.folder.strip_prefix(&project.home).unwrap_or(&project.folder).trim_start_matches('/'),
            Machine::Computer => &project.folder,
        };
        column.push(ink.note(ink.say.fill(word::CHAT_FOLDER, &[("path", folder)])).pt(ink.inset[0]).into_any_element());
        if project.entries.is_empty() {
            column.push(ink.hint(word::CHAT_FOLDER_EMPTY).into_any_element());
        }
        for entry in project.tree() {
            column.push(self.entry(entry, project, ink, cx));
        }
        column.extend(project.note.clone().map(|note| ink.note(note).pt(ink.inset[0]).into_any_element()));
        let list = v_flex().id("files").flex_1().min_h_0().overflow_y_scroll().p(ink.inset[1]).gap(ink.gap[0]).children(column);
        v_flex().flex_1().min_h_0().w_full().child(list).children(self.whole_folder(ink, cx)).into_any_element()
    }

    /// What is done with the whole folder: only a browser page has these.
    #[cfg(target_family = "wasm")]
    fn whole_folder(&self, ink: &Ink, cx: &mut Context<Self>) -> Option<Div> {
        let is_there = matches!(self.stands, Stands::Runs(_));
        let download = Button::new("download").label(ink.say.say(word::CHAT_DOWNLOAD)).small().ghost().disabled(!is_there).on_click(cx.listener(|page, _, _, cx| page.download(cx)));
        let upload = Button::new("upload").label(ink.say.say(word::CHAT_UPLOAD)).small().ghost().disabled(!is_there).on_click(cx.listener(|page, _, _, cx| page.upload(cx)));
        Some(h_flex().flex_none().flex_wrap().gap(ink.gap[0]).p(ink.inset[0]).border_t_1().border_color(ink.line).child(download).child(upload))
    }

    #[cfg(not(target_family = "wasm"))]
    fn whole_folder(&self, _: &Ink, _: &mut Context<Self>) -> Option<Div> {
        None
    }

    /// A row that is pressed.
    fn row(&self, id: String, is_shown: bool, ink: &Ink) -> gpui::Stateful<Div> {
        let (hover, picked) = (ink.hover, ink.picked);
        h_flex().id(SharedString::from(id)).w_full().gap(ink.gap[0]).px(ink.inset[0]).rounded(ink.round).cursor_pointer().hover(move |row| row.bg(hover)).when(is_shown, |row| row.bg(picked))
    }

    fn open_line(&self, open: &Open, project: &Project, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let path = open.path.clone();
        self.row(format!("open-{path}"), project.shown.as_ref() == Some(&path), ink)
            .child(ink.code(told(open)).flex_1().min_w_0().truncate())
            .when(open.is_agents, |row| row.child(ink.pill(ink.say.say(word::CHAT_IN_THE_PROMPT))))
            .on_click(cx.listener(move |page, _, window, cx| page.open_file(&path, window, cx)))
            .into_any_element()
    }

    fn entry(&self, entry: &Entry, project: &Project, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let (path, is_folder) = (entry.path.clone(), entry.is_folder);
        let icon = match (is_folder, project.expanded.contains(&path)) {
            (true, true) => icon::OPEN,
            (true, false) => icon::CLOSED,
            (false, _) => icon::FILE,
        };
        self.row(format!("entry-{path}"), false, ink)
            // Set in as far as it is deep in the folder.
            .pl(ink.inset[0] + ink.inset[1] * path.matches('/').count() as f32)
            .child(ink.icon(icon, ink.soft))
            .child(ink.code(name_of(&path).to_string()).flex_1().min_w_0().truncate())
            .children((!is_folder).then(|| ink.note(plan::size(entry.size))))
            .on_click(cx.listener(move |page, _, window, cx| match is_folder {
                true => page.unfold_folder(&path, cx),
                false => page.open_file(&path, window, cx),
            }))
            .into_any_element()
    }

    /// The file in its editor, with what it is saved by.
    fn file(&mut self, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let shown = self.project().and_then(|project| Some((project, project.file(project.shown.as_deref()?)?)));
        let Some((project, open)) = shown else { return div().into_any_element() };
        let (path, saves, keeps) = (open.path.clone(), open.path.clone(), open.path.clone());
        let save = Button::new("save").label(ink.say.say(word::CHAT_SAVE)).small().primary().disabled(!open.is_changed()).on_click(cx.listener(move |page, _, _, cx| page.save_file(&saves, false, cx)));
        let bar = self.bar(ink).child(ink.code(path).flex_1().min_w_0().truncate()).child(save);
        let editor = open.editor.as_ref().map(|editor| EditorBox::new(&editor.state).h_full().bordered(false));
        v_flex()
            .id("file")
            .flex_1()
            .min_h_0()
            .w_full()
            .on_key_down(cx.listener(move |page, event: &gpui::KeyDownEvent, _, cx| {
                if event.keystroke.modifiers.secondary(cx) && event.keystroke.key == "s" {
                    page.save_file(&keeps, false, cx);
                    cx.stop_propagation();
                }
            }))
            .child(bar)
            .children(project.asks.clone().map(|asks| self.asks(asks, ink, cx)))
            .children(project.note.clone().map(|note| ink.note(note).px(ink.inset[1]).text_color(ink.warn)))
            .child(div().flex_1().min_h_0().w_full().in_style(&ink.code).children(editor))
            .into_any_element()
    }

    /// What the person is asked before a change of theirs, or another's, is lost.
    fn asks(&self, asks: Asks, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let button = |id: &'static str, label: Word| Button::new(id).label(ink.say.say(label)).small();
        let (said, first, second) = match asks {
            Asks::Closing(path) => {
                let (saves, closes) = (path.clone(), path.clone());
                (
                    ink.say.fill(word::CHAT_NOT_SAVED, &[("path", &path)]),
                    button("save-first", word::CHAT_SAVE).primary().on_click(cx.listener(move |page, _, _, cx| page.save_file(&saves, false, cx))),
                    button("close-anyway", word::CHAT_CLOSE_ANYWAY).on_click(cx.listener(move |page, _, _, cx| page.close_file(&closes, true, cx))),
                )
            }
            Asks::Changed(path) => {
                let (saves, reads) = (path.clone(), path.clone());
                (
                    ink.say.fill(word::CHAT_CHANGED_MEANWHILE, &[("path", &path)]),
                    button("save-over", word::CHAT_SAVE_OVER).on_click(cx.listener(move |page, _, _, cx| page.save_file(&saves, true, cx))),
                    button("take-new", word::CHAT_TAKE_NEW).on_click(cx.listener(move |page, _, window, cx| page.read_file(&reads, window, cx))),
                )
            }
        };
        let keep = button("keep-editing", word::CHAT_KEEP_EDITING).ghost().on_click(cx.listener(|page, _, _, cx| page.not_asked(cx)));
        self.bar(ink).border_color(ink.attention).in_style(&ink.small).child(div().flex_1().child(said)).child(first).child(second).child(keep)
    }

    // ── The terminal, and what goes on ───────────────────────────────────

    /// The terminal's bar: what the pane shows, and the button that puts it away where it stands
    /// under another. Put away, it shows neither, and each button brings it back.
    fn terminal_bar(&self, is_folded: bool, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let tab = |id: &'static str, label: Word, runs: bool| {
            let button = Button::new(id).debug_selector(|| id.into()).label(ink.say.say(label)).xsmall().on_click(cx.listener(move |page, _, _, cx| {
                page.shows_runs = runs;
                if is_folded {
                    // (Once this press is done: every page is read again then, this one too.)
                    cx.defer(|cx| panes::fold(pane::CHAT_TERMINAL.name, false, cx));
                }
                cx.notify();
            }));
            if self.shows_runs == runs && !is_folded { button.ghost().selected(true) } else { button.ghost() }
        };
        let (icon, told) = if is_folded { (icon::SHOW_TERMINAL, word::CHAT_UNFOLD_TERMINAL) } else { (icon::HIDE_TERMINAL, word::CHAT_FOLD_TERMINAL) };
        let is_under = self.is_whole() && !self.view.as_ref().is_some_and(|view| self.is_terminal_alone(view));
        let fold = is_under.then(|| folds(&pane::CHAT_TERMINAL, !is_folded, icon, told, ink));
        self.bar(ink).child(tab("low-terminal", word::CHAT_TAB_TERMINAL, false)).child(tab("low-runs", word::CHAT_TAB_RUNS, true)).child(div().flex_1()).children(fold)
    }

    fn terminal(&mut self, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let column = v_flex().debug_selector(|| "terminal".into()).flex_1().min_h_0().w_full().child(self.terminal_bar(false, ink, cx));
        if let Some(why) = self.not_running("use-instance", ink, cx) {
            return column.child(why).into_any_element();
        }
        if self.shows_runs {
            return column.child(self.runs(ink, cx)).into_any_element();
        }
        let Some(name) = self.project().and_then(|project| project.terminal.clone()) else {
            // Opened once this drawing is done.
            let page = cx.entity();
            cx.defer(move |cx| page.update(cx, |page, cx| page.open_terminal(cx)));
            return column.into_any_element();
        };
        let again = crate::terminals::ended(&name).then(|| Button::new("new-terminal").label(ink.say.say(word::CHAT_NEW_TERMINAL)).small().on_click(cx.listener(|page, _, _, cx| page.open_terminal(cx))));
        let screen = terminal::draw_in_a_pane(&format!("chat-terminal/{name}"), &name, &mut self.terminals, cx);
        column.children(again).child(v_flex().flex_1().min_h_0().w_full().child(screen)).into_any_element()
    }

    fn runs(&self, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let runs = self.project().map(|project| &project.runs[..]).unwrap_or_default();
        let none = runs.is_empty().then(|| ink.hint(word::CHAT_NO_RUNS));
        let lines: Vec<Div> = runs.iter().map(|run| self.run(run, ink, cx)).collect();
        v_flex().id("runs").flex_1().min_h_0().overflow_y_scroll().p(ink.inset[1]).gap(ink.gap[1]).children(none).children(lines).into_any_element()
    }

    fn run(&self, run: &Run, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let button = |what: &'static str, label: Word| {
            let name = run.name.clone();
            Button::new(SharedString::from(format!("{what}-{name}"))).label(ink.say.say(label)).xsmall().on_click(cx.listener(move |page, _, _, cx| page.change_run(what, &name, cx)))
        };
        let (stands, buttons) = match run.state.as_str() {
            "running" => (word::CHAT_RUN_RUNNING, vec![button("suspend", word::CHAT_SUSPEND), button("stop", word::CHAT_STOP)]),
            "suspended" => (word::CHAT_RUN_SUSPENDED, vec![button("resume", word::CHAT_RESUME), button("stop", word::CHAT_STOP)]),
            _ => (word::CHAT_RUN_ENDED, Vec::new()),
        };
        let code = run.code.map(|code| format!(" ({code})")).unwrap_or_default();
        let ports = run.ports.iter().map(|port| ink.pill(ink.say.fill(word::CHAT_PORT, &[("port", &port.to_string())])));
        // (Of this computer only: a port of the sandbox is not one of the person's browser.)
        let opens: Vec<Button> = if self.machine() == Machine::Computer { run.ports.iter().map(|port| self.in_the_browser(*port, ink)).collect() } else { Vec::new() };
        let top = h_flex().flex_wrap().gap(ink.gap[1]).in_style(&ink.small).child(run.name.clone()).child(ink.note(format!("{}{code}", ink.say.say(stands)))).children(ports).child(div().flex_1()).children(opens).children(buttons);
        v_flex().flex_shrink_0().gap(ink.gap[0]).child(top).child(ink.code(run.command.clone()).text_color(ink.soft)).children(run.last.iter().map(|line| ink.code(line.clone())))
    }

    // ── The app ──────────────────────────────────────────────────────────

    /// Opens what answers on a port of this computer in the person's own browser.
    fn in_the_browser(&self, port: u16, ink: &Ink) -> Button {
        Button::new(("in-the-browser", port as usize)).label(ink.say.say(word::CHAT_OPEN_IN_BROWSER)).small().on_click(move |_, _, cx| cx.open_url(&format!("http://localhost:{port}")))
    }

    /// What answers on this computer: no page is shown inside this window, so each port has its button.
    #[cfg(not(target_family = "wasm"))]
    fn app(&mut self, ink: &Ink, _: &mut Context<Self>) -> AnyElement {
        let ports = self.project().map(|project| &project.listening[..]).unwrap_or_default();
        let none = ports.is_empty().then(|| ink.hint(word::CHAT_NOTHING_LISTENS));
        let line = |port: &u16| h_flex().flex_wrap().gap(ink.gap[1]).in_style(&ink.small).child(ink.say.fill(word::CHAT_ANSWERS_HERE, &[("port", &port.to_string())])).child(self.in_the_browser(*port, ink));
        v_flex().id("app").flex_1().min_h_0().overflow_y_scroll().p(ink.inset[2]).gap(ink.gap[1]).children(none).children(ports.iter().map(line)).into_any_element()
    }

    /// The app something in the instance serves: which port, and under it the frame's own room.
    #[cfg(target_family = "wasm")]
    fn app(&mut self, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        if let Some(why) = self.not_running("use-instance-preview", ink, cx) {
            return why.flex_1().into_any_element();
        }
        let (Stands::Runs(id), Some(project)) = (self.stands.clone(), self.project()) else { return div().into_any_element() };
        let (port, is_phone) = (project.preview.port, project.is_phone);
        let answers = port.is_some_and(|port| project.listening.contains(&port));
        let ports = project.listening.iter().map(|one| {
            let one = *one;
            let button = Button::new(("port", one as usize)).label(ink.say.fill(word::CHAT_PORT, &[("port", &one.to_string())])).small().on_click(cx.listener(move |page, _, _, cx| page.show_port(one, cx)));
            if Some(one) == port { button.ghost().selected(true) } else { button.ghost() }
        });
        let ports: Vec<Button> = ports.collect();
        let reload = Button::new("reload").label(ink.say.say(word::CHAT_RELOAD)).small().ghost().disabled(!answers).on_click(cx.listener(move |page, _, _, cx| {
            if let Some(port) = port {
                page.show_port(port, cx);
            }
        }));
        let width = Button::new("width").label(ink.say.say(if is_phone { word::CHAT_DESKTOP } else { word::CHAT_PHONE })).small().ghost().on_click(cx.listener(|page, _, _, cx| {
            if let Some(project) = page.project_mut() {
                project.is_phone = !project.is_phone;
            }
            cx.notify();
        }));
        let errors = project.preview.errors.last().filter(|_| answers).map(|error| {
            let said = ink.say.fill(word::CHAT_ERRORS, &[("count", &project.preview.errors.len().to_string()), ("error", error)]);
            ink.note(said).w_full().px(ink.inset[1]).py(ink.inset[0]).text_color(ink.warn).truncate()
        });
        let note = project.note.clone().map(|note| ink.note(note).px(ink.inset[1]).text_color(ink.warn));
        let link = project.preview.link.clone().map(|address| self.link(address, ink, cx));
        let inside = match (answers, port) {
            (true, _) => crate::host::preview::here(id, project.folder.clone(), is_phone),
            (false, Some(port)) => ink.note(ink.say.fill(word::CHAT_NO_ANSWER_ON, &[("port", &port.to_string())])).p(ink.inset[2]).into_any_element(),
            (false, None) => ink.hint(word::CHAT_NOTHING_LISTENS).p(ink.inset[2]).into_any_element(),
        };
        let bar = self.bar(ink).children(ports).child(div().flex_1()).child(width).child(reload);
        v_flex().flex_1().min_h_0().w_full().child(bar).children(errors).children(note).children(link).child(div().flex_1().min_h_0().w_full().child(inside)).into_any_element()
    }

    /// A link to another site was pressed in the app, or it says so: the whole address, and the only
    /// button that opens it. It opens the address it stands beside, whatever the app says meanwhile.
    #[cfg(target_family = "wasm")]
    fn link(&self, address: String, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let button = |id: &'static str, label: Word| Button::new(id).label(ink.say.say(label)).small();
        let said = ink.code(address.clone()).w_full();
        let open = button("leave-open", word::CHAT_LEAVE_OPEN).on_click(cx.listener(move |page, _, _, cx| page.leave(Some(&address), cx)));
        let not = button("leave-not", word::CHAT_LEAVE_NOT).ghost().on_click(cx.listener(|page, _, _, cx| page.leave(None, cx)));
        v_flex().w_full().p(ink.inset[1]).gap(ink.gap[0]).in_style(&ink.small).child(ink.say.say(word::CHAT_LEAVE)).child(said).child(h_flex().gap(ink.gap[1]).child(open).child(not))
    }
}

/// An open file's name, with a dot while it is not saved.
fn told(open: &Open) -> String {
    format!("{}{}", name_of(&open.path), if open.is_changed() { " •" } else { "" })
}
