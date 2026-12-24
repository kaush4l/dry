//! icons.rs: which picture stands for what (`ui/icons.md` says which picture each is): a page in the page list, and the thing a tile names. The
//! one place that says so, so a page has the same picture wherever it is named.

use dry_core::ui::{Icon, icon};

/// The page's picture, by the page's name. A page a person saved has a sheet of paper.
pub fn of_page(name: &str) -> Icon {
    match name {
        "dashboard" => icon::PAGE_DASHBOARD,
        "chat" => icon::PAGE_CHAT,
        "super-agent" => icon::PAGE_SUPER_AGENT,
        "agents" => icon::PAGE_AGENTS,
        "server" => icon::PAGE_SERVER,
        "home" | "instance" => icon::PAGE_RUNS,
        "workspace" => icon::PAGE_WORKSPACE,
        "settings" => icon::PAGE_SETTINGS,
        "settings/keys" => icon::PAGE_KEYS,
        "models" => icon::PAGE_MODELS,
        "settings/every-part" => icon::PAGE_PARTS,
        "settings/pairing" => icon::PAGE_PAIRING,
        "settings/permissions" => icon::PAGE_PERMISSIONS,
        "settings/state" => icon::PAGE_STATE,
        _ => icon::PAGE_OWN,
    }
}

/// The picture of the thing a tile names, by its id and by what a press on it opens (`Place::written`).
pub fn of_tile(id: &str, to: &str) -> Icon {
    match (id, to.split_once(':')) {
        ("theme", _) => icon::A_THEME,
        ("font", _) => icon::A_FONT,
        ("pet", _) => icon::A_PET,
        ("server", _) => icon::PAGE_SERVER,
        (_, Some(("run", _))) => icon::PAGE_RUNS,
        (_, Some(("session", _))) => icon::A_TERMINAL,
        (_, Some(("engine", _))) => icon::PAGE_AGENTS,
        (_, Some(("page", page))) => of_page(page),
        _ => icon::PAGE_OWN,
    }
}
