//! A terminal with no program: a fixed screen, written by hand, so the
//! gallery and `dry --check` show a filled terminal wherever the app runs.
//! A page asks for it by the id `sample` (`- terminal: sample`), or by one
//! that begins `sample-` when it shows a second: each id is a screen of its
//! own, since two elements of different heights cannot share one.
//!
//! It stands in for a program's owner in the two things an owner does for
//! the drawer: it opens the terminal, and it writes the screen again when
//! the size changes (a real program is told the new size and redraws; a
//! screen alone only cuts its lines).
//!
//! What it shows, so a look at the gallery checks the drawing: a prompt
//! with a title set, a listing in the colours `ls` uses, the sixteen named
//! colours as letters and as backgrounds, each weight and line, a numbered
//! and an exact colour, a wide letter and a joined mark, and the cursor
//! after the last prompt. No line is longer than 32 letters, so it is not
//! wrapped in a phone's width (`dry --check` finds room for 34 there).

use crate::terminals;

/// The id a page names to show the sample.
pub const ID: &str = "sample";

/// Whether `id` names a sample: `sample` itself, or `sample-` and a word
/// of the page's own (the gallery's second one is `sample-fill`).
fn is_sample(id: &str) -> bool {
    id == ID || id.strip_prefix(ID).is_some_and(|rest| rest.starts_with('-'))
}

/// The size it opens at, until the element says what fits its box.
const FIRST_SIZE: (usize, usize) = (80, 24);

/// What a program would have written, control codes and all. (`ESC [ … m`
/// sets colours and weights and `ESC [ 0 m` clears them; `ESC ] 0 ; … BEL`
/// sets the title.)
const WRITTEN: &str = concat!(
    "\x1b]0;ada@dry: ~/notes\x07",
    "\x1b[1;32mada@dry\x1b[0m:\x1b[1;34m~/notes\x1b[0m$ ls\r\n",
    "\x1b[1;34mdocs\x1b[0m  \x1b[1;32mrun.sh\x1b[0m  \x1b[36mlatest\x1b[0m  notes.md\r\n",
    "\x1b[1;31mold.tar\x1b[0m  \x1b[35mphoto.png\x1b[0m  \x1b[33mpipe\x1b[0m\r\n",
    "\x1b[1;32mada@dry\x1b[0m:\x1b[1;34m~/notes\x1b[0m$ colours\r\n",
    "\x1b[30m0\x1b[31m 1\x1b[32m 2\x1b[33m 3\x1b[34m 4\x1b[35m 5\x1b[36m 6\x1b[37m 7\x1b[0m ",
    "\x1b[40m  \x1b[41m  \x1b[42m  \x1b[43m  \x1b[44m  \x1b[45m  \x1b[46m  \x1b[47m  \x1b[0m\r\n",
    "\x1b[90m8\x1b[91m 9\x1b[92m 0\x1b[93m 1\x1b[94m 2\x1b[95m 3\x1b[96m 4\x1b[97m 5\x1b[0m ",
    "\x1b[100m  \x1b[101m  \x1b[102m  \x1b[103m  \x1b[104m  \x1b[105m  \x1b[106m  \x1b[107m  \x1b[0m\r\n",
    "\x1b[1mbold\x1b[0m \x1b[2mdim\x1b[0m \x1b[3mitalic\x1b[0m \x1b[4munderlined\x1b[0m\r\n",
    "\x1b[7minverse\x1b[0m \x1b[9mstruck through\x1b[0m\r\n",
    "\x1b[38;5;196mred 196\x1b[0m \x1b[38;5;244mgrey 244\x1b[0m \x1b[38;2;255;136;0morange\x1b[0m\r\n",
    "wide \u{4E16}\u{754C}, a mark e\u{301}, lines \u{250C}\u{2500}\u{2510}\r\n",
    "\x1b[1;32mada@dry\x1b[0m:\x1b[1;34m~/notes\x1b[0m$ ",
);

/// When a page shows the terminal `id` and that is a sample: have it
/// open. Any other id is its owner's to open.
pub fn keep_open(id: &str) {
    if is_sample(id) && terminals::changes(id).is_none() {
        write(id, FIRST_SIZE);
    }
}

/// The terminal `id` was given another size: when it is a sample, write
/// its screen again at that size, as a program told of it would.
pub fn written_again(id: &str) {
    if is_sample(id)
        && let Some(size) = terminals::wanted(id)
    {
        write(id, size);
    }
}

/// The sample `id` on an empty screen of this size.
fn write(id: &str, (columns, lines): (usize, usize)) {
    terminals::open(id, columns, lines);
    terminals::feed(id, WRITTEN.as_bytes());
}

/// A program's bytes for a whole screen of letters, each word in another
/// colour than the one before; `frame` makes every drawing differ from the
/// last. For the timings only (`frame.rs`, and `time` in `paint.rs`),
/// which are taken on a computer.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub fn full_screen(columns: usize, lines: usize, frame: u32) -> String {
    // (`ESC [ H` puts the cursor at the top left.)
    let mut bytes = String::from("\x1b[H");
    for line in 0..lines {
        let (mut written, mut word) = (0, 0);
        while written < columns {
            let text = format!("{frame:04}-{line:02}-word{word} ");
            let text = &text[..text.len().min(columns - written)];
            bytes.push_str(&format!("\x1b[{}m{text}", 31 + (word + line) % 7));
            written += text.len();
            word += 1;
        }
        if line + 1 < lines {
            bytes.push_str("\r\n");
        }
    }
    bytes
}

// The sample is one terminal for the whole program, and tests run side by
// side: only this module's tests open it, and each leaves it open.
//
// Each test is marked twice: `test` for the desktop, and for a browser
// `wasm_bindgen_test`, the only mark its runner looks for. The gallery
// shows the sample on a page too.
#[cfg(test)]
mod tests {
    use super::*;
    use dry_core::terminal::{Colour, Screen};

    /// The sample on a screen of its own.
    fn screen(columns: usize, lines: usize) -> Screen {
        let mut screen = Screen::new(columns, lines);
        screen.write(WRITTEN.as_bytes());
        screen
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_sample_fits_a_phones_width_without_wrapping() {
        let wide = screen(80, 24);
        let narrow = screen(32, 24);
        assert_eq!(wide.text(), narrow.text());
        assert_eq!(wide.text().lines().count(), 11);
        assert_eq!(wide.title(), "ada@dry: ~/notes");
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_sample_shows_every_named_colour_each_weight_and_the_cursor() {
        let screen = screen(80, 24);
        let cells = || (0..screen.lines()).flat_map(|line| screen.cells(line));
        for number in 0..16 {
            assert!(cells().any(|cell| cell.style.ink == Colour::Named(number)), "no letter in colour {number}");
            assert!(cells().any(|cell| cell.style.paper == Colour::Named(number)), "no background in colour {number}");
        }
        assert!(cells().any(|cell| cell.style.ink == Colour::Numbered(196)));
        assert!(cells().any(|cell| cell.style.ink == Colour::Rgb(255, 136, 0)));
        let styles = [
            cells().any(|cell| cell.style.bold),
            cells().any(|cell| cell.style.dim),
            cells().any(|cell| cell.style.italic),
            cells().any(|cell| cell.style.underline),
            cells().any(|cell| cell.style.inverse),
            cells().any(|cell| cell.style.strike),
        ];
        assert_eq!(styles, [true; 6]);
        assert!(screen.text().contains("世界") && screen.text().contains("e\u{301}"));
        // The cursor waits after the last prompt.
        let cursor = screen.cursor();
        assert!(cursor.shown);
        assert_eq!((cursor.column, cursor.line), ("ada@dry:~/notes$ ".len(), 10));
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_sample_is_opened_when_a_page_names_it_and_written_again_at_a_new_size() {
        keep_open("another");
        keep_open("samples");
        assert!(terminals::changes("another").is_none() && terminals::changes("samples").is_none(), "only a sample is opened here");
        // A second sample on a page is a screen of its own: the first
        // keeps its size when the second is given another.
        keep_open("sample-short");
        terminals::want("sample-short", 32, 6);
        written_again("sample-short");
        assert_eq!(terminals::wanted("sample-short"), Some((32, 6)));
        assert!(terminals::read("sample-short", |terminal| terminal.screen.text()).is_some_and(|text| text.contains("ada@dry")));
        terminals::close("sample-short");
        // The store is one for the whole program, and in a browser another
        // test draws the gallery, which leaves the sample at the size of its
        // box. So the sample starts from nothing here.
        terminals::close(ID);
        keep_open(ID);
        assert_eq!(terminals::wanted(ID), Some(FIRST_SIZE));
        let whole = terminals::read(ID, |terminal| terminal.screen.text()).unwrap();
        // The element has room for less: the screen cuts its lines, and the
        // sample writes them again.
        terminals::want(ID, 32, 12);
        written_again(ID);
        assert_eq!(terminals::wanted(ID), Some((32, 12)));
        assert_eq!(terminals::read(ID, |terminal| terminal.screen.text()).as_deref(), Some(whole.as_str()));
        // And for more again: nothing was lost to the narrow one.
        terminals::want(ID, 80, 24);
        written_again(ID);
        assert_eq!(terminals::read(ID, |terminal| terminal.screen.text()).as_deref(), Some(whole.as_str()));
        // It stays open: opening it again would lose what is there.
        let before = terminals::changes(ID);
        keep_open(ID);
        assert_eq!(terminals::changes(ID), before);
    }
}
