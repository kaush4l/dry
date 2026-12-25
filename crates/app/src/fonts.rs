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
/// now, and the ones the app carries. The OS is asked each time, away from
/// the thread that asks, and the last list it gave is the answer: a font
/// installed while the app runs is there once the OS says so.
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
    INSTALLED.families(FIRST_WAIT, || {
        font_kit::source::SystemSource::new().all_families().unwrap_or_else(|e| {
            eprintln!("the installed fonts could not be listed, so only {DEFAULT_FONT} is known: {e:?}");
            Vec::new()
        })
    })
}

/// Read the state again when the OS gives another list than the one shown.
#[cfg(not(target_family = "wasm"))]
pub fn follow(cx: &mut App) {
    let (wake, woken) = std::sync::mpsc::channel();
    INSTALLED.kept().wake = Some(wake);
    crate::wake::reload_when_woken(cx, woken);
}

/// The list the app keeps. A program of the OS gives it, usually in about
/// 10 ms, but it may never answer (seen 2026-12-25: a window that asked
/// for itself stood still for hours).
#[cfg(not(target_family = "wasm"))]
static INSTALLED: Installed = Installed::new();

/// How long the first to ask waits, as there is no list yet to give. After
/// it the app goes on with the fonts it carries.
#[cfg(not(target_family = "wasm"))]
const FIRST_WAIT: std::time::Duration = std::time::Duration::from_secs(1);

#[cfg(not(target_family = "wasm"))]
struct Installed {
    kept: std::sync::Mutex<Kept>,
    came: std::sync::Condvar,
}

#[cfg(not(target_family = "wasm"))]
struct Kept {
    /// `None` until the OS answered, or the first wait was over.
    families: Option<Vec<String>>,
    is_asking: bool,
    wake: Option<std::sync::mpsc::Sender<()>>,
}

#[cfg(not(target_family = "wasm"))]
impl Installed {
    const fn new() -> Installed {
        Installed { kept: std::sync::Mutex::new(Kept { families: None, is_asking: false, wake: None }), came: std::sync::Condvar::new() }
    }

    fn kept(&self) -> std::sync::MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The last list given, with `ask` begun for the next. One asks at a
    /// time, so an OS that does not answer holds one thread and no more.
    fn families(&'static self, first_wait: std::time::Duration, ask: impl FnOnce() -> Vec<String> + Send + 'static) -> Vec<String> {
        let mut kept = self.kept();
        if !kept.is_asking {
            let begun = std::thread::Builder::new().name("fonts".to_string()).spawn(move || self.keep(ask()));
            kept.is_asking = begun.is_ok();
        }
        if kept.families.is_none() && kept.is_asking {
            (kept, _) = self.came.wait_timeout_while(kept, first_wait, |kept| kept.families.is_none()).unwrap_or_else(|poisoned| poisoned.into_inner());
        }
        kept.families.get_or_insert_default().clone()
    }

    fn keep(&self, families: Vec<String>) {
        let mut kept = self.kept();
        kept.is_asking = false;
        let is_other = kept.families.as_ref().is_some_and(|shown| *shown != families);
        kept.families = Some(families);
        self.came.notify_all();
        if let Some(wake) = kept.wake.as_ref().filter(|_| is_other) {
            // (An error: the window is gone, and nothing is left to wake.)
            let _ = wake.send(());
        }
    }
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

    #[test]
    fn a_system_that_does_not_answer_holds_nobody_up_and_its_list_is_shown_when_it_comes() {
        use std::sync::mpsc::channel;
        use std::time::{Duration, Instant};
        static SLOW: Installed = Installed::new();
        let (answer, answered) = channel::<Vec<String>>();
        let (wake, woken) = channel();
        SLOW.kept().wake = Some(wake);
        assert!(SLOW.families(Duration::from_millis(20), move || answered.recv().unwrap()).is_empty());
        // The next waits for nothing, and does not ask beside the first.
        let begun = Instant::now();
        assert!(SLOW.families(Duration::from_secs(60), || panic!("asked twice")).is_empty());
        assert!(begun.elapsed() < Duration::from_secs(30));
        answer.send(vec!["Late".to_string()]).unwrap();
        woken.recv_timeout(Duration::from_secs(60)).expect("the window is told of the list");
        // The same list again wakes nobody.
        assert_eq!(SLOW.families(Duration::ZERO, || vec!["Late".to_string()]), ["Late"]);
        while SLOW.kept().is_asking {
            std::thread::yield_now();
        }
        assert!(woken.try_recv().is_err());
    }
}
