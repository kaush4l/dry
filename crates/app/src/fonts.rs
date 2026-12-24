//! The fonts the app draws with: Amarante, Inter and JetBrains Mono, which the app
//! carries in itself (so they are there on every machine, and in a browser
//! page, which has no fonts of its own), and every font installed on the
//! machine. JetBrains Mono is the fixed-width one, for code
//! and a terminal. Which one text is drawn in is the theme's (`font-family-…`), and
//! over it a preference, `font`; both are checked against `installed` (core's `Look`).

use std::borrow::Cow;

use dry_core::DEFAULT_FONT;
use gpui::App;

/// The built-in font's file, compiled into the app: Amarante, which is cut
/// in one weight. SIL Open Font License 1.1: fonts/amarante/OFL.txt travels
/// with it.
const BUILT_IN: &[u8] = include_bytes!("../../../fonts/amarante/Amarante-Regular.ttf");

/// A second font to pick, a plain one: Inter, in the three weights the pages
/// use (words, names, headings), so a heading is drawn as it was cut and not
/// thickened. SIL Open Font License 1.1: fonts/inter/OFL.txt travels with
/// them. About 415 KB each.
const PLAIN: &[u8] = include_bytes!("../../../fonts/inter/Inter-Regular.ttf");
const PLAIN_MEDIUM: &[u8] = include_bytes!("../../../fonts/inter/Inter-Medium.ttf");
const PLAIN_SEMIBOLD: &[u8] = include_bytes!("../../../fonts/inter/Inter-SemiBold.ttf");
const PLAIN_FAMILY: &str = "Inter";

/// The fixed-width font's files, compiled into the app too: JetBrains
/// Mono, upright and bold. A terminal is a grid: every letter must be as
/// wide as every other, and a browser page has no such font unless the app
/// brings one (asking GPUI there for a font nobody has ends the page).
/// Carried everywhere, not only in a browser, so a terminal looks the same
/// on every machine. SIL Open Font License 1.1: fonts/jetbrains-mono/OFL.txt
/// travels with it. 274 KB and 278 KB.
const FIXED_WIDTH: &[u8] = include_bytes!("../../../fonts/jetbrains-mono/JetBrainsMono-Regular.ttf");
const FIXED_WIDTH_BOLD: &[u8] = include_bytes!("../../../fonts/jetbrains-mono/JetBrainsMono-Bold.ttf");

/// A second fixed-width font, DejaVu Sans Mono, for the letters the first
/// lacks: programs in a terminal write stars, half-filled circles and many
/// other signs, and this one has 2,000 letters more. Nobody asks for it by
/// name; where a letter is missing, the text system finds it here (in a
/// browser page: on a computer the system's own fonts serve too). Its
/// licence: fonts/dejavu-sans-mono/LICENSE.txt. 340 KB.
///
/// It must NOT be the family the app names. The component library's own
/// fixed-width family, where no system has one, is also called "DejaVu
/// Sans Mono"; given that name it takes it for "not set" and puts the
/// system's font in its place, which a browser page does not have, and the
/// page ends. (Seen 2026-12-17: the gallery went blank in a browser.)
const FIXED_WIDTH_MORE: &[u8] = include_bytes!("../../../fonts/dejavu-sans-mono/DejaVuSansMono.ttf");

/// The fixed-width font's family name, as its files give it.
pub const FIXED_FAMILY: &str = "JetBrains Mono";

/// The weight of its upright file: asked for by this number, so that file
/// is the one found.
pub const FIXED_WEIGHT: f32 = 400.;

/// Give GPUI the built-in fonts, so it draws with them as with ones installed.
pub fn load(cx: &mut App) {
    if let Err(e) = cx.text_system().add_fonts(vec![Cow::Borrowed(BUILT_IN), Cow::Borrowed(PLAIN), Cow::Borrowed(PLAIN_MEDIUM), Cow::Borrowed(PLAIN_SEMIBOLD), Cow::Borrowed(FIXED_WIDTH), Cow::Borrowed(FIXED_WIDTH_BOLD), Cow::Borrowed(FIXED_WIDTH_MORE)]) {
        eprintln!("{DEFAULT_FONT} and {FIXED_FAMILY}: not loaded, so not shown: {e}");
    }
}

/// Every font family the app can draw with, by name: each one installed
/// now, and the ones the app carries. Asked of the OS each time (about 10 ms, for
/// 180 families), so a font installed while the app runs is there at the
/// next reload.
pub fn installed() -> Vec<String> {
    let mut families = listed();
    families.extend([DEFAULT_FONT, PLAIN_FAMILY, FIXED_FAMILY].map(str::to_string));
    families.sort();
    families.dedup();
    families
}

/// The font families installed on the machine, as the OS lists them.
#[cfg(not(target_family = "wasm"))]
fn listed() -> Vec<String> {
    font_kit::source::SystemSource::new().all_families().unwrap_or_else(|e| {
        eprintln!("the installed fonts could not be listed, so only {DEFAULT_FONT} is known: {e:?}");
        Vec::new()
    })
}

/// A browser lets a page list no installed fonts, so there none are known.
#[cfg(target_family = "wasm")]
fn listed() -> Vec<String> {
    Vec::new()
}

// They use the disk or the OS, so they run on the desktop only.
#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;

    #[test]
    fn the_file_the_app_carries_is_the_built_in_font() {
        let font = font_kit::font::Font::from_bytes(std::sync::Arc::new(BUILT_IN.to_vec()), 0).unwrap();
        assert_eq!(font.family_name(), DEFAULT_FONT);
        let look = dry_core::Look::new(vec![dry_core::Theme::default_theme()]);
        assert_eq!((look.font().as_str(), look.family(dry_core::id::FONT_FAMILY_CODE).as_str()), (DEFAULT_FONT, FIXED_FAMILY));
        for carried in [DEFAULT_FONT, PLAIN_FAMILY, FIXED_FAMILY] {
            assert_eq!(installed().iter().filter(|family| *family == carried).count(), 1, "{carried}");
        }
    }
}
