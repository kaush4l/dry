//! Tests of the chat's page with more than one agent: what it keeps of each while another
//! is shown. The page is made without being drawn, on agents of its own.

use gpui::{Entity, TestAppContext, VisualTestContext};

use super::*;

fn page(cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
    cx.executor().allow_parking();
    let files = chat::over_shipped(Arc::new(engine::Sqlite::in_memory().unwrap()));
    for name in ["ada", "bob"] {
        chat::agents::make(&files, name, "An agent of a test.", "Answer.").unwrap();
    }
    cx.update(|cx| {
        gpui_component::init(cx);
        cx.set_global(CurrentLook(crate::state::load(&crate::store::Database::in_memory(), &[]).look));
        cx.set_global(ChatWith("ada".into()));
    });
    let window = cx.add_empty_window();
    let page = window.update(|window, cx| cx.new(|cx| Page::new(files, window, cx)));
    (page, window)
}

fn folder(path: &str) -> chat::Folder {
    chat::Folder { path: path.into(), entries: Vec::new(), runs: Vec::new() }
}

/// A file open in the editor of the agent shown, with a letter typed in it.
fn typed_in(page: &Entity<Page>, path: &str, window: &mut VisualTestContext) {
    page.update_in(window, |page, window, cx| {
        let project = page.project_mut().unwrap();
        project.open.push(project::Open { path: path.into(), editor: None, is_agents: false, is_persons: true });
        project.shown = Some(path.into());
        page.edit(path, "one", window, cx);
        let state = page.project().unwrap().file(path).unwrap().editor.as_ref().unwrap().state.clone();
        state.update(cx, |state, cx| state.insert("x", window, cx));
    });
    window.run_until_parked();
    assert!(page.read_with(window, |page, _| page.has_unsaved()));
}

#[gpui::test]
fn an_agents_new_folder_is_the_one_shown_and_what_was_typed_comes_along(cx: &mut TestAppContext) {
    let (page, window) = page(cx);
    page.update(window, |page, _| page.see_folder(Some(&folder("dev/ada"))));
    typed_in(&page, "app.py", window);
    page.update(window, |page, _| {
        let project = page.project_mut().unwrap();
        project.open.push(project::Open { path: "read.md".into(), editor: None, is_agents: true, is_persons: false });
        (project.terminal, project.listening) = (Some("shell-1@ada".into()), vec![8000]);
        page.see_folder(Some(&folder("dev/other")));
        let project = page.project().unwrap();
        assert_eq!(project.folder, "/home/user/dev/other");
        assert_eq!(project.open.iter().map(|open| open.path.as_str()).collect::<Vec<_>>(), ["app.py"]);
        assert_eq!((project.shown.as_deref(), &project.terminal, &project.listening), (Some("app.py"), &None, &vec![8000]));
    });
}

#[gpui::test]
fn a_deleted_agents_project_goes_and_one_without_files_keeps_what_is_not_saved(cx: &mut TestAppContext) {
    let (page, window) = page(cx);
    page.update(window, |page, _| page.see_folder(Some(&folder("dev/ada"))));
    typed_in(&page, "app.py", window);
    // Its Files tool was turned off.
    page.update(window, |page, _| page.see_folder(None));
    assert!(page.read_with(window, |page, _| page.has_unsaved()), "what was typed is still there to be saved");
    page.update_in(window, |page, window, cx| {
        chat::agents::delete(&page.files, "ada").unwrap();
        page.read_again(window, cx);
        assert!(page.open != "ada" && !page.has_unsaved(), "nothing nobody can see keeps the page from being left");
    });
}

#[gpui::test]
fn a_request_that_ends_while_another_agent_is_shown_leaves_its_own_files_to_be_read_again(cx: &mut TestAppContext) {
    let (page, window) = page(cx);
    page.update_in(window, |page, _, cx| {
        page.see_folder(Some(&folder("dev/ada")));
        page.running = Some(Running { agent: "ada".into(), stop: Stop::default(), number: 1, said: String::new(), kept_before: 0 });
        page.open = "bob".into();
        page.see_folder(Some(&folder("dev/bob")));
        page.ended(Sent { reply: Err(Error::Model("no model".into())), steps: Vec::new() }, cx);
        let stale: Vec<(&str, bool)> = page.projects.iter().map(|(agent, project)| (agent.as_str(), project.is_stale)).collect();
        assert_eq!(stale, [("ada", true), ("bob", false)]);
    });
}

#[gpui::test]
fn getting_ready_is_said_of_the_agent_whose_machine_starts_and_no_other(cx: &mut TestAppContext) {
    let (page, window) = page(cx);
    page.update_in(window, |page, _, _| {
        page.waking = Some("ada".into());
        assert!(page.is_waking_here());
        page.open = "bob".into();
        assert!(!page.is_waking_here());
    });
}
