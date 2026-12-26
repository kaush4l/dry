//! What the frame shows of the app's own, before what a page puts in a
//! region: `- shows:` in `ui/layout.md` (or the shown theme's own
//! `layout.md`). `pages` is the list of pages, `themes` a dropdown of the
//! themes, `variations` the shown theme's variations as one segmented
//! control. A pick calls `set_preferences`, as a button on a page does, so
//! the choice is kept and every reload shows it: the page list is how a
//! page is opened, with no flag.
//!
//! `running` is everything that runs, on every page: the instances and
//! the sessions in one list, what needs the person first (`running.rs`).
//! What is Markdown and what is drawn here:
//!
//! | part | where it is said |
//! |---|---|
//! | which region shows the list, and before or after the pages | `ui/layout.md`, `- shows: pages, running` |
//! | one line: which of a record's words go where, what a press calls | `ui/components/running-line.md` |
//! | the mark, the cut words, the fill of the open one | the element `status-line` (`elements.rs`), in the theme's tokens |
//! | the records, their states and their order | `running.rs`, into the object `running` |
//! | the heading with its count, the lines under one another, the fold | here |
//!
//! The pages, the themes and the variations are drawn here whole, from
//! the library's buttons; only the list of what runs has a component.
//! In a column folded into the content (a narrow window) the list is a
//! row that wraps: each line its mark and its name, no wider than
//! `MOST_FOLDED`, without the words under it; and only what has not ended,
//! then one line that counts the ended and opens the server page.
//!
//! `palette` is the button that opens the command palette (the element
//! `palette`, `palette/overlay.rs`).

use std::rc::Rc;
use std::sync::Arc;

use dry_core::id as token;
use dry_core::ui::{Call, Element, Given, Language, Node, word};
use gpui::prelude::FluentBuilder as _;
use gpui::{AnyElement, App, Global, IntoElement, ParentElement, SharedString, Styled, Window, div, px};
use gpui_component::Selectable as _;
use gpui_component::button::{Button, ButtonGroup, ButtonVariants as _};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::{Sizable as _, h_flex, v_flex};

use crate::bridge::{CurrentLook, hsla};
use crate::components::Typed;
use crate::text::{self, InStyle as _, style};
use crate::view::{CurrentSource, CurrentUi, Probe};

/// The page the list leaves out: every element in every look, which the
/// build, `dry --check` and the reference read. It is no page for a
/// person at work, so nothing leads to it but its name: `dry --page
/// gallery`, or `?page=gallery` in a browser.
const NOT_LISTED: &str = "gallery";

/// Whether the page named `name` is one a person is shown the way to: in
/// the page list, and among the pages the app says it has to open.
pub fn listed(name: &str) -> bool {
    name != NOT_LISTED
}

/// The pages the page list leaves out though the app has them: an engine's
/// runs (home), one run, and several things side by side. Each opens from
/// a tile, a chord or the command palette. The list is the app's six
/// places and the pages a person saved.
const NOT_IN_THE_LIST: [&str; 3] = ["home", "instance", "workspace"];

/// The name of the list of what runs, in `- shows:` and in the core's
/// `FRAME_LISTS`, which says its component and its object.
pub const RUNNING: &str = "running";

/// The widest a line of what runs is in a folded column, in px: room for
/// a mark and a name of a few words; a longer name is cut.
const MOST_FOLDED: f32 = 200.;

/// Everything that runs, as the frame lists it: an element for each, as
/// `ui/components/running-line.md` lays one out with its record in it, and
/// how many need the person. Made again whenever state is read (`of`).
pub struct CurrentRunning {
    pub lines: Rc<[Node]>,
    /// How many more are at rest (`running::rests`): they are one line.
    pub rest: usize,
    /// What a press on that line does: it opens the one of them that changed last.
    pub opens: Option<Call>,
    /// How many of the super agent's quests do: the page list says so beside its page.
    pub quests: usize,
}

impl Global for CurrentRunning {}

impl CurrentRunning {
    /// The list as `data` has it now, while the page named `page` is the
    /// one shown: a line is marked as open only on the page that has its
    /// thing open (`shown_on`).
    pub fn of(ui: &dry_core::ui::Ui, data: &dry_core::ui::Data, page: &str) -> CurrentRunning {
        // On the workspace's page the thing in front is the one its
        // focused pane shows (the object `pane-tabs` says which).
        let in_front = |tab: &&dry_core::Record| tab.some("shown").is_some() && tab.some("focused").is_some() && matches!(&*tab.words("kind"), "session" | "instance");
        let front = data.records("pane-tabs").iter().find(in_front).map(|tab| tab.words("thing"));
        let front = front.as_deref().filter(|_| page == crate::workspace::PAGE);
        // (The one that is open keeps its line also while it rests.)
        let rest: Vec<String> = data.records(RUNNING).iter().filter(|one| crate::running::rests(one)).map(|one| format!("/{}/", one.id)).collect();
        let is_open = |line: &Node| matches!(line.element, Element::StatusLine { open: Some(_), .. });
        let lines: Vec<Node> = ui.frame_list(RUNNING, data).iter().map(|line| shown_on(line, page, front)).collect();
        let (over, lines): (Vec<Node>, Vec<Node>) = lines.into_iter().partition(|line| !is_open(line) && rest.iter().any(|id| line.id.contains(id.as_str())));
        let opens = over.iter().find_map(|line| match &line.element {
            Element::StatusLine { call, .. } => call.clone(),
            _ => None,
        });
        CurrentRunning { lines: lines.into(), rest: over.len(), opens, quests: crate::tasks::need_you(data) }
    }
}

/// A line of what runs as it is drawn while the page named `page` is
/// shown. Its record names the page that has it open (`running::records`);
/// on any other page it is not the open one, and is not marked. So the
/// mark follows the page really shown, whichever way it was opened. On
/// the workspace's page, where many things are open at once, the marked
/// line is the one a press on which opens `front`: the thing the focused
/// pane shows.
fn shown_on(node: &Node, page: &str, front: Option<&str>) -> Node {
    let mut line = node.clone();
    let Element::StatusLine { open, call, .. } = &mut line.element else { return line };
    if page == crate::workspace::PAGE {
        let opens = call.as_ref().and_then(|call| call.with.iter().find(|(name, _)| &**name == "id")).and_then(|(_, given)| match given {
            Given::Words(id) => Some(&**id),
            _ => None,
        });
        *open = (opens.is_some() && opens == front).then(|| page.into());
    } else if open.as_deref() != Some(page) {
        *open = None;
    }
    line
}

/// Draw each of `shows`, in order. `across`: the region lays them side by
/// side (the header, the footer, or a column folded into the content).
/// While `dry --check` lays the page out, each records its box as
/// `frame/<what>`, so the check sees these too. One with nothing to show
/// (the list of what runs, while nothing does) takes no room at all.
pub fn draw(shows: &[&str], across: bool, kept: &mut Typed, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    shows
        .iter()
        .filter_map(|shown| {
            let drawn = match *shown {
                "pages" => pages(across, kept, cx),
                RUNNING => running(across, kept, window, cx)?,
                crate::palette::PALETTE => crate::elements::held(&palette_button(crate::chat::ink::language(cx)), kept, window, cx),
                "themes" => themes(kept, cx),
                _ => variations(kept, cx),
            };
            Some(div().relative().when(!across, |whole| whole.w_full().min_w_0()).child(drawn).children(probe(format!("frame/{shown}"), cx)).into_any_element())
        })
        .collect()
}

/// While `dry --check` lays the page out (`Probe`), a layer recording its
/// parent's box under `id`; nothing otherwise. The parent is `relative`.
fn probe(id: String, cx: &App) -> Option<impl IntoElement + use<>> {
    cx.has_global::<Probe>().then(|| gpui::canvas(move |bounds, _, cx| cx.global_mut::<Probe>().boxes.push((id, bounds)), |_, _, _, _| {}).absolute().inset_0())
}

/// A line of what runs as a folded column shows it: its mark and its
/// name. What it is doing is left out: a row of them is read at a glance,
/// and its page says the rest.
fn folded(node: &Node) -> Node {
    let mut short = node.clone();
    if let Element::StatusLine { about, .. } = &mut short.element {
        *about = None;
    }
    short
}

/// The button that opens the command palette, as the frame shows it: the
/// element `palette`, with a word for what it does.
fn palette_button(language: &Language) -> Node {
    Node { id: "frame/palette".into(), region: dry_core::Region::Header, element: Element::Palette { hint: Some(language.say(word::PALETTE_SEARCH).into()) } }
}

/// The lines of what runs, each cut short (`folded`) where the column is
/// folded into a row before the page's own content, and then one line that
/// counts what rests, if anything does. A press on that one `opens` the run
/// that rests since last, among its engine's others.
fn folded_lines(lines: &[Node], rest: usize, opens: Option<Call>, across: bool, language: &Language) -> Vec<Node> {
    let mut shown: Vec<Node> = lines.iter().map(|line| if across { folded(line) } else { line.clone() }).collect();
    if rest > 0 {
        let counted = Element::StatusLine { name: crate::running::rest_words(rest, language).into(), about: None, state: crate::running::State::Ended.word().into(), open: None, call: opens };
        shown.push(Node { id: format!("frame/{RUNNING}/rest").into(), region: dry_core::Region::Left, element: counted });
    }
    shown
}

/// The app's own state, which stands there on every page (`running::heading`),
/// then a line for each thing that runs: the chats that answer, the super
/// agent's tasks, the instances and the sessions (`CurrentRunning`), what
/// needs the person first. Down a column the lines sit under one another,
/// each as wide as the column; across, in a row that wraps, each cut short.
/// Those at rest are one count (`folded_lines`).
fn running(across: bool, kept: &mut Typed, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let (listed, rest, opens) = cx.try_global::<CurrentRunning>().map(|now| (now.lines.clone(), now.rest, now.opens.clone()))?;
    let look = &cx.global::<CurrentLook>().0;
    let language = look.language;
    let gap = px(look.size(token::SPACE_GAP_SM));
    // The chats are at hand (`ink::running`), so their clocks go on while no state is read.
    let chats = crate::chat::ink::running(language).into_iter().map(|one| {
        let line = Element::StatusLine { name: one.name.into(), about: Some(one.doing.into()), state: one.state.word().into(), open: None, call: Some(pick("page", one.page)) };
        Node { id: format!("frame/{RUNNING}/{}", one.id).into(), region: dry_core::Region::Left, element: line }
    });
    let mut lines: Vec<Node> = chats.chain(listed.iter().cloned()).collect();
    lines.sort_by_key(|line| !needs_you(line));
    let states: Vec<&str> = lines.iter().filter_map(state_of).collect();
    let ((says, state), is_ready) = crate::models::chip::answers(cx, |model, _| (crate::running::heading(&states, model, language), matches!(model, crate::running::Answers::Ready(_))));
    let call = (!is_ready && says_what_it_lacks(&states)).then(|| pick("page", crate::models::chip::PAGE));
    let heading = Node { id: format!("frame/{RUNNING}/state").into(), region: dry_core::Region::Left, element: Element::StatusLine { name: says.into(), about: None, state: state.word().into(), open: None, call } };
    // Only what has not ended, and one line for the rest.
    let lines = [heading].into_iter().chain(folded_lines(&lines, rest, opens, across, language));
    let mut drawn = Vec::new();
    for node in lines {
        let line = crate::elements::held(&node, kept, window, cx);
        let place = div().relative().min_w_0().map(|place| if across { place.flex_none().max_w(px(MOST_FOLDED)) } else { place.w_full() });
        drawn.push(place.child(line).children(probe(format!("{} (statusline)", node.id), cx)));
    }
    Some(match across {
        true => h_flex().flex_wrap().gap(gap).children(drawn).into_any_element(),
        false => v_flex().w_full().min_w_0().gap(gap).children(drawn).into_any_element(),
    })
}

/// How the thing of this line stands.
fn state_of(line: &Node) -> Option<&str> {
    match &line.element {
        Element::StatusLine { state, .. } => Some(state),
        _ => None,
    }
}

fn needs_you(line: &Node) -> bool {
    state_of(line) == Some(crate::running::State::NeedsYou.word())
}

/// A name as the person reads it: `gallery` is Gallery.
fn title(name: &str) -> SharedString {
    let mut letters = name.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect::<String>()).unwrap_or_default().into()
}

/// What the person reads for a value the app itself names (`light`, `every command`, a wallpaper): the words
/// under `values`. None for any other, such as a theme's own variation: it is called what its maker called it.
pub fn said(value: &str, language: &Language) -> Option<SharedString> {
    language.of(&format!("values.{}", dry_core::plain(value))).map(Into::into)
}

/// The call that picks `value` for the preference `name`.
pub fn pick(name: &str, value: &str) -> Call {
    Call { tool: "set_preferences".into(), with: Arc::from([(name.into(), Given::Words(value.into()))]) }
}

/// The names in the page list: the pages of the app (`listed`, less
/// `NOT_IN_THE_LIST`), in order (`pages::in_order`): the dashboard first,
/// then the others the app ships and those saved while it runs, settings
/// last. One in a folder is there while the page above it is on the way to
/// the page `shown`, so the list is as deep as the person has gone.
fn in_the_list<'a>(ui: &'a dry_core::ui::Ui, shown: &str) -> Vec<&'a str> {
    let above = |name: &str| name.rsplit_once('/').is_none_or(|(above, _)| shown == above || shown.starts_with(&format!("{above}/")));
    crate::pages::in_order(ui).into_iter().map(|page| &*page.name).filter(|name| above(name) && !NOT_IN_THE_LIST.contains(name)).collect()
}

/// The page list (`in_the_list`). The shown one is marked, and a change
/// waiting on one is said by a dot. The super agent's page has the count of
/// those of its quests that need the person beside its name. Down a column; across, as a row of
/// tabs, when the column is folded into the content.
fn pages(across: bool, kept: &Typed, cx: &App) -> AnyElement {
    let shown = &cx.global::<CurrentSource>().0.name;
    let CurrentUi { ui, pending } = cx.global::<CurrentUi>();
    let names = in_the_list(ui, shown);
    let waits = |name: &str| pending.iter().any(|(kind, pending, _)| *kind == "page" && pending == name);
    let need_you = cx.try_global::<CurrentRunning>().map_or(0, |running| running.quests);
    let look = &cx.global::<CurrentLook>().0;
    let (warns, say) = (hsla(look.color(token::COLOR_WARNING)), look.language);
    let (quiet, plain) = (hsla(look.color(token::COLOR_TEXT_SECONDARY)), hsla(look.color(token::COLOR_TEXT_PRIMARY)));
    let buttons = names.into_iter().map(|name| {
        let kept = kept.clone();
        let call = pick("page", name);
        let words = ui.page(name).map(|page| page.title()).unwrap_or_default();
        let label = if waits(name) { format!("{words} •") } else { words };
        // The number alone is what a screen reader would say of it: the name says what it counts.
        let needs = (need_you > 0 && name == crate::quests::ask::PAGE).then(|| say.fill(word::QUESTS_NEEDS_YOU, &[("count", &need_you.to_string())]));
        let said: SharedString = needs.as_ref().map_or(label.clone(), |needs| format!("{label}, {needs}")).into();
        let count = needs.map(|_| div().text_color(warns).in_style(&style(text::LABEL, cx)).child(need_you.to_string()));
        let deep = name.matches('/').count() as f32;
        let button = Button::new(SharedString::from(format!("page-{name}")))
            // Words at the start of the line, so a step in shows as one: the
            // library centres a button's own label.
            .child(
                h_flex()
                    .gap(px(10.))
                    .when(!across, |words| words.w_full())
                    // The page shown stands out; the way to the others is quieter.
                    .text_color(if *name == **shown { plain } else { quiet })
                    .child(crate::text::sign(crate::icons::of_page(name)).size(px(16.)).flex_none())
                    .child(div().min_w_0().truncate().child(label))
                    .children(count),
            )
            .ghost()
            .accessibility_label(said)
            .selected(*name == **shown)
            .when(!across, |button| button.w_full().justify_start())
            .on_click(move |_, window, cx| crate::press(call.clone(), &kept, window, cx));
        div().when(!across, |step| step.w_full().pl(px(deep * 16.))).child(button)
    });
    match across {
        true => h_flex().flex_wrap().gap(px(4.)).children(buttons).into_any_element(),
        false => v_flex().w_full().gap(px(2.)).children(buttons).into_any_element(),
    }
}

/// The shown theme's name; a click drops down every theme, the shown one
/// checked.
fn themes(kept: &Typed, cx: &App) -> AnyElement {
    let look = &cx.global::<CurrentLook>().0;
    let shown = look.current().name.clone();
    let names: Vec<String> = look.themes.iter().map(|theme| theme.name.clone()).collect();
    let kept = kept.clone();
    Button::new("themes")
        .label(shown.clone())
        .dropdown_caret(true)
        .small()
        .dropdown_menu(move |menu, _, _| {
            names.iter().fold(menu, |menu, name| {
                let (kept, call) = (kept.clone(), pick("theme", name));
                menu.item(PopupMenuItem::new(name.clone()).checked(*name == shown).on_click(move |_, window, cx| crate::press(call.clone(), &kept, window, cx)))
            })
        })
        .into_any_element()
}

/// The shown theme's variations, side by side, the shown one selected:
/// light and dark, then the theme's own.
fn variations(kept: &Typed, cx: &App) -> AnyElement {
    let look = &cx.global::<CurrentLook>().0;
    let names: Vec<String> = look.current().variations().iter().map(|name| name.to_string()).collect();
    let shown = look.variation;
    let buttons = names.iter().enumerate().map(|(index, name)| Button::new(SharedString::from(format!("variation-{name}"))).label(said(name, look.language).unwrap_or_else(|| title(name))).selected(index == shown));
    let kept = kept.clone();
    ButtonGroup::new("variations")
        .small()
        .outline()
        .children(buttons)
        .on_click(move |picked: &Vec<usize>, window, cx| {
            let Some(name) = picked.first().and_then(|index| names.get(*index)) else { return };
            crate::press(pick("variation", name), &kept, window, cx);
        })
        .into_any_element()
}

/// Whether the heading over these says what the model lacks: then a press leads to where one is set.
fn says_what_it_lacks(states: &[&str]) -> bool {
    use crate::running::State;
    !states.iter().any(|state| [State::NeedsYou.word(), State::Working.word()].contains(state))
}

#[cfg(test)]
mod tests {
    use dry_core::ui::LANGUAGES;
    use super::*;

    /// Also over a list of what has ended, or waits.
    #[test]
    fn what_the_model_lacks_can_be_pressed_wherever_it_is_said() {
        assert!(says_what_it_lacks(&[]) && says_what_it_lacks(&["ended", "waiting"]));
        assert!(!says_what_it_lacks(&["ended", "working"]) && !says_what_it_lacks(&["needs-you"]));
    }

    #[test]
    fn a_name_reads_with_a_capital() {
        assert_eq!(title("gallery"), "Gallery");
        assert_eq!(title("midnight"), "Midnight");
        assert_eq!(title(""), "");
    }

    /// What the app itself offers to pick from is said in each language, not by the name it is kept under.
    #[test]
    fn a_value_of_the_apps_own_is_said_in_each_language() {
        let data = crate::state::load(&crate::store::Database::in_memory(), &[]).data;
        for of in ["variations", "reactions", "low-powers", "on-off", "marks", "asks-first", "places"] {
            assert!(!data.records(of).is_empty(), "{of}");
            for value in data.records(of) {
                for language in LANGUAGES {
                    assert!(said(&value.words("name"), language).is_some(), "{of}: {}: {}", language.code, value.words("name"));
                }
            }
        }
        for language in LANGUAGES {
            assert!(crate::wallpaper::DRAWN.iter().chain(&[dry_core::voice::BY_LANGUAGE, dry_core::BY_THEME]).all(|name| said(name, language).is_some()));
        }
        assert_eq!((said("light", &LANGUAGES[1]).unwrap(), said("midnight", &LANGUAGES[1])), ("Claro".into(), None));
    }

    /// The gallery is kept, and reached by its name, but the list does not
    /// lead to it; every other page the app ships is listed.
    #[test]
    fn the_page_list_leaves_out_the_gallery_and_the_app_still_has_it() {
        let ui = dry_core::ui::Ui::shipped();
        assert!(ui.page("gallery").is_ok());
        let names: Vec<&str> = ui.pages().iter().map(|page| &*page.name).filter(|name| listed(name)).collect();
        assert!(!names.contains(&"gallery"), "{names:?}");
        assert_eq!(names.len(), ui.pages().len() - 1);
        for page in ["home", "server", "settings", "settings/state"] {
            assert!(names.contains(&page), "{page}: {names:?}");
        }
    }

    /// As it ships the list is the seven places a person goes to, and what
    /// is left out of it is still a page of the app; a page saved while it
    /// runs is listed with them.
    #[test]
    fn the_page_list_is_the_seven_places_and_what_a_person_saved() {
        let shows = |ui: &dry_core::ui::Ui| in_the_list(ui, "dashboard").into_iter().map(str::to_string).collect::<Vec<_>>();
        let ui = dry_core::ui::Ui::shipped();
        assert_eq!(shows(ui), ["dashboard", "chat", "super-agent", "agents", "models", "server", "settings"]);
        assert!(NOT_IN_THE_LIST.iter().all(|name| ui.page(name).is_ok()));
        let notes = dry_core::ui::File { folder: "pages".into(), name: "notes".into(), text: "## content\n- label: A\n".into() };
        assert_eq!(shows(&dry_core::ui::Ui::with(&[notes], &dry_core::ui::LANGUAGES[0]).0), ["dashboard", "chat", "super-agent", "agents", "models", "server", "notes", "settings"]);
    }

    /// Folded into the content, a line of what runs keeps its mark, its
    /// name, whether it is open and what a press calls, and drops the
    /// words under its name; any other element is as it was.
    #[test]
    fn a_folded_line_of_what_runs_is_its_mark_and_its_name() {
        let call = Call { tool: "open_running".into(), with: Arc::from([("id".into(), Given::Words("shell-2".into()))]) };
        let line = Node {
            id: "frame/running/1/shell-2/1".into(),
            region: dry_core::Region::Left,
            element: Element::StatusLine { name: "shell 2".into(), about: Some("Rang the bell: it may wait for you".into()), state: "needs-you".into(), open: Some("yes".into()), call: Some(call.clone()) },
        };
        let short = folded(&line);
        assert_eq!(short.id, line.id);
        assert_eq!(short.element, Element::StatusLine { name: "shell 2".into(), about: None, state: "needs-you".into(), open: Some("yes".into()), call: Some(call) });
        let other = Node { id: "x/content/1".into(), region: dry_core::Region::Content, element: Element::Separator };
        assert_eq!(folded(&other), other);
    }

    /// Folded into the content, the list is a short line each, then one
    /// line counting what rests, which opens what it is given; with nothing
    /// at rest there is no such line, and with everything at rest only it.
    #[test]
    fn a_folded_list_counts_what_rests() {
        let line = |id: &str, state: &str| Node {
            id: format!("frame/running/1/{id}/1").into(),
            region: dry_core::Region::Left,
            element: Element::StatusLine { name: id.into(), about: Some("Words".into()), state: state.into(), open: None, call: None },
        };
        let said = |lines: &[Node], rest: usize| -> Vec<(String, String)> {
            let shown = folded_lines(lines, rest, None, true, &LANGUAGES[0]);
            shown.iter().map(|node| match &node.element {
                Element::StatusLine { name, state, about: None, .. } => (name.to_string(), state.to_string()),
                other => panic!("{other:?}"),
            }).collect()
        };
        let pair = |name: &str, state: &str| (name.to_string(), state.to_string());
        let many = [line("helper-1", "needs-you"), line("shell-1", "working"), line("codex-3", "failed")];
        assert_eq!(said(&many, 2), [pair("helper-1", "needs-you"), pair("shell-1", "working"), pair("codex-3", "failed"), pair("2 at rest", "ended")]);
        assert_eq!(said(&many[..2], 0), [pair("helper-1", "needs-you"), pair("shell-1", "working")]);
        assert_eq!(said(&[], 1), [pair("1 at rest", "ended")]);
        assert!(folded_lines(&[], 0, None, true, &LANGUAGES[0]).is_empty());
        let opens = pick("page", "home");
        let counted = folded_lines(&many, 1, Some(opens.clone()), true, &LANGUAGES[0]).pop().unwrap();
        assert!(matches!(&counted.element, Element::StatusLine { call: Some(call), .. } if *call == opens), "{counted:?}");
        assert_eq!(&*counted.id, "frame/running/rest");
    }

    /// The frame's header shows the palette's button, before the themes.
    #[test]
    fn the_frame_shows_the_palettes_button_in_its_header() {
        assert_eq!(dry_core::ui::LAYOUT.header.shows, [crate::palette::PALETTE, "themes", "variations"]);
        assert_eq!(palette_button(&LANGUAGES[0]).element, Element::Palette { hint: Some("Search".into()) });
    }

    /// The list the frame shows is the object's records, a line each from
    /// the shipped component, with the count of those that need the
    /// person; and the line marked as open is the one the page shown has
    /// open, and none on a page that has none.
    #[test]
    fn the_frames_list_is_filled_from_the_object_running() {
        let ui = dry_core::ui::Ui::shipped();
        let record = |id: &str, state: &str, open: &str| dry_core::Record {
            id: id.to_string(),
            values: [("name", id), ("what", "shell"), ("where", "On this computer"), ("state", state), ("doing", "Running"), ("open", open)].iter().map(|(name, words)| (name.to_string(), words.to_string())).collect(),
        };
        let mut data = dry_core::ui::Data::new(ui, |_| Vec::new());
        let none = CurrentRunning::of(ui, &data, "home");
        assert_eq!(none.lines.len(), 0);
        data.replace(RUNNING, vec![record("claude-2", "needs-you", "server"), record("helper-1", "needs-you", "instance"), record("shell-1", "working", "")]);
        let some = CurrentRunning::of(ui, &data, "home");
        assert_eq!((some.lines.len(), some.lines.iter().filter(|line| needs_you(line)).count()), (3, 2));
        assert!(matches!(&some.lines[0].element, Element::StatusLine { name, state, .. } if &**name == "claude-2" && &**state == "needs-you"), "{:?}", some.lines[0]);
        // What rests is counted, but for the one that is open.
        let mut over = data.clone();
        over.replace(RUNNING, vec![record("shell-1", "ended", ""), record("helper-1", "waiting", "instance"), record("helper-11", "working", "")]);
        let (shown, away) = (CurrentRunning::of(ui, &over, "instance"), CurrentRunning::of(ui, &over, "home"));
        assert_eq!((shown.lines.len(), shown.rest, away.lines.len(), away.rest), (2, 1, 1, 2));
        // A press on the count opens the first of them.
        let given = |now: &CurrentRunning| now.opens.as_ref().map(|call| (call.tool.to_string(), call.with.to_vec()));
        assert_eq!(given(&away), Some(("open_running".into(), vec![("id".into(), Given::Words("shell-1".into()))])));
        assert_eq!(given(&some), None);
        let marked = |page: &str| -> Vec<String> {
            let lines = CurrentRunning::of(ui, &data, page).lines;
            lines.iter().filter_map(|line| match &line.element {
                Element::StatusLine { name, open: Some(_), .. } => Some(name.to_string()),
                _ => None,
            }).collect()
        };
        assert_eq!(marked("server"), ["claude-2"]);
        assert_eq!(marked("instance"), ["helper-1"]);
        assert!(marked("home").is_empty() && marked("gallery").is_empty());
        // The app that ships shows both; a theme's or a person's layout may show the pages alone.
        assert_eq!(dry_core::ui::LAYOUT.left.shows, ["pages", "running"]);
    }

    /// A pick is a call the tool takes: `set_preferences` with one value.
    #[test]
    fn a_pick_calls_set_preferences() {
        let call = pick("page", "gallery");
        assert_eq!(&*call.tool, "set_preferences");
        assert_eq!(&*call.with, [("page".into(), Given::Words("gallery".into()))]);
    }
}
