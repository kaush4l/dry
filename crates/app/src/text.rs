//! text.rs: the text styles. Code says which style words have, and never
//! their size, weight or font: those are the theme's, each a token.
//!
//! ```text
//!   themes/default/theme.toml      this table         a page
//!     font-scale-title: 1.6x   ─┐
//!     font-weight-title: bold  ─┼─► TITLE ─► style(TITLE, cx) ─► label.in_style(&…)
//!     line-height-title: …     ─┘
//! ```
//!
//! A style names only what it changes: the rest is as the words around it.

use dry_core::{FontToken, Look, ScaleToken, WeightToken, id};
use gpui::{App, FontWeight, Pixels, SharedString, Styled, px, relative};

use crate::bridge::CurrentLook;

/// A style by its tokens.
#[derive(Clone, Copy)]
pub struct Named {
    scale: Option<ScaleToken>,
    weight: Option<WeightToken>,
    line: Option<ScaleToken>,
    family: Option<FontToken>,
}

const PLAIN: Named = Named { scale: None, weight: None, line: None, family: None };

/// All text, until it says otherwise. (Its size and font are the window's own: `bridge.rs`.)
pub const BODY: Named = Named { weight: Some(id::FONT_WEIGHT_BODY), line: Some(id::LINE_HEIGHT_BODY), ..PLAIN };
/// Quieter words, such as what a row is about.
pub const SMALL: Named = Named { scale: Some(id::FONT_SCALE_SMALL), ..PLAIN };
/// The smallest: hints and notes.
pub const NOTE: Named = Named { scale: Some(id::FONT_SCALE_NOTE), ..PLAIN };
/// A note in the font of code.
pub const NOTE_CODE: Named = Named { family: Some(id::FONT_FAMILY_CODE), ..NOTE };
/// A card's title, a name over a few lines or in a tile.
pub const LABEL: Named = Named { scale: Some(id::FONT_SCALE_LABEL), weight: Some(id::FONT_WEIGHT_LABEL), ..PLAIN };
/// A heading over cards.
pub const HEADING: Named = Named { scale: Some(id::FONT_SCALE_HEADING), weight: Some(id::FONT_WEIGHT_HEADING), ..PLAIN };
/// The name of a page's part.
pub const SECTION: Named = Named { scale: Some(id::FONT_SCALE_SECTION), weight: Some(id::FONT_WEIGHT_SECTION), family: Some(id::FONT_FAMILY_TITLE), ..PLAIN };
/// A page's name.
pub const TITLE: Named =
    Named { scale: Some(id::FONT_SCALE_TITLE), weight: Some(id::FONT_WEIGHT_TITLE), line: Some(id::LINE_HEIGHT_TITLE), family: Some(id::FONT_FAMILY_TITLE) };
/// A number in a tile.
pub const STAT: Named = Named { scale: Some(id::FONT_SCALE_STAT), weight: Some(id::FONT_WEIGHT_STAT), ..PLAIN };
/// A number on its own.
pub const FIGURE: Named = Named { scale: Some(id::FONT_SCALE_FIGURE), weight: Some(id::FONT_WEIGHT_FIGURE), ..PLAIN };
/// The clock's hour.
pub const CLOCK: Named = Named { scale: Some(id::FONT_SCALE_CLOCK), weight: Some(id::FONT_WEIGHT_CLOCK), line: Some(id::LINE_HEIGHT_CLOCK), ..PLAIN };

/// A style as the theme shown now has it.
#[derive(Clone, Default)]
pub struct TextStyle {
    pub size: Option<Pixels>,
    weight: Option<FontWeight>,
    /// Times its letters' size.
    line: Option<f32>,
    family: Option<SharedString>,
}

impl TextStyle {
    pub fn read(named: Named, look: &Look) -> TextStyle {
        TextStyle {
            size: named.scale.map(|scale| px(look.size(id::FONT_SIZE_BODY) * look.scale(scale))),
            weight: named.weight.map(|weight| FontWeight(look.weight(weight).into())),
            line: named.line.map(|line| look.scale(line)),
            family: named.family.map(|family| look.family(family).into()),
        }
    }

    /// Code: its size is its own, not a part of all text's.
    pub fn code(look: &Look) -> TextStyle {
        TextStyle { size: Some(px(look.size(id::FONT_SIZE_CODE))), family: Some(look.family(id::FONT_FAMILY_CODE).into()), ..TextStyle::default() }
    }

    /// The same, `times` as large, its lines `line` times its letters: for
    /// words in a drawing that is made larger, or in a box as high as they are.
    pub fn times(&self, times: f32, line: f32) -> TextStyle {
        TextStyle { size: self.size.map(|size| size * times), line: Some(line), ..self.clone() }
    }

    pub fn bold(self) -> TextStyle {
        TextStyle { weight: Some(FontWeight::BOLD), ..self }
    }
}

/// The style `named`, as the theme shown now has it.
pub fn style(named: Named, cx: &App) -> TextStyle {
    TextStyle::read(named, &cx.global::<CurrentLook>().0)
}

pub fn code(cx: &App) -> TextStyle {
    TextStyle::code(&cx.global::<CurrentLook>().0)
}

/// The picture of one of the app's signs (`ui/icons.md`).
pub fn sign(icon: dry_core::ui::Icon) -> gpui_component::Icon {
    gpui_component::Icon::empty().path(format!("icons/{}.svg", icon.0))
}

/// The same, by the picture's own name, as a record carries it.
pub fn picture(name: &str) -> gpui_component::Icon {
    gpui_component::Icon::empty().path(format!("icons/{name}.svg"))
}

/// Words, or what holds them, in a style.
pub trait InStyle: Styled {
    fn in_style(mut self, style: &TextStyle) -> Self {
        let text = self.text_style();
        text.font_size = style.size.map(Into::into).or(text.font_size);
        text.font_weight = style.weight.or(text.font_weight);
        text.line_height = style.line.map(relative).or(text.line_height);
        text.font_family = style.family.clone().or(text.font_family.take());
        self
    }
}

impl<T: Styled> InStyle for T {}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use std::path::Path;

    use dry_core::{Change, Theme};
    use gpui::{IntoElement, ParentElement as _, TestAppContext, div};

    use super::*;

    /// Words in every style, and the app's icons, are asked for by name: no other file says a size,
    /// a weight, a font or a picture. (A terminal's program says itself which letters are bold.)
    #[test]
    fn no_other_file_says_how_text_looks_or_which_picture_a_sign_is() {
        const SAID: [&str; 18] = [
            ".text_xs(", ".text_sm(", ".text_base(", ".text_lg(", ".text_xl(", ".text_2xl(", ".text_3xl(", ".text_size(", ".font_weight(", ".font_family(", ".font_bold(", ".font_semibold(", ".font_medium(",
            ".line_height(", "FontWeight", "IconName", "\"icons/", "FIXED_FAMILY",
        ];
        const MAY: [&str; 3] = ["text.rs", "fonts.rs", "terminal/paint.rs"];
        fn look_in(folder: &Path, root: &Path, found: &mut Vec<String>) {
            for path in std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()) {
                if path.is_dir() {
                    look_in(&path, root, found);
                    continue;
                }
                let file = path.strip_prefix(root).unwrap().display().to_string();
                if !file.ends_with(".rs") || MAY.contains(&file.as_str()) {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                let lines = text.lines().enumerate().filter(|(_, line)| !line.trim_start().starts_with("//") && SAID.iter().any(|said| line.contains(said)));
                found.extend(lines.map(|(at, line)| format!("{file}:{}: {}", at + 1, line.trim())));
            }
        }
        let (root, mut found) = (Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), Vec::new());
        look_in(&root, &root, &mut found);
        assert!(found.is_empty(), "use a style of text.rs, or an icon of ui/icons.md:\n{}", found.join("\n"));
    }

    /// The same words are laid out wider and higher once a theme says so, and not before.
    #[gpui::test]
    fn a_theme_that_changes_a_style_changes_what_is_measured(cx: &mut TestAppContext) {
        let measured = |values: &[(&str, &str)], cx: &mut TestAppContext| {
            let mut theme = Theme::new("Loud");
            theme.set_values(&values.iter().map(|(token, value)| Change::new("light", token, value)).collect::<Vec<_>>()).unwrap();
            let style = TextStyle::read(TITLE, &Look::new(vec![theme]));
            let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);
            let bounds = std::rc::Rc::new(std::cell::Cell::new(None));
            let kept = bounds.clone();
            let probe = gpui::canvas(move |at, _, _| kept.set(Some(at.size)), |_, _, _, _| {}).absolute().inset_0();
            cx.draw(gpui::point(px(0.), px(0.)), gpui::size(px(900.), px(300.)), |_, _| div().flex().items_start().child(div().relative().in_style(&style).child("A page's name").child(probe)).into_any_element());
            bounds.get().unwrap()
        };
        let default = measured(&[], cx);
        assert_eq!(measured(&[("color-accent", "#112233"), ("font-scale-stat", "3x")], cx), default);
        let larger = measured(&[("font-scale-title", "3.4x")], cx);
        assert!(larger.width > default.width * 1.9 && larger.height > default.height * 1.9, "{default:?} {larger:?}");
        let higher = measured(&[("line-height-title", "2.5x")], cx);
        assert!(higher.width == default.width && higher.height > default.height, "{default:?} {higher:?}");
    }

    /// A line lower than its letters cuts them off at the top.
    #[test]
    fn no_line_is_lower_than_its_letters() {
        for style in [TITLE, CLOCK] {
            let line = TextStyle::read(style, &Look::new(vec![Theme::new("Plain")])).line.unwrap();
            assert!(line >= 1., "{line}");
        }
    }

    /// Each sign's picture is carried in the app, so none is a gap on the screen.
    #[test]
    fn every_icon_named_is_in_the_app() {
        for (name, picture) in dry_core::ui::ICONS {
            assert!(gpui::AssetSource::load(&crate::elements::Icons, &format!("icons/{picture}.svg")).unwrap().is_some(), "{name}: {picture}: add it to the list in elements.rs");
        }
    }
}
