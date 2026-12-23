//! The drawing of a terminal: its letters on a grid of cells, each cell as
//! wide as a letter of the fixed-width font.
//!
//! ```text
//!   the element's box ─► how many columns and lines fit ─► the terminal's wanted size
//!   the screen ─► a frame (frame.rs) ─► for each run:  a rectangle, when it has a background
//!                                                      its letters, shaped as one text
//!                                    ─► the cursor:    a block with the letter over it,
//!                                                      or its outline without the keyboard
//! ```
//!
//! Not an element for each cell: a screen of 120 by 40 has 4800, and a
//! few dozen runs. GPUI shapes each run once and keeps it while the same
//! letters are drawn again, so a screen that did not change costs little.
//!
//! Each letter of a run is put on its own cell, whatever its own width
//! (`shape_line`'s forced width): the grid holds in a font that is not
//! fixed-width too, which is what a browser page has until the app
//! carries one (it carries only Amarante; see `fonts.rs`).

use dry_core::Rgba;
use dry_core::terminal::Style;
use gpui::{App, BorderStyle, Bounds, Context, Font, FontFeatures, FontStyle, FontWeight, Pixels, Point, ShapedLine, SharedString, StrikethroughStyle, TextAlign, TextRun, UnderlineStyle, Window, fill, outline, point, px, size};
use gpui_component::ActiveTheme as _;

use super::View;
use super::colours::Palette;
use super::frame::Frame;
use super::grid;
use super::sample;
use super::typing::Typing;
use crate::bridge::{CurrentLook, hsla};
use crate::terminals;

/// A line under or through letters, in px.
const LINE: Pixels = px(1.);

/// The fixed-width font, and the cell one of its letters takes.
#[derive(Clone, Debug)]
pub struct Letters {
    font: Font,
    size: Pixels,
    /// How wide a cell is: one letter's advance.
    pub width: Pixels,
    /// How high a cell is: a whole number of px, so lines of cells meet.
    pub height: Pixels,
}

/// The font a terminal is drawn in, measured. It is the fixed-width font
/// the app carries (`fonts::FIXED_FAMILY`), at the theme's
/// `font-size-code`: the same on every machine, and there in a browser
/// page, which has no font of its own. (The library's own monospace family
/// is one the machine has, such as Menlo on a Mac; a page has none, and
/// asking GPUI for a font nobody has ends the page.)
pub fn letters(window: &Window, cx: &App) -> Letters {
    let theme = cx.theme();
    // Two letters drawn as one sign (`->` as an arrow) would be one cell
    // short, so the font is asked not to.
    let font = Font { family: crate::fonts::FIXED_FAMILY.into(), features: FontFeatures::disable_ligatures(), fallbacks: None, weight: FontWeight(crate::fonts::FIXED_WEIGHT), style: FontStyle::Normal };
    let size = theme.mono_font_size;
    let system = window.text_system();
    let id = system.resolve_font(&font);
    // (A font with no `m` cannot say: then a usual letter's share of its size.)
    let width = system.em_advance(id, size).unwrap_or(size * 0.6);
    let height = (system.ascent(id, size) + system.descent(id, size).abs()).ceil();
    Letters { font, size, width, height: height.max(size) }
}

impl Letters {
    /// The box of `count` cells from `column` on `line`, in an element
    /// whose corner is `origin`. Its sides are on whole px, so two boxes
    /// side by side meet with no line of the background between them.
    fn cells(&self, origin: Point<Pixels>, column: usize, line: usize, count: usize) -> Bounds<Pixels> {
        let across = |column: usize| (self.width * column as f32).round();
        let corner = origin + point(across(column), self.height * line as f32);
        Bounds::new(corner, size(across(column + count) - across(column), self.height))
    }

    /// Where the letters of a run starting at `column` on `line` begin.
    /// Not rounded: each letter is put a cell's exact width from the last.
    fn place(&self, origin: Point<Pixels>, column: usize, line: usize) -> Point<Pixels> {
        origin + point(self.width * column as f32, self.height * line as f32)
    }

    /// `text` as one shaped piece in this style and colour. `on_cells`:
    /// each letter on a cell of its own, as a run's are.
    fn shape(&self, text: String, style: Style, ink: Rgba, on_cells: bool, window: &Window) -> ShapedLine {
        let font = Font {
            weight: if style.bold { FontWeight::BOLD } else { FontWeight(crate::fonts::FIXED_WEIGHT) },
            style: if style.italic { FontStyle::Italic } else { FontStyle::Normal },
            ..self.font.clone()
        };
        let run = TextRun {
            len: text.len(),
            font,
            color: hsla(ink),
            background_color: None,
            underline: style.underline.then_some(UnderlineStyle { thickness: LINE, color: None, wavy: false }),
            strikethrough: style.strike.then_some(StrikethroughStyle { thickness: LINE, color: None }),
        };
        window.text_system().shape_line(SharedString::from(text), self.size, &[run], on_cells.then_some(self.width))
    }
}

impl View {
    /// Draw the terminal in `bounds`: tell it the size that fits, read
    /// its screen, and paint that.
    pub(super) fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(letters) = self.letters.clone() else { return };
        // A window opens with no size. A box with no room for one letter
        // has nothing to draw in, and must not make the screen that small:
        // a screen cuts its lines to its size, and does not get them back.
        if bounds.size.width < letters.width || bounds.size.height < letters.height {
            return;
        }
        let (columns, lines) = grid::grid(bounds.size.width.into(), bounds.size.height.into(), letters.width.into(), letters.height.into());
        if terminals::want(&self.which, columns, lines) {
            sample::written_again(&self.which);
        }
        let back = self.back;
        let Some((frame, ended)) = terminals::read(&self.which, |terminal| (Frame::of(&terminal.screen, back), terminal.ended())) else { return };
        let Frame { lines, cursor, back } = frame;
        self.back = back;
        let palette = Palette::of(&cx.global::<CurrentLook>().0);
        let origin = bounds.origin;

        // Every background first, then every letter: a letter that leans
        // past its cell (an italic one) is not cut by the next run's.
        for (line, runs) in lines.iter().enumerate() {
            for run in runs {
                if let Some(paper) = palette.drawn(run.style).paper {
                    window.paint_quad(fill(letters.cells(origin, run.column, line, run.cells), hsla(paper)));
                }
            }
        }
        for (line, runs) in lines.into_iter().enumerate() {
            for run in runs {
                // Only spaces, with no line under or through them: the
                // background was all there is to see.
                if run.text.trim().is_empty() && !(run.style.underline || run.style.strike) {
                    continue;
                }
                let ink = palette.drawn(run.style).ink;
                let shaped = letters.shape(run.text, run.style, ink, true, window);
                // (It fails only for a letter that cannot be drawn; the rest still are.)
                let _ = shaped.paint(letters.place(origin, run.column, line), letters.height, TextAlign::Left, None, window, cx);
            }
        }

        // The cursor: a block while this element has the keyboard and a
        // program to type to, with the letter under it drawn over it in
        // the background's colour; else its outline.
        let typing_here = self.focus.is_focused(window) && !ended;
        let mut input_at = Bounds::new(origin, size(letters.width, letters.height));
        if let Some(cursor) = cursor {
            let block = letters.cells(origin, cursor.column, cursor.line, cursor.cells);
            input_at = block;
            let place = letters.place(origin, cursor.column, cursor.line);
            let composed = self.composing.text().to_string();
            if !composed.is_empty() {
                // What an input method is composing shows where it will
                // go, underlined, over whatever is there.
                let shaped = letters.shape(composed, Style { underline: true, ..Style::default() }, palette.text, false, window);
                window.paint_quad(fill(Bounds::new(block.origin, size(shaped.width.max(block.size.width), letters.height)), hsla(palette.background)));
                let _ = shaped.paint(place, letters.height, TextAlign::Left, None, window, cx);
            } else if typing_here {
                window.paint_quad(fill(block, hsla(palette.text)));
                if !cursor.text.trim().is_empty() {
                    let style = Style { bold: cursor.style.bold, italic: cursor.style.italic, ..Style::default() };
                    let shaped = letters.shape(cursor.text, style, palette.background, true, window);
                    let _ = shaped.paint(place, letters.height, TextAlign::Left, None, window, cx);
                }
            } else {
                window.paint_quad(outline(block, hsla(palette.text), BorderStyle::Solid));
            }
        }

        // While it has the keyboard, the platform's text input talks to
        // it: the letters typed arrive there (typing.rs).
        window.handle_input(&self.focus, Typing { view: cx.entity(), at: input_at }, cx);
    }
}

/// What a full screen costs to read and to shape, on this machine, as one
/// line of words: a screen of 120 by 40, every letter another than in the
/// drawing before (a program that redraws everything), then the same
/// screen again and again (GPUI keeps what it shaped). Painting is not
/// in it: that needs a frame of its own for each. `dry --check` prints
/// this when `DRY_TIME_TERMINAL` is set.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub fn time(window: &mut Window, cx: &mut App) -> String {
    use dry_core::terminal::Screen;
    use std::time::{Duration, Instant};

    const FRAMES: u32 = 100;
    const SIZE: (usize, usize) = (120, 40);
    let letters = letters(window, cx);
    let palette = Palette::of(&cx.global::<CurrentLook>().0);
    let mut screen = Screen::new(SIZE.0, SIZE.1);
    // One drawing: read the screen as runs, then shape each run. Gives
    // how long each took, and how many runs there were.
    let draw = |screen: &Screen| {
        let began = Instant::now();
        let frame = Frame::of(screen, 0);
        let read = began.elapsed();
        let began = Instant::now();
        let mut runs = 0;
        for run in frame.lines.into_iter().flatten() {
            let ink = palette.drawn(run.style).ink;
            // (`black_box`: the compiler may not skip work whose result nothing reads.)
            std::hint::black_box(letters.shape(run.text, run.style, ink, true, window));
            runs += 1;
        }
        (read, began.elapsed(), runs)
    };
    let (mut read, mut shaped, mut again, mut runs) = (Duration::ZERO, Duration::ZERO, Duration::ZERO, 0);
    for frame in 0..FRAMES {
        screen.write(sample::full_screen(SIZE.0, SIZE.1, frame).as_bytes());
        let (reading, shaping, found) = draw(&screen);
        (read, shaped, runs) = (read + reading, shaped + shaping, found);
    }
    for _ in 0..FRAMES {
        let (reading, shaping, _) = draw(&screen);
        again += reading + shaping;
    }
    format!(
        "terminal: a {} by {} screen of {runs} runs, average of {FRAMES} drawings: read as runs in {:?}, shaped in {:?} when every letter is new, both in {:?} when nothing changed",
        SIZE.0,
        SIZE.1,
        read / FRAMES,
        shaped / FRAMES,
        again / FRAMES
    )
}
