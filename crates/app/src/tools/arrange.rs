//! The panes' sizes, for `set_preferences`: what a person drags, an agent
//! says in words. What each pane may be is `ui/panes.md`, and for the
//! frame's columns the shown theme's `layout.md`.

use dry_core::ui::{PANES, Pane, ThemeParts};
use dry_core::{Arranged, Kept, Look, Region};

use super::*;

/// One pane, and how large it is to be.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PaneSize {
    /// The pane's name, e.g. "chat-talk", "chat-files", "chat-terminal",
    /// or "left" or "right" for a column of the frame.
    pane: String,
    /// Its size in px, e.g. "420"; "folded" to put it away, "open" to bring
    /// it back as large as it was; or empty, for the size it ships with.
    size: String,
}

/// Every pane whose edge can be dragged: the frame's columns as the shown
/// theme lays them out, then those inside a page.
fn known(look: &Look) -> Vec<Pane> {
    let layout = ThemeParts::layout(&look.current().name);
    let columns = [Region::Left, Region::Right].map(|region| (region, layout.area(region)));
    columns.into_iter().filter(|(_, area)| area.resizable).map(|(region, area)| crate::panes::of_the_frame(region, area)).chain(PANES.iter().copied()).collect()
}

/// The panes as `sizes` make them. Nothing, when one of them cannot be.
pub fn arranged(mut arranged: Arranged, sizes: &[PaneSize], look: &Look) -> Result<Arranged, String> {
    let known = known(look);
    for PaneSize { pane: name, size } in sizes {
        let pane = known.iter().find(|pane| pane.name == name).ok_or_else(|| format!("{name}: no pane by that name ({})", known.iter().map(|pane| pane.name).collect::<Vec<_>>().join(", ")))?;
        let was = arranged.pane(name);
        let kept = match size.trim() {
            "" => Kept::default(),
            "open" => Kept { is_folded: false, ..was },
            "folded" if pane.folds => Kept { is_folded: true, ..was },
            "folded" => return Err(format!("{name}: it cannot be put away")),
            size => match size.parse::<f32>() {
                Ok(px) if (pane.min..=pane.max).contains(&px) => Kept { size: Some(px), is_folded: false },
                _ => return Err(format!("{name}: {size}: a size from {} to {} px, folded, open, or nothing", pane.min, pane.max)),
            },
        };
        arranged.keep_pane(name, kept);
    }
    Ok(arranged)
}

/// Every pane, how large it is to be and what it may be, in one line.
pub fn said(arranged: &Arranged, look: &Look) -> String {
    let one = |pane: &Pane| {
        let kept = arranged.pane(pane.name);
        let size = match kept.size {
            Some(size) => format!("{size} px"),
            None if pane.is_share => format!("{}% of its room", pane.size),
            None => format!("{} px", pane.size),
        };
        format!("{} {size}{} ({} to {})", pane.name, if kept.is_folded { ", folded" } else { "" }, pane.min, pane.max)
    };
    format!("the panes: {}", known(look).iter().map(one).collect::<Vec<_>>().join("; "))
}

// They use the disk or the OS, so they run on the desktop only.
#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use serde_json::json;

    use super::super::call;
    use super::*;
    use crate::state;
    use crate::store::Database;

    #[test]
    fn an_agent_sizes_folds_and_gives_back_a_pane_and_reads_them_all() {
        let store = Database::in_memory();
        let does = |panes: Value| call(&store, "set_preferences", json!({ "panes": panes }));
        let kept = || state::read_or_new::<Arranged>(&store, state::ARRANGED);

        let said = does(json!([{ "pane": "chat-talk", "size": "520" }, { "pane": "left", "size": "300" }, { "pane": "chat-terminal", "size": "folded" }])).unwrap();
        assert!(said.contains("chat-talk 520 px (320 to 1400)") && said.contains("chat-terminal 30% of its room, folded"), "{said}");
        assert_eq!(kept().pane("left").size, Some(300.));
        // Nothing asked: they are only told, and nothing is kept.
        let before = kept();
        assert_eq!(does(json!([])).unwrap(), said);
        assert_eq!(kept(), before);

        does(json!([{ "pane": "chat-terminal", "size": "open" }, { "pane": "chat-talk", "size": "" }])).unwrap();
        assert_eq!(kept().panes.keys().collect::<Vec<_>>(), ["left"]);
        // The person's sizes are of no theme, and picking one writes nothing of them.
        call(&store, "set_preferences", json!({ "theme": "Terminal" })).unwrap();
        assert_eq!(kept().pane("left").size, Some(300.));
    }

    #[test]
    fn a_size_a_pane_cannot_have_changes_nothing() {
        let store = Database::in_memory();
        let refused = |pane: &str, size: &str| call(&store, "set_preferences", json!({ "pet": "none", "panes": [{ "pane": "chat-files", "size": "200" }, { "pane": pane, "size": size }] })).unwrap_err();
        assert_eq!(refused("chat-files", "9000"), "chat-files: 9000: a size from 140 to 560 px, folded, open, or nothing");
        assert_eq!(refused("chat-talk", "folded"), "chat-talk: it cannot be put away");
        assert!(refused("talk", "200").starts_with("talk: no pane by that name (left, right, chat-talk,"));
        assert_eq!(state::read_or_new::<Arranged>(&store, state::ARRANGED), Arranged::default());
        assert_eq!(state::read_or_new::<Preferences>(&store, state::PREFERENCES).view.pet, None);
    }
}
