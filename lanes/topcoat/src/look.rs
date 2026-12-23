//! The look of every page: the theme, its variation and the pet, as dry's Mac app has them.
//!
//! The themes and pets are dry's own (`dry_core`, which has them compiled in), so this program
//! shows exactly what the Mac app ships. The pick is kept in `state/preferences.md`; changing it
//! changes every open page at once (`Kernel::set_look` tells them, `pages::look_events` carries it).
//!
//!   state/preferences.md ──read──► Look ──css()──► /theme.css: the theme's tokens as CSS variables
//!                                       └────────► the page's pet (page.js, with dry_core in wasm)

use std::path::Path;
use std::sync::OnceLock;

use dry_core::pet::{DEFAULT_PET, NO_PET, SHIPPED_PETS};
use dry_core::{Setting, Theme, shipped_pictures};

/// The pick of every page.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    /// A shipped theme, by the name its file gives it.
    pub theme: String,
    /// "system" (light or dark, as the device is), or one of the theme's variations.
    pub variation: String,
    /// A shipped pet, or "none".
    pub pet: String,
}

pub const SYSTEM: &str = "system";
const FILE: &str = "preferences.md";

impl Default for Look {
    fn default() -> Look {
        Look { theme: Theme::default_theme().name, variation: SYSTEM.into(), pet: DEFAULT_PET.into() }
    }
}

impl Look {
    /// What `folder/preferences.md` says; the default for anything it does not say or gets wrong.
    pub fn read(folder: &Path) -> Look {
        let mut look = Look::default();
        let Ok(text) = std::fs::read_to_string(folder.join(FILE)) else { return look };
        for line in text.lines() {
            let Some((key, value)) = line.strip_prefix("- ").and_then(|l| l.split_once(": ")) else { continue };
            let value = value.trim().to_string();
            match key {
                "theme" => look.theme = value,
                "variation" => look.variation = value,
                "pet" => look.pet = value,
                _ => {}
            }
        }
        look.checked()
    }

    pub fn write(&self, folder: &Path) -> Result<(), String> {
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        let text = format!(
            "The look of every page.\n\n## look\n- theme: {}\n- variation: {}\n- pet: {}\n",
            self.theme, self.variation, self.pet
        );
        let path = folder.join(FILE);
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The same look with anything unknown put back to its default.
    pub fn checked(mut self) -> Look {
        let default = Look::default();
        let Some(theme) = theme(&self.theme) else { return default };
        if self.variation != SYSTEM && theme.variation(&self.variation).is_err() {
            self.variation = SYSTEM.into();
        }
        if self.pet != NO_PET && !pets().contains(&self.pet.as_str()) {
            self.pet = default.pet;
        }
        self
    }

    /// The theme's tokens as CSS variables. "system": light, and dark when the device is.
    pub fn css(&self) -> String {
        let theme = theme(&self.theme).expect("a checked look");
        let at = themes().iter().position(|t| t.name == theme.name).unwrap_or(0);
        let block = |variation: usize| {
            let mut out = String::new();
            for row in theme.read_tokens() {
                let value = match row.values[variation].setting {
                    Setting::Colour(rgba) => rgba.to_text(),
                    Setting::Size(n) if row.about.contains("(px)") => format!("{n}px"),
                    Setting::Size(n) => n.to_string(),
                    Setting::Picture(Some(name)) => match picture_file(&theme.name, name.as_str()) {
                        Some(file) => format!("url(\"/themes/{at}/{file}\")"),
                        None => "none".into(),
                    },
                    Setting::Picture(None) => "none".into(),
                };
                out.push_str(&format!("  --{}: {value};\n", row.name));
            }
            let scheme = if theme.base(variation) == 1 { "dark" } else { "light" };
            format!("{out}  color-scheme: {scheme};\n")
        };
        if self.variation == SYSTEM {
            format!(":root {{\n{}}}\n@media (prefers-color-scheme: dark) {{\n:root {{\n{}}}\n}}\n", block(0), block(1))
        } else {
            format!(":root {{\n{}}}\n", block(theme.variation(&self.variation).unwrap_or(0)))
        }
    }
}

/// Every theme dry ships: the default first.
pub fn themes() -> &'static [Theme] {
    static THEMES: OnceLock<Vec<Theme>> = OnceLock::new();
    THEMES.get_or_init(Theme::built_in)
}

pub fn theme(name: &str) -> Option<&'static Theme> {
    themes().iter().find(|t| t.name == name)
}

/// Every pet dry ships, by name.
pub fn pets() -> Vec<&'static str> {
    SHIPPED_PETS.iter().map(|(name, _)| *name).collect()
}

/// The file in theme `theme`'s folder whose name, less its extension, is `name`.
fn picture_file(theme: &str, name: &str) -> Option<&'static str> {
    shipped_pictures(theme).iter().map(|(file, _)| *file).find(|file| file.rsplit_once('.').is_some_and(|(stem, _)| stem == name))
}

/// A picture of the theme at `at` in `themes()`, by its file name: its bytes and type.
pub fn picture(at: usize, file: &str) -> Option<(&'static [u8], &'static str)> {
    let theme = themes().get(at)?;
    let (_, bytes) = shipped_pictures(&theme.name).iter().find(|(name, _)| *name == file)?;
    let kind = match file.rsplit_once('.').map(|(_, ext)| ext) {
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        _ => "image/jpeg",
    };
    Some((bytes, kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shipped_theme_and_pet_is_offered() {
        assert!(themes().len() >= 8, "dry ships eight themes and the default");
        assert!(pets().contains(&"cat") && pets().contains(&"journey"));
    }

    #[test]
    fn a_pick_is_kept_and_a_wrong_one_falls_back() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(Look::read(folder.path()), Look::default());
        let cat = Look { theme: "Cat".into(), variation: "dark".into(), pet: "journey".into() };
        cat.write(folder.path()).unwrap();
        assert_eq!(Look::read(folder.path()), cat);
        let wrong = Look { theme: "Cat".into(), variation: "plaid".into(), pet: "dragon".into() }.checked();
        assert_eq!((wrong.variation.as_str(), wrong.pet.as_str()), (SYSTEM, DEFAULT_PET));
    }

    #[test]
    fn the_css_names_every_token_and_the_themes_picture() {
        let css = Look { theme: "Cat".into(), variation: "dark".into(), pet: "cat".into() }.css();
        assert!(css.contains("--color-background-body: #1B1512;"));
        assert!(css.contains("--picture-background: url(\"/themes/"));
        assert!(css.contains("pebbles-dark.jpg"));
        assert!(css.contains("--radius-md: "), "sizes too, in px");
        let system = Look::default().css();
        assert!(system.contains("@media (prefers-color-scheme: dark)"));
    }
}
