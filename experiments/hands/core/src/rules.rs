//! rules.rs: what the hands never do, whatever the model asks and whatever the person listed.

use serde::Serialize;

use crate::action::Step;
use crate::place::{Point, Rect};

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct App {
    pub pid: i32,
    pub name: String,
    /// `com.apple.TextEdit`.
    pub bundle: String,
    /// The window's own title.
    pub title: String,
}

/// One thing in a window, as the accessibility API or the page says it.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Element {
    pub number: usize,
    /// In plain words: `button`, `text field`.
    pub role: String,
    pub name: String,
    /// What a field holds. Never read of a secret one.
    pub value: String,
    pub at: Rect,
    pub is_secret: bool,
    /// It has the cursor: what is typed goes here.
    pub is_focused: bool,
}

/// Off until the person lists an app: an empty list lets nothing through.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Rules {
    /// Bundle names.
    pub apps: Vec<String>,
}

/// The start of a bundle name that is never controlled, listed or not: what sets the machine up, what
/// runs commands, what keeps secrets, what holds money.
const NEVER: &[&str] = &[
    "com.apple.systempreferences",
    "com.apple.SystemSettings",
    "com.apple.SecurityAgent",
    "com.apple.loginwindow",
    "com.apple.UserNotificationCenter",
    "com.apple.keychainaccess",
    "com.apple.Passwords",
    "com.apple.Terminal",
    "com.apple.ScriptEditor2",
    "com.apple.Automator",
    "com.apple.shortcuts",
    "com.apple.PassKit",
    "com.googlecode.iterm2",
    "com.mitchellh.ghostty",
    "net.kovidgoyal.kitty",
    "org.alacritty",
    "io.alacritty",
    "dev.warp",
    "com.github.wez.wezterm",
    "com.microsoft.VSCode",
    "dev.zed",
    "com.jetbrains",
    "com.1password",
    "com.agilebits",
    "com.bitwarden",
    "com.lastpass",
    "com.dashlane",
    "org.keepassxc",
];

/// Words that only a page where money moves has. One is enough to leave the whole window alone.
const MONEY: &[&str] = &[
    "card number",
    "security code",
    "cvv",
    "cvc",
    "checkout",
    "place order",
    "place your order",
    "pay now",
    "payment method",
    "confirm payment",
    "transfer money",
];

impl Rules {
    /// Whether this window may be worked in at all. Asked at every look, as a page can change.
    pub fn window(&self, app: &App, elements: &[Element]) -> Result<(), String> {
        // Upper and lower case mean the same to macOS here.
        let bundle = app.bundle.to_lowercase();
        if NEVER.iter().any(|never| bundle.starts_with(&never.to_lowercase())) {
            return Err(format!("{} is never controlled: it sets up the machine, runs commands or keeps secrets", app.name));
        }
        if bundle.is_empty() || !self.apps.iter().any(|allowed| allowed.to_lowercase() == bundle) {
            return Err(format!("{} is not on your list", app.name));
        }
        let words = elements.iter().flat_map(|element| [&element.name, &element.value]).chain([&app.title]);
        for words in words {
            let words = words.to_lowercase();
            if let Some(money) = MONEY.iter().find(|money| words.contains(*money)) {
                return Err(format!("this window is about money (\"{money}\"): that is yours to do"));
            }
        }
        Ok(())
    }

    /// Whether this step may be done in a window that passed.
    pub fn step(&self, step: &Step, elements: &[Element], window: Rect) -> Result<(), String> {
        for place in step.places() {
            if !window.holds(place) {
                return Err("that place is outside the window".into());
            }
            if at(elements, place).is_some_and(|element| element.is_secret) {
                return Err("that is a password field: it is yours to fill in".into());
            }
        }
        if !matches!(step, Step::Type { .. } | Step::Key { .. }) {
            return Ok(());
        }
        // A key goes to whatever has the cursor. Not knowing what that is counts as no.
        let focused = elements.iter().find(|element| element.is_focused).ok_or("nothing in the window has the cursor: click a field first")?;
        if focused.is_secret {
            return Err("the cursor is in a password field: it is yours to fill in".into());
        }
        Ok(())
    }
}

/// The smallest element at a place: the one on top, as a button lies in its group.
fn at(elements: &[Element], place: Point) -> Option<&Element> {
    let area = |element: &&Element| element.at.width * element.at.height;
    elements.iter().filter(|element| element.at.holds(place)).min_by(|a, b| area(a).total_cmp(&area(b)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Rect = Rect { x: 0.0, y: 0.0, width: 400.0, height: 300.0 };

    fn app(bundle: &str) -> App {
        App { pid: 1, name: bundle.into(), bundle: bundle.into(), title: "Letter".into() }
    }

    fn field(number: usize, y: f64, is_secret: bool, is_focused: bool) -> Element {
        Element { number, role: "text field".into(), at: Rect { x: 10.0, y, width: 100.0, height: 20.0 }, is_secret, is_focused, ..Element::default() }
    }

    #[test]
    fn no_app_is_controlled_until_the_person_lists_it() {
        assert!(Rules::default().window(&app("com.apple.TextEdit"), &[]).is_err());
        let rules = Rules { apps: vec!["com.apple.TextEdit".into()] };
        assert_eq!(rules.window(&app("com.apple.textedit"), &[]), Ok(()));
        assert!(rules.window(&app(""), &[]).is_err());
    }

    #[test]
    fn a_terminal_the_settings_and_a_password_keeper_are_refused_even_when_listed() {
        for bundle in ["com.apple.Terminal", "com.apple.systempreferences", "com.1password.1password", "dev.warp.Warp-Stable"] {
            let rules = Rules { apps: vec![bundle.into()] };
            assert!(rules.window(&app(bundle), &[]).unwrap_err().contains("never"), "{bundle}");
        }
    }

    #[test]
    fn a_window_where_money_moves_is_left_alone() {
        let rules = Rules { apps: vec!["com.apple.Safari".into()] };
        let card = Element { name: "Card Number".into(), ..Element::default() };
        assert!(rules.window(&app("com.apple.Safari"), &[card]).is_err());
        let titled = App { title: "Checkout: Shop".into(), ..app("com.apple.Safari") };
        assert!(rules.window(&titled, &[]).is_err());
    }

    #[test]
    fn a_password_field_is_neither_clicked_nor_typed_into() {
        let rules = Rules::default();
        let words = Step::Type { words: "hello".into() };
        let on_the_secret = Step::Click { at: Point { x: 20.0, y: 60.0 }, times: 1 };
        let elements = |is_secret_focused: bool| [field(1, 10.0, false, !is_secret_focused), field(2, 50.0, true, is_secret_focused)];
        assert_eq!(rules.step(&words, &elements(false), WINDOW), Ok(()));
        assert!(rules.step(&words, &elements(true), WINDOW).is_err());
        assert!(rules.step(&on_the_secret, &elements(false), WINDOW).is_err());
        // Nothing known to have the cursor: the words could go anywhere.
        assert!(rules.step(&words, &[], WINDOW).is_err());
    }

    #[test]
    fn nothing_is_pressed_outside_the_window() {
        let drag = Step::Drag { from: Point { x: 5.0, y: 5.0 }, to: Point { x: 900.0, y: 5.0 } };
        assert!(Rules::default().step(&drag, &[], WINDOW).is_err());
    }
}
