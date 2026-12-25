//! The preferences: which theme, which variation and which font the app
//! shows, on top of the defaults (the default theme, in the first
//! variation, in the built-in font), and the person's own values on top of
//! the theme's. So a value is read through three layers, the last one that
//! sets it winning:
//!
//! ```text
//!   built in  ->  the picked theme  ->  the person's own (here)
//! ```
//!
//! The preferences name only what differs; whatever they leave out stays
//! as the layer below has it.
//!
//! Preferences are a plain struct: serde maps a kept tree onto it and back,
//! so its fields are the file's keys (`## look`, `- font: Amarante`).
//!
//! Preferences hold names, as written. Whether a name is a theme, a
//! variation or a font the app has is checked in one place,
//! `Look::with_preferences`, both when the app reads them and when a tool
//! changes them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::document::read_struct;
use crate::models::ModelPicks;
use crate::pet::{DEFAULT_PET, Reactions};
use crate::voice::VoicePicks;
use crate::{DEFAULT_FONT, DEFAULT_NAME, Document, LowPower, VARIATIONS};

/// What the preferences set.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Preferences {
    /// What the app shows: the section `view`.
    #[serde(default)]
    pub view: View,
    /// What the app looks like: the section `look`.
    #[serde(default)]
    pub look: Picks,
    /// How the app hears and speaks: the section `voice`.
    #[serde(default, skip_serializing_if = "VoicePicks::is_empty")]
    pub voice: VoicePicks,
    /// Who does the work for each role, by the name of a model: the section
    /// `models` (`- speak: kokoro`).
    #[serde(default, skip_serializing_if = "ModelPicks::is_empty")]
    pub models: ModelPicks,
    /// What the person set of a model, each kept for the next time it is
    /// picked: the section `parameters` (`- kokoro_speed: 1.25`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parameters: BTreeMap<String, String>,
    /// The person's own values, on top of whichever theme is picked: a
    /// token's name and its value, in the light variations (the section
    /// `light`) and in the dark ones (`dark`). A theme's own variation
    /// takes those of the one it starts from.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub light: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dark: BTreeMap<String, String>,
    /// The tools of the app an agent may call more or less freely than as
    /// shipped, each with the person's word for it: the section `marks`.
    /// What the words mean is the app's (`tools/may.rs`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub marks: BTreeMap<String, String>,
    /// What the source held that is not a preference, one line each.
    #[serde(skip)]
    pub notes: Vec<String>,
}

impl Preferences {
    /// The person's own values in a base variation, by its place in
    /// `VARIATIONS`.
    pub fn own(&self, base: usize) -> &BTreeMap<String, String> {
        [&self.light, &self.dark][base]
    }

    pub fn own_mut(&mut self, base: usize) -> &mut BTreeMap<String, String> {
        [&mut self.light, &mut self.dark].into_iter().nth(base).expect("light or dark")
    }
}

/// The look's picks, by name. `None`: left as built in.
/// What the app shows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct View {
    /// The page: one of the app's pages' names, e.g. "gallery".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// The page the app opens on at every start; left out, the dashboard.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opens: Option<String>,
    /// The pet: one the app ships, one saved, or "none".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pet: Option<String>,
    /// What the pet reacts to: "all", "few" or "none".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reactions: Option<String>,
    /// When what moves is drawn less often: "system", "on" or "off".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saving: Option<String>,
    /// The instance the instance page shows: its id, e.g. "helper-1".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance: Option<String>,
    /// The session the server page shows: its id, e.g. "shell-1".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The engine the home page shows: its name, e.g. "helper". Home is
    /// one engine's page, and this says which; left out, the one started
    /// when none is named.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    /// The side a part of a task was open on last: "short" or "details".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Picks {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// The language of the app's own words, by its name or code: "Español", "es".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

impl Document for Preferences {
    fn from_tree(tree: Value) -> Preferences {
        let (mut preferences, notes): (Preferences, _) = read_struct(tree);
        preferences.notes = notes;
        preferences
    }

    fn to_tree(&self) -> Value {
        serde_json::to_value(self).expect("names are text, so preferences are always a tree")
    }

    /// The built-in picks: a file shows each one it leaves unset.
    fn defaults(&self) -> Value {
        json!({ "view": { "page": crate::ui::PINNED[0], "opens": crate::ui::PINNED[0], "pet": DEFAULT_PET, "reactions": Reactions::default().name(), "saving": LowPower::default().name() }, "look": { "theme": DEFAULT_NAME, "variation": VARIATIONS[0], "font": DEFAULT_FONT, "language": crate::ui::LANGUAGES[0].name } })
    }

    fn notes(&mut self) -> &mut Vec<String> {
        &mut self.notes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_sets_only_what_it_names() {
        let preferences = Preferences::from_file("preferences.toml", "[look]\nvariation = \"dark\"\n").unwrap();
        let dark = Picks { variation: Some("dark".to_string()), ..Picks::default() };
        assert_eq!(preferences, Preferences { look: dark, ..Preferences::default() });
        // The same preferences in Markdown.
        assert_eq!(Preferences::from_file("preferences.md", "## look\n- variation: dark\n").unwrap(), preferences);
    }

    #[test]
    fn the_file_notes_what_is_not_a_preference() {
        let preferences = Preferences::from_file(
            "preferences.toml",
            "name = \"Mine\"\n[look]\ntheme = \"Terminal\"\nsize = \"big\"\n[window]\nsize = \"big\"\n",
        )
        .unwrap();
        assert_eq!(preferences.look.theme.as_deref(), Some("Terminal"));
        assert_eq!(preferences.notes, ["name: not used", "[look] size: not used", "[window]: not used"]);
    }

    #[test]
    fn written_preferences_read_back_the_same_in_both_formats() {
        let look = Picks { theme: Some("Terminal".to_string()), font: Some("Menlo".to_string()), ..Picks::default() };
        let preferences = Preferences { look, ..Preferences::default() };
        for file_name in crate::format::file_names("preferences") {
            let text = preferences.to_file(&file_name).unwrap();
            assert_eq!(Preferences::from_file(&file_name, &text).unwrap(), preferences, "{file_name}");
        }
        // What it leaves built in is shown as a comment.
        let toml = preferences.to_file("preferences.toml").unwrap();
        assert!(toml.contains("\n[look]\ntheme = \"Terminal\"\n# variation = \"light\"\nfont = \"Menlo\"\n"), "{toml}");
    }

    #[test]
    fn the_persons_own_values_are_kept_by_variation() {
        let preferences = Preferences::from_file("preferences.md", "## dark\n- color-accent: #112233\n").unwrap();
        assert_eq!(preferences.own(1).get("color-accent").map(String::as_str), Some("#112233"));
        assert!(preferences.own(0).is_empty());
        assert!(preferences.notes.is_empty(), "{:?}", preferences.notes);
        let text = preferences.to_file("preferences.md").unwrap();
        assert_eq!(Preferences::from_file("preferences.md", &text).unwrap(), preferences);
        assert!(!text.contains("## light"), "a variation with none of its own is not written: {text}");
    }

    #[test]
    fn the_marks_are_kept_by_tool_and_left_out_while_there_are_none() {
        let preferences = Preferences::from_file("preferences.md", "## marks\n- save_theme: freely\n").unwrap();
        assert_eq!(preferences.marks.get("save_theme").map(String::as_str), Some("freely"));
        assert!(preferences.notes.is_empty(), "{:?}", preferences.notes);
        let text = preferences.to_file("preferences.md").unwrap();
        assert_eq!(Preferences::from_file("preferences.md", &text).unwrap(), preferences);
        assert!(!Preferences::default().to_file("preferences.md").unwrap().contains("marks"));
    }

    #[test]
    fn the_view_keeps_the_open_instance() {
        let preferences = Preferences::from_file("preferences.md", "## view\n- page: instance\n- instance: helper-1\n").unwrap();
        assert_eq!(preferences.view.instance.as_deref(), Some("helper-1"));
        assert!(preferences.notes.is_empty(), "{:?}", preferences.notes);
        // Written back, it reads the same; left unset, it is not written.
        let text = preferences.to_file("preferences.md").unwrap();
        assert_eq!(Preferences::from_file("preferences.md", &text).unwrap(), preferences);
        let none = Preferences::default().to_file("preferences.toml").unwrap();
        assert!(!none.contains("instance"), "{none}");
    }

    #[test]
    fn the_view_keeps_the_engine_home_shows() {
        let preferences = Preferences::from_file("preferences.md", "## view\n- engine: builder\n").unwrap();
        assert_eq!(preferences.view.engine.as_deref(), Some("builder"));
        assert!(preferences.notes.is_empty(), "{:?}", preferences.notes);
        // Written back, it reads the same; left unset, it is not written.
        let text = preferences.to_file("preferences.md").unwrap();
        assert_eq!(Preferences::from_file("preferences.md", &text).unwrap(), preferences);
        let none = Preferences::default().to_file("preferences.toml").unwrap();
        assert!(!none.contains("engine"), "{none}");
    }

    #[test]
    fn the_view_keeps_the_side_that_was_open_last() {
        let preferences = Preferences::from_file("preferences.md", "## view\n- side: details\n").unwrap();
        assert_eq!((preferences.view.side.as_deref(), preferences.notes.is_empty()), (Some("details"), true));
        let text = preferences.to_file("preferences.md").unwrap();
        assert_eq!(Preferences::from_file("preferences.md", &text).unwrap(), preferences);
        assert!(!Preferences::default().to_file("preferences.toml").unwrap().contains("side"));
    }

    #[test]
    fn the_view_keeps_the_open_session() {
        let preferences = Preferences::from_file("preferences.md", "## view\n- page: server\n- session: shell-1\n").unwrap();
        assert_eq!(preferences.view.session.as_deref(), Some("shell-1"));
        assert!(preferences.notes.is_empty(), "{:?}", preferences.notes);
        // Beside the open instance: each page keeps its own.
        assert_eq!(preferences.view.instance, None);
        // Written back, it reads the same; left unset, it is not written.
        let text = preferences.to_file("preferences.md").unwrap();
        assert_eq!(Preferences::from_file("preferences.md", &text).unwrap(), preferences);
        let none = Preferences::default().to_file("preferences.toml").unwrap();
        assert!(!none.contains("session"), "{none}");
    }
}
