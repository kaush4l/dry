//! The theme artifact: the first tools built in. The app's state holds its themes and the one it
//! shows; these tools read them and pick another. `theme.list()` gives every theme with its
//! variations, `theme.current()` the one shown, `theme.apply(Terminal)` picks a theme,
//! `theme.apply_specific(Terminal, dark)` a theme and its variation.
//!
//! The tools change only `Themes`, a plain object. The app fills it from its state before a
//! request, and shows what was picked once the request is over: so the tools run wherever the
//! engine runs, on a thread of their own or in a browser, and touch no window.

use std::sync::{Arc, Mutex};

use engine::tool::{Artifact, Part, Tool, at_once};

/// The themes the app can show, and the one it shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Themes {
    /// Each theme's name with its variations, e.g. `("Default", ["light", "dark"])`.
    pub themes: Vec<(String, Vec<String>)>,
    /// The theme shown, and its variation.
    pub current: (String, String),
    /// A tool picked `current` in this request: the app is to show it.
    pub picked: bool,
    /// Why no tool may pick one now: the person wants to be asked, or not have it done.
    pub closed: Option<String>,
}

impl Themes {
    /// The themes, with the first theme's first variation shown.
    pub fn of(themes: Vec<(String, Vec<String>)>) -> Self {
        let current = themes.first().map(|(name, variations)| (name.clone(), variations.first().cloned().unwrap_or_default())).unwrap_or_default();
        Themes { themes, current, picked: false, closed: None }
    }

    pub fn current(&self) -> String {
        format!("{}, {}", self.current.0, self.current.1)
    }

    /// One theme a line: `Default: light, dark`. The theme shown is marked with its variation:
    /// `Terminal: light, dark, amber (showing: dark)`.
    pub fn list(&self) -> String {
        self.themes.iter().map(|(name, variations)| {
            let shown = if same(name, &self.current.0) { format!(" (showing: {})", self.current.1) } else { String::new() };
            format!("{name}: {}{shown}", variations.join(", "))
        }).collect::<Vec<_>>().join("\n")
    }

    /// Picks a theme by its name (case aside). Its variation stays when the theme has one by that
    /// name; otherwise the theme's first.
    pub fn apply(&mut self, name: &str) -> Result<String, String> {
        let (theme, variations) = self.theme(name)?;
        let variation = variations.iter().find(|known| **known == self.current.1).or(variations.first()).cloned().unwrap_or_default();
        self.pick(theme, variation)
    }

    /// Picks a theme and one of its variations, both by name (case aside).
    pub fn apply_specific(&mut self, name: &str, variation: &str) -> Result<String, String> {
        let (theme, variations) = self.theme(name)?;
        let variation = variations.iter().find(|known| same(known, variation)).cloned().ok_or_else(|| format!("{}: not a variation {theme} has ({})", variation.trim(), variations.join(", ")))?;
        self.pick(theme, variation)
    }

    fn theme(&self, name: &str) -> Result<(String, Vec<String>), String> {
        let names = || self.themes.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(", ");
        self.themes.iter().find(|(known, _)| same(known, name)).cloned().ok_or_else(|| format!("{}: no theme by that name ({})", name.trim(), names()))
    }

    fn pick(&mut self, theme: String, variation: String) -> Result<String, String> {
        if let Some(why) = &self.closed {
            return Err(why.clone());
        }
        self.current = (theme, variation);
        self.picked = true;
        Ok(format!("showing {}", self.current()))
    }
}

fn same(one: &str, other: &str) -> bool {
    one.trim().eq_ignore_ascii_case(other.trim())
}

type Call = Box<dyn Fn(&mut Themes, &str) -> Result<String, String> + Send + Sync>;

/// The artifact `theme` over the app's themes. Its context line says the theme shown.
pub fn artifact(themes: Arc<Mutex<Themes>>) -> Artifact {
    let tool = |name: &str, description: &str, args: &[&str], call: Call| {
        let themes = themes.clone();
        Part::Tool(Tool {
            name: name.into(),
            description: description.into(),
            args: args.iter().map(|arg| arg.to_string()).collect(),
            call: at_once(move |input: &str| call(&mut *themes.lock().map_err(|_| "the themes could not be read".to_string())?, input)),
        })
    };
    let parts = vec![
        tool("current", "The theme shown, and its variation.", &[], Box::new(|themes, _| Ok(themes.current()))),
        tool("list", "Every theme, each with its variations; the one shown is marked (showing: variation).", &[], Box::new(|themes, _| Ok(themes.list()))),
        tool("apply", "Shows the theme by this name, in the same variation when it has one.", &["name"], Box::new(|themes, name| themes.apply(name))),
        tool(
            "apply_specific",
            "Shows the theme by this name in this variation, e.g. apply_specific(Terminal, dark).",
            &["name", "variation"],
            Box::new(|themes, input| {
                let (name, variation) = input.rsplit_once(',').ok_or_else(|| format!("{input}: write the theme, then its variation: apply_specific(Terminal, dark)"))?;
                themes.apply_specific(name, variation)
            }),
        ),
    ];
    let shown = themes.clone();
    let context = move || shown.lock().map(|themes| themes.current()).unwrap_or_default();
    Artifact { name: "theme".into(), description: "The app's look: its themes, and the one it shows.".into(), parts, context: Some(Arc::new(context)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn while_the_person_keeps_it_to_themself_no_tool_picks_a_theme() {
        let mut themes = Themes { closed: Some("ask them".into()), ..Themes::of(vec![("Default".into(), vec!["light".into()]), ("Terminal".into(), vec!["dark".into()])]) };
        assert_eq!((themes.apply("Terminal"), themes.apply_specific("Terminal", "dark")), (Err("ask them".into()), Err("ask them".into())));
        assert!(!themes.picked && themes.current() == "Default, light");
    }
}
