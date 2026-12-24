//! The project's screen with its terminal put away, in a window of GPUI's own for tests.

use gpui::{Modifiers, TestAppContext, VisualTestContext, WindowHandle, size};

use super::*;
use crate::panes::CurrentArranged;
use crate::panes::moved::{Folder, reads};

fn a_project() -> chat::Folder {
    chat::Folder { home: "/home/user".into(), path: "dev/ada".into(), ..chat::Folder::default() }
}

/// The page in a wide window, on an agent with a project whose instance `stands` so, and what the model
/// is sent over its terminal.
fn page(folder: &Folder, stands: Stands, down: f32, cx: &mut TestAppContext) -> (WindowHandle<Page>, VisualTestContext) {
    let page = tests::page(&tests::store_over(Arc::new(engine::Memory::default())), cx);
    reads(folder, cx);
    page.update(cx, |page, _, cx| {
        page.see_folder(Some(&a_project()));
        page.stands = stands;
        page.shows_prompt = true;
        cx.notify();
    })
    .unwrap();
    let window = VisualTestContext::from_window(page.into(), cx);
    window.simulate_resize(size(px(1500.), px(down)));
    window.run_until_parked();
    assert_eq!(page.update(cx, |page, _, _| page.room).unwrap(), Room::Project);
    (page, window)
}

fn put_away(cx: &mut VisualTestContext) {
    cx.update(|_, cx| crate::panes::fold("chat-terminal", true, cx));
    cx.run_until_parked();
}

/// Where what is named so was drawn, if it was, and wholly in the window.
fn drawn(name: &'static str, cx: &mut VisualTestContext) -> bool {
    let window = cx.update(|window, _| window.viewport_size());
    cx.debug_bounds(name).is_some_and(|bounds| bounds.bottom() <= window.height && bounds.size.height > px(0.))
}

#[gpui::test]
fn an_instance_that_does_not_run_is_told_with_its_button_though_the_terminal_is_put_away(cx: &mut TestAppContext) {
    for (n, stands) in [Stands::Stopped(None), Stands::InAnotherTab("i-1".into())].into_iter().enumerate() {
        let folder = Folder::new(&format!("notice-{n}"));
        let (_, mut window) = page(&folder, stands, 900., cx);
        assert!(drawn("use-instance", &mut window), "beside the terminal");
        put_away(&mut window);
        assert!(drawn("use-instance", &mut window), "with the terminal put away");
    }
}

/// With nothing to stand over it the terminal has the whole room, put away or not: an empty pane says
/// nothing. A file that is opened stands over it again.
#[gpui::test]
fn a_terminal_with_nothing_over_it_has_the_room_of_both(cx: &mut TestAppContext) {
    let folder = Folder::new("alone");
    let (page, mut window) = page(&folder, Stands::Stopped(None), 900., cx);
    let high = |window: &mut VisualTestContext| window.debug_bounds("terminal").map(|bounds| f32::from(bounds.size.height));
    assert!(high(&mut window).is_some_and(|high| high < 300.), "under what the model is sent");
    page.update(cx, |page, _, cx| page.show_prompt(false, cx)).unwrap();
    window.run_until_parked();
    // (What it reads then knows no project: ada's is of this test alone.)
    page.update(cx, |page, _, cx| {
        page.see_folder(Some(&a_project()));
        cx.notify();
    })
    .unwrap();
    window.run_until_parked();
    assert!(high(&mut window).is_some_and(|high| high > 700.));
    put_away(&mut window);
    assert!(high(&mut window).is_some_and(|high| high > 700.) && drawn("use-instance", &mut window));
    page.update(cx, |page, _, cx| {
        let project = page.project_mut().unwrap();
        project.open.push(project::Open { path: "app.py".into(), editor: None, is_agents: false, is_persons: true });
        project.shown = Some("app.py".into());
        assert!(page.shown_tab(&page.view.clone().unwrap()) == Tab::File, "the one thing there is shown");
        cx.notify();
    })
    .unwrap();
    window.run_until_parked();
    assert_eq!(high(&mut window), None, "put away under the file");
}

/// A page too low for the terminal shows its bar alone, though nobody put it away.
#[gpui::test]
fn on_a_page_too_low_for_the_terminal_it_is_told_too_and_no_button_does_nothing(cx: &mut TestAppContext) {
    let folder = Folder::new("notice-low");
    let (_, mut window) = page(&folder, Stands::Stopped(None), 290., cx);
    assert!(drawn("use-instance", &mut window));
    assert!(!drawn("low-runs", &mut window) && !drawn("low-terminal", &mut window));
}

#[gpui::test]
fn what_is_pressed_in_the_bar_of_a_terminal_put_away_brings_it_back(cx: &mut TestAppContext) {
    let folder = Folder::new("bar");
    let (page, mut window) = page(&folder, Stands::Stopped(None), 900., cx);
    for (name, is_runs) in [("low-runs", true), ("low-terminal", false)] {
        put_away(&mut window);
        assert!(folder.kept().pane("chat-terminal").is_folded);
        let at = window.debug_bounds(name).expect("the bar is there").center();
        window.simulate_click(at, Modifiers::default());
        window.run_until_parked();
        assert!(!folder.kept().pane("chat-terminal").is_folded, "{name}");
        assert!(!window.update(|_, cx| cx.global::<CurrentArranged>().0.pane("chat-terminal").is_folded));
        assert_eq!(page.update(cx, |page, _, _| page.shows_runs).unwrap(), is_runs);
    }
}

/// Two panes say it at once in a browser, the preview and the terminal: a press on either starts it only while no
/// two that can be drawn together have one name. (The terminal says it in its pane or, put away, in its bar.)
#[test]
fn each_pane_that_tells_of_it_has_a_button_with_a_name_of_its_own() {
    let mut names: Vec<&str> = include_str!("side.rs").split("self.not_running(\"").skip(1).filter_map(|rest| rest.split('"').next()).collect();
    names.sort_unstable();
    assert_eq!(names, ["use-instance", "use-instance", "use-instance-files", "use-instance-preview"]);
}
