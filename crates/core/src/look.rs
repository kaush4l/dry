//! The look: every theme the app knows, and which theme, which variation
//! and which font are picked. The one place that answers "what colour (or
//! size, or picture) is this token now?" and "which font draws the text?".

use crate::ui::{LANGUAGES, Language};
use crate::{
    ColourToken, DEFAULT_FONT, FontToken, PictureName, PictureToken, Preferences, Rgba, ScaleToken, Setting, SizeToken, TOKENS, Theme, TokenId, VARIATIONS, WeightToken, id,
};

/// What stands for a font that was not picked: the shown theme's.
pub const BY_THEME: &str = "By the theme";

/// Which layer a value shown comes from: the last one that sets it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Layer {
    /// The app's own default.
    BuiltIn,
    /// The picked theme.
    Theme,
    /// The person's own, in the preferences.
    Own,
}

#[derive(Debug)]
pub struct Look {
    pub themes: Vec<Theme>,
    /// The picked theme's place in `themes`.
    pub theme: usize,
    /// The picked variation's place in the picked theme's `variations`.
    pub variation: usize,
    /// The font the person picked: over the theme's, but for code.
    picked: Option<String>,
    /// The families this machine has.
    fonts: Vec<String>,
    /// The picked language of the app's own words.
    pub language: &'static Language,
    /// The person's own values, on top of any theme: for each token, in
    /// the light variations and in the dark ones. `None`: the theme's.
    own: Vec<[Option<Setting>; 2]>,
}

impl Look {
    /// The first theme, in its first variation, in the built-in font.
    pub fn new(themes: Vec<Theme>) -> Look {
        assert!(!themes.is_empty(), "a look needs at least the default theme");
        Look { themes, theme: 0, variation: 0, picked: None, fonts: Vec::new(), language: &LANGUAGES[0], own: vec![[None, None]; TOKENS.len()] }
    }

    /// This look, showing what `preferences` ask for: their theme, found by
    /// name, in their variation, in their font, one of `fonts` (the families
    /// this machine has) or the built-in one. The one check of the
    /// preferences' names: a name the look lacks is noted, and what it would
    /// have changed stays as it was.
    pub fn with_preferences(mut self, preferences: &Preferences, fonts: &[String]) -> (Look, Vec<String>) {
        let picks = &preferences.look;
        let mut notes = Vec::new();
        self.fonts = fonts.to_vec();
        if let Some(name) = &picks.theme {
            match self.themes.iter().position(|theme| &theme.name == name) {
                Some(t) => self.theme = t,
                None => {
                    let known: Vec<&str> = self.themes.iter().map(|theme| theme.name.as_str()).collect();
                    notes.push(format!("{name}: no theme by that name ({})", known.join(", ")));
                }
            }
        }
        if let Some(name) = &picks.variation {
            match self.current().variation(name) {
                Ok(v) => self.variation = v,
                // Another theme's own variation: this one shows the base
                // variation it starts from, so a theme picked while in it
                // stays light or dark as it was.
                Err(problem) => match self.themes.iter().find_map(|theme| theme.own_from(name)) {
                    Some(base) => self.variation = base,
                    None => notes.push(problem),
                },
            }
        }
        if let Some(name) = &picks.font {
            match name == DEFAULT_FONT || fonts.contains(name) {
                true => self.picked = Some(name.clone()),
                false => notes.push(format!("{name}: no font by that name here (one installed, or {DEFAULT_FONT})")),
            }
        }
        if let Some(name) = &picks.language {
            match Language::named(name) {
                Some(language) => self.language = language,
                None => notes.push(format!("{name}: not a language the app speaks ({})", LANGUAGES.iter().map(|language| language.name).collect::<Vec<_>>().join(", "))),
            }
        }
        // The person's own values, each read as its token's kind. A
        // picture is a file in its theme's folder, so it stays the theme's.
        for (base, variation) in VARIATIONS.iter().enumerate() {
            for (name, text) in preferences.own(base) {
                let Some(t) = TOKENS.iter().position(|token| token.name == name) else {
                    notes.push(format!("[{variation}] {name}: no value by that name"));
                    continue;
                };
                match TOKENS[t].defaults[base] {
                    Setting::Picture(_) => notes.push(format!("[{variation}] {name}: a picture belongs to its theme; change it there")),
                    kind => match kind.read_like(text) {
                        Ok(Setting::Font(Some(font))) if !fonts.iter().any(|known| known == font.as_str()) => notes.push(format!("[{variation}] {name}: {text}: no font by that name here")),
                        Ok(setting) => self.own[t][base] = Some(setting),
                        Err(problem) => notes.push(format!("[{variation}] {name}: {text}: {problem}")),
                    },
                }
            }
        }
        (self, notes)
    }

    /// A token's value as shown now, and the layer it comes from.
    pub fn shown(&self, token: TokenId) -> (Setting, Layer) {
        let theme = self.current();
        if let Some(own) = self.own[token.0][theme.base(self.variation)] {
            return (own, Layer::Own);
        }
        let value = theme.value(token, self.variation);
        (value.setting, if value.from_theme { Layer::Theme } else { Layer::BuiltIn })
    }

    pub fn current(&self) -> &Theme {
        &self.themes[self.theme]
    }

    /// The picked variation's name.
    pub fn variation_name(&self) -> &str {
        self.current().variation_name(self.variation)
    }

    /// The base variation the picked one is or starts from: light or dark.
    pub fn base_variation(&self) -> &'static str {
        VARIATIONS[self.current().base(self.variation)]
    }

    /// A colour token's colour in the picked theme and variation.
    pub fn color(&self, token: ColourToken) -> Rgba {
        match self.setting(token.0) {
            Setting::Colour(rgba) => rgba,
            other => unreachable!("a colour token holds {other:?}"),
        }
    }

    /// A size token's size in the picked theme and variation.
    pub fn size(&self, token: SizeToken) -> f32 {
        match self.setting(token.0) {
            Setting::Size(number) => number,
            other => unreachable!("a size token holds {other:?}"),
        }
    }

    /// A scale token's number of times in the picked theme and variation.
    pub fn scale(&self, token: ScaleToken) -> f32 {
        match self.setting(token.0) {
            Setting::Scale(times) => times,
            other => unreachable!("a scale token holds {other:?}"),
        }
    }

    /// A weight token's weight in the picked theme and variation.
    pub fn weight(&self, token: WeightToken) -> u16 {
        match self.setting(token.0) {
            Setting::Weight(weight) => weight,
            other => unreachable!("a weight token holds {other:?}"),
        }
    }

    /// The font the person picked, or `BY_THEME`.
    pub fn font_picked(&self) -> &str {
        self.picked.as_deref().unwrap_or(BY_THEME)
    }

    /// The fonts to pick from: the theme's, then every family this machine has. (The system's own, named with a
    /// dot first, are not for a person to pick.)
    pub fn fonts(&self) -> impl Iterator<Item = &str> {
        std::iter::once(BY_THEME).chain(self.fonts.iter().map(String::as_str).filter(|name| !name.starts_with('.')))
    }

    /// The font all text is drawn in.
    pub fn font(&self) -> String {
        self.family(id::FONT_FAMILY_BODY)
    }

    /// The family a font token's text is drawn in: the one the person
    /// picked (but for code, and where they set this very value), else the
    /// value. It is always one this machine has: a browser page asked for
    /// another ends.
    pub fn family(&self, token: FontToken) -> String {
        let (setting, layer) = self.shown(token.0);
        let gives_way = token == id::FONT_FAMILY_BODY || (token != id::FONT_FAMILY_CODE && layer != Layer::Own);
        if let Some(picked) = self.picked.as_ref().filter(|_| gives_way) {
            return picked.clone();
        }
        match (setting, TOKENS[token.0.0].defaults[0]) {
            (Setting::Font(Some(name)), _) if self.fonts.iter().any(|known| known == name.as_str()) => name.as_str().to_string(),
            (_, Setting::Font(Some(shipped))) => shipped.as_str().to_string(),
            _ => self.font(),
        }
    }

    /// The fonts the picked theme names that this machine has not, a line each.
    pub fn missing_fonts(&self) -> Vec<String> {
        let missing = |(at, token): (usize, &crate::Token)| match self.shown(TokenId(at)) {
            (Setting::Font(Some(name)), Layer::Theme) if !self.fonts.iter().any(|known| known == name.as_str()) => {
                Some(format!("{}: {}: no font named {} here, so another is shown", self.current().name, token.name, name.as_str()))
            }
            _ => None,
        };
        TOKENS.iter().enumerate().filter_map(missing).collect()
    }

    /// A picture token's picture in the picked theme and variation: a name,
    /// or `None` for no picture. The file is in the theme's own folder.
    pub fn picture(&self, token: PictureToken) -> Option<PictureName> {
        match self.setting(token.0) {
            Setting::Picture(name) => name,
            other => unreachable!("a picture token holds {other:?}"),
        }
    }

    /// A token's value in the picked theme and variation. It is always of
    /// the token's kind, which is why those above cannot reach their
    /// `unreachable!`: the build types each id by the kind of its token's
    /// default, and a theme takes a value only as that kind (theme.rs's
    /// `check`, for files and for changes alike).
    fn setting(&self, token: TokenId) -> Setting {
        self.shown(token).0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_themes() -> Look {
        Look::new(vec![Theme::default_theme(), Theme::new("Terminal")])
    }

    fn preferring(theme: Option<&str>, variation: Option<&str>, font: Option<&str>) -> Preferences {
        let look = crate::Picks {
            theme: theme.map(str::to_string),
            variation: variation.map(str::to_string),
            font: font.map(str::to_string),
            language: None,
        };
        Preferences { look, ..Preferences::default() }
    }

    /// The fonts a machine might have.
    fn fonts() -> Vec<String> {
        vec!["Menlo".to_string()]
    }

    #[test]
    fn the_persons_own_value_is_on_top_of_any_theme() {
        let accent = TokenId(TOKENS.iter().position(|token| token.name == "color-accent").unwrap());
        let mut preferences = preferring(Some("Terminal"), Some("dark"), None);
        preferences.dark.insert("color-accent".to_string(), "#112233".to_string());
        let (look, notes) = two_themes().with_preferences(&preferences, &fonts());
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!((look.shown(accent).0.to_text(), look.shown(accent).1), ("#112233".to_string(), Layer::Own));
        // Another theme, the same value: it is the person's, not the theme's.
        preferences.look.theme = Some("Default".to_string());
        let (look, _) = two_themes().with_preferences(&preferences, &fonts());
        assert_eq!(look.shown(accent).0.to_text(), "#112233");
        // In light it was not set, so the layer below shows.
        preferences.look.variation = Some("light".to_string());
        let (look, _) = two_themes().with_preferences(&preferences, &fonts());
        assert_ne!(look.shown(accent).1, Layer::Own);
        // What is no value, or not of the token's kind, is said and left out.
        preferences.light.insert("color-accent".to_string(), "blue".to_string());
        preferences.light.insert("nothing".to_string(), "1".to_string());
        let (look, notes) = two_themes().with_preferences(&preferences, &fonts());
        assert_eq!(notes, ["[light] color-accent: blue: not a colour", "[light] nothing: no value by that name"]);
        assert_ne!(look.shown(accent).1, Layer::Own);
    }

    #[test]
    fn the_font_picked_goes_over_the_themes_but_for_code_and_one_that_is_not_here_is_never_shown() {
        let mut theme = Theme::new("Serif");
        let set = [("font-family-body", "Georgia"), ("font-family-code", "Menlo"), ("font-scale-title", "2x")];
        theme.set_values(&set.map(|(token, value)| crate::Change::new("light", token, value))).unwrap();
        let families = |look: &Look| [id::FONT_FAMILY_BODY, id::FONT_FAMILY_TITLE, id::FONT_FAMILY_CODE].map(|token| look.family(token));
        let shown = |preferences: &Preferences, fonts: &[&str]| {
            let fonts: Vec<String> = fonts.iter().map(|font| font.to_string()).collect();
            let (look, notes) = Look::new(vec![theme.clone()]).with_preferences(preferences, &fonts);
            assert!(notes.is_empty(), "{notes:?}");
            look
        };
        let look = shown(&Preferences::default(), &["Georgia", "Menlo"]);
        assert_eq!((families(&look), look.missing_fonts()), (["Georgia", "Georgia", "Menlo"].map(String::from), Vec::new()));
        // Picked by the person: all but code; a title they set themselves stays.
        let mut mine = preferring(None, None, Some("Papyrus"));
        assert_eq!(families(&shown(&mine, &["Georgia", "Menlo", "Papyrus"])), ["Papyrus", "Papyrus", "Menlo"]);
        mine.light.insert("font-family-title".to_string(), "Georgia".to_string());
        assert_eq!(families(&shown(&mine, &["Georgia", "Menlo", "Papyrus"])), ["Papyrus", "Georgia", "Menlo"]);
        // On a machine without the theme's font: the ones the app carries, and it is said.
        let look = shown(&Preferences::default(), &["Menlo"]);
        assert_eq!(families(&look), [DEFAULT_FONT, DEFAULT_FONT, "Menlo"]);
        assert_eq!(look.missing_fonts(), ["Serif: font-family-body: no font named Georgia here, so another is shown"]);
    }

    #[test]
    fn preferences_pick_a_theme_and_variation_by_name() {
        let (look, notes) = two_themes().with_preferences(&preferring(Some("Terminal"), Some("dark"), Some("Menlo")), &fonts());
        assert_eq!((look.current().name.as_str(), look.variation_name(), look.font().as_str()), ("Terminal", "dark", "Menlo"));
        assert!(notes.is_empty());
        // Nothing named: as built in.
        let (look, _) = two_themes().with_preferences(&Preferences::default(), &fonts());
        assert_eq!((look.theme, look.variation, look.font().as_str()), (0, 0, DEFAULT_FONT));
    }

    #[test]
    fn a_name_the_look_lacks_is_noted_and_changes_nothing() {
        let (look, notes) = two_themes().with_preferences(&preferring(Some("Nowhere"), Some("dim"), Some("Comic")), &fonts());
        assert_eq!((look.theme, look.variation, look.font().as_str()), (0, 0, DEFAULT_FONT));
        assert_eq!(
            notes,
            [
                "Nowhere: no theme by that name (Default, Terminal)",
                "dim: not a variation Default has (light, dark)",
                "Comic: no font by that name here (one installed, or Amarante)",
            ]
        );
    }

    #[test]
    fn a_look_gives_sizes_and_pictures() {
        let cat = Theme::built_in().into_iter().find(|theme| theme.name == "Cat").unwrap();
        let (look, _) = Look::new(vec![Theme::default_theme(), cat])
            .with_preferences(&preferring(Some("Cat"), Some("dark"), None), &fonts());
        assert_eq!(look.size(crate::id::RADIUS_MD), 12.0);
        assert_eq!(look.picture(crate::id::PICTURE_BACKGROUND), Some(PictureName::new("pebbles-dark").unwrap()));
        let (plain, _) = two_themes().with_preferences(&Preferences::default(), &fonts());
        assert_eq!(plain.picture(crate::id::PICTURE_BACKGROUND), None);
    }

    /// A theme's own variation is picked by name; in a theme without it the
    /// look shows the base variation it starts from.
    #[test]
    fn a_variation_of_a_themes_own_is_picked_by_name() {
        let mut deep = Theme::new("Deep");
        deep.set_values(&[crate::Change::new("midnight", "from", "dark")]).unwrap();
        let themes = || vec![Theme::default_theme(), deep.clone()];
        let (look, notes) = Look::new(themes()).with_preferences(&preferring(Some("Deep"), Some("midnight"), None), &fonts());
        assert_eq!((look.variation_name(), look.base_variation()), ("midnight", "dark"));
        assert!(notes.is_empty());
        let (look, notes) = Look::new(themes()).with_preferences(&preferring(Some("Default"), Some("midnight"), None), &fonts());
        assert_eq!((look.variation_name(), look.base_variation()), ("dark", "dark"));
        assert!(notes.is_empty());
    }
}
