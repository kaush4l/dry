//! The pinned pages, the page the app opens on, and the order of the page
//! list: the three things every person finds in the same place, whatever
//! else of the UI they or a model changed.
//!
//! The list of pinned pages is the core's (`dry_core::ui::PINNED`:
//! dashboard, home, settings), one place for the build and the app. Here is
//! what follows from it:
//!
//! | rule | where |
//! |---|---|
//! | the app opens on the dashboard at every start, unless `--page` or the address asks for another | `forget_remembered`, called at the start (`main`, `web::start`) |
//! | the list shows the dashboard first, home second, settings last | `in_order` |
//! | a pinned page is never taken away, and a change that breaks it is never kept | `stays`, asked by `save_ui` and `confirm_ui` (tools.rs) |
//! | a pinned page's own content is put back as shipped | `reset`, the tool `reset_page` |
//!
//! The page shown is still a preference, kept as a press leaves it, so a
//! press, a key, a tool and a model all open a page the same way
//! (`set_preferences`). Only the start differs: it forgets the page kept by
//! the last run, and with none kept the dashboard is the one shown
//! (`OPENING`). So the page a person left open yesterday does not open
//! today; what the workspace held does, when they go there, since that is
//! kept by the workspace and not by the page list.

use std::sync::Arc;

use dry_core::Preferences;
use dry_core::ui::{PINNED, Source, Ui};

use crate::state;
use crate::store::Store;

/// The page the app opens on, and the one shown while the preferences pick
/// none: the dashboard, the first of the pinned pages.
pub const OPENING: &str = PINNED[0];

/// The engine's page, where the work with it is done: the second.
pub const HOME: &str = PINNED[1];

/// The page that closes the list: the last.
pub const SETTINGS: &str = PINNED[2];

/// Whether the page named `name` is pinned.
pub fn pinned(name: &str) -> bool {
    PINNED.contains(&name)
}

/// Where a page stands among the others, by the first step of its way: the
/// pinned pages that lead the list in their order, then every other page,
/// then the one that closes it. A page under another stands with it
/// (`settings/keys` with `settings`).
fn rank(name: &str) -> usize {
    let top = name.split('/').next().unwrap_or(name);
    match PINNED.iter().position(|pinned| *pinned == top) {
        Some(at) if at + 1 < PINNED.len() => at,
        Some(_) => PINNED.len(),
        None => PINNED.len() - 1,
    }
}

/// The places a person goes to most, in the order the list has them, before the others the app ships.
const PLACES: [&str; 2] = ["chat", "agents"];

/// Every page a person is shown the way to (`frame::listed`), in the page
/// list's order: the dashboard, home, the other pages the app ships, those
/// saved while it runs, then settings; each page before the ones under it.
pub fn in_order(ui: &Ui) -> Vec<&Arc<Source>> {
    let ships = Ui::shipped().pages().len();
    let mut listed: Vec<(usize, &Arc<Source>)> = ui.pages().iter().enumerate().filter(|(_, page)| crate::frame::listed(&page.name)).collect();
    // By each step of the way, so what is under a page follows it.
    listed.sort_by_key(|(at, page)| (rank(&page.name), *at >= ships, place(&page.name), page.name.split('/').map(str::to_string).collect::<Vec<String>>()));
    listed.into_iter().map(|(_, page)| page).collect()
}

/// Where a page stands among `PLACES`; after them all when it is not one.
fn place(name: &str) -> usize {
    PLACES.iter().position(|place| *place == name).unwrap_or(PLACES.len())
}

/// The page shown: the one asked for at the start (`--page`, the address)
/// until a page is picked; else the one the preferences pick; else the
/// dashboard. The start forgets what the last run picked
/// (`forget_remembered`), so with no page asked for it is the dashboard.
pub fn shown(ui: &Ui, asked: Option<Arc<Source>>, picked: Option<Arc<Source>>) -> Arc<Source> {
    // The page asked for as it is now: it may have been changed since.
    let asked = asked.map(|page| ui.page(&page.name).cloned().unwrap_or(page));
    let opening = || ui.page(OPENING).expect("the build makes sure every pinned page is a page").clone();
    asked.or(picked).unwrap_or_else(opening)
}

/// Forget the page the last run left open, so this start opens on the
/// dashboard. Called once at the start, when no page was asked for; never
/// by `dry --check`, which keeps nothing. Says whether a page was
/// forgotten. Preferences this app cannot read whole are left as they are,
/// and the reason is given back: the page they pick then still opens.
pub fn forget_remembered(store: &dyn Store) -> Result<bool, String> {
    let Some((preferences, format)) = state::read::<Preferences>(store, state::PREFERENCES) else { return Ok(false) };
    let mut preferences = state::changeable(preferences)?;
    if preferences.view.page.take().is_none() {
        return Ok(false);
    }
    state::write(store, state::PREFERENCES, format.as_deref(), &preferences)?;
    Ok(true)
}

/// Why the pinned page `name` cannot be taken away, in the words a tool
/// answers with.
pub fn stays(name: &str) -> String {
    format!("{name}: a pinned page ({}), so it is never taken away or renamed, and stays in the page list. What it shows can be changed; reset_page puts it back as shipped.", PINNED.join(", "))
}

/// The text of the pinned page `name` as the app ships it.
pub fn shipped(name: &str) -> Option<&'static str> {
    pinned(name).then(|| dry_core::ui::shipped_text("pages", name)).flatten()
}

/// Put the pinned page `page` back as the app ships it: the person's own
/// content for it is forgotten, and so is a change to it that waited. Says
/// what was done; refused for a page that is not pinned, since only those
/// have a shipped one under their own.
pub fn reset(store: &dyn Store, page: &str) -> Result<String, String> {
    if !pinned(page) {
        return Err(format!("{page}: not a pinned page ({}). Only those have a shipped page to go back to; one you saved is changed or taken away with save_ui.", PINNED.join(", ")));
    }
    let (own, pending) = (state::ui_file("pages", page), state::pending_file("pages", page));
    let had = state::read_text(store, &own)?.is_some() || state::read_text(store, &pending)?.is_some();
    store.remove_bytes(&own)?;
    store.remove_bytes(&pending)?;
    Ok(if had { format!("{page}: as shipped again") } else { format!("{page}: already as shipped") })
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::store::Database;
    use dry_core::ui::File;

    fn names(ui: &Ui) -> Vec<&str> {
        in_order(ui).into_iter().map(|page| &*page.name).collect()
    }

    /// The list of pinned pages, in one place: the dashboard, which the
    /// app opens on, home and settings; each is a page the app ships.
    #[test]
    fn the_pinned_pages_are_the_dashboard_home_and_settings() {
        assert_eq!(PINNED, ["dashboard", "home", "settings"]);
        assert_eq!((OPENING, HOME, SETTINGS), ("dashboard", "home", "settings"));
        for page in PINNED {
            assert!(Ui::shipped().page(page).is_ok(), "{page}");
            assert!(shipped(page).is_some_and(|text| text.contains("## content")), "{page}");
        }
        assert!(pinned("home") && !pinned("sessions") && !pinned("settings/keys"));
        assert_eq!(shipped("sessions"), None);
    }

    /// The page list's order: the dashboard, home, the others as they
    /// were, settings last with the pages under it; the gallery not at all.
    #[test]
    fn the_page_list_is_the_dashboard_home_the_others_and_settings_last() {
        assert_eq!(names(Ui::shipped()), ["dashboard", "home", "chat", "agents", "instance", "server", "workspace", "settings", "settings/keys", "settings/models", "settings/pairing", "settings/state"]);
    }

    /// A page saved while the app runs goes before settings, after the
    /// pages that ship; a person's own content for a pinned page leaves it
    /// where it was.
    #[test]
    fn a_saved_page_goes_before_settings_and_a_pinned_page_keeps_its_place() {
        let file = |name: &str| File { folder: "pages".to_string(), name: name.to_string(), text: "## content\n- label: Mine\n".to_string() };
        let (ui, problems) = Ui::with(&[file("aaa"), file("notes"), file("dashboard"), file("settings")]);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(names(&ui), ["dashboard", "home", "chat", "agents", "instance", "server", "workspace", "aaa", "notes", "settings", "settings/keys", "settings/models", "settings/pairing", "settings/state"]);
    }

    /// The page the app opens on, by what it is started with. No page
    /// asked for: the dashboard, whichever page the last run left open,
    /// since the start forgets that. A page asked for (`--page`, or the
    /// address in a browser): that page, and what was left open stays
    /// kept. Once a page is picked while it runs, that one.
    #[test]
    fn the_app_opens_on_the_dashboard_unless_a_page_is_asked_for() {
        let store = Database::in_memory();
        let opens = |asked: Option<&str>| {
            let loaded = state::load(&store, &[]);
            let asked = asked.map(|name| loaded.ui.page(name).unwrap().clone());
            shown(&loaded.ui, asked, loaded.shown).name.to_string()
        };
        // Nothing kept, and no address.
        assert_eq!(opens(None), "dashboard");
        // An address, or `--page`.
        assert_eq!(opens(Some("server")), "server");
        assert_eq!(opens(Some("gallery")), "gallery");
        // A page left open by the last run: the start forgets it.
        crate::tools::call(&store, "set_preferences", serde_json::json!({ "page": "settings" })).unwrap();
        assert_eq!(opens(None), "settings", "while it runs, the page picked is the one shown");
        assert_eq!(forget_remembered(&store), Ok(true));
        assert_eq!(opens(None), "dashboard");
        // Started on a page asked for, what was left open is not forgotten
        // (nothing calls `forget_remembered` then), and the asked one shows.
        crate::tools::call(&store, "set_preferences", serde_json::json!({ "page": "settings" })).unwrap();
        assert_eq!(opens(Some("home")), "home");
        // A page that names one the app does not have any more: the dashboard.
        let (ui, _) = Ui::with(&[File { folder: "pages".to_string(), name: "gone".to_string(), text: "## content\n- label: A\n".to_string() }]);
        assert_eq!(&*shown(Ui::shipped(), Some(ui.page("gone").unwrap().clone()), None).name, "gone", "asked for by name, it is shown as it was read");
        assert_eq!(&*shown(Ui::shipped(), None, None).name, "dashboard");
    }

    /// The start forgets the page the last run left open, and nothing
    /// else of the preferences; with none kept it writes nothing.
    #[test]
    fn the_start_forgets_the_page_left_open_and_keeps_the_rest() {
        let store = Database::in_memory();
        assert_eq!(forget_remembered(&store), Ok(false));
        assert!(store.all().is_empty(), "nothing is written when nothing was kept");
        crate::tools::call(&store, "set_preferences", serde_json::json!({ "page": "server", "variation": "dark" })).unwrap();
        assert_eq!(forget_remembered(&store), Ok(true));
        let kept: Preferences = state::read_or_new(&store, state::PREFERENCES);
        assert_eq!((kept.view.page, kept.look.variation.as_deref()), (None, Some("dark")));
        assert_eq!(forget_remembered(&store), Ok(false));
    }
}
