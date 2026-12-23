//! A character terminal's screen, as state: a grid of letters, a cursor, and
//! the control codes a shell and its programs send (the "VT100 / xterm"
//! ones). No drawing and no I/O here: a host runs the program (in a pty on a
//! computer, in a kernel in a browser) and a drawer reads the cells, so one
//! screen is drawn the same way in a window and on a page.
//!
//! ```text
//!   bytes from the program ──► Screen::write ──► cells, cursor, modes, title ──► a drawer reads them
//!                                    └────────► take_replies ──► bytes back to the program
//!   a key the person pressed ──► keys::bytes(key, held, modes) ──► bytes for the program
//!   text the person pasted   ──► keys::paste(text, bracketed)  ──► bytes for the program
//!   the screen as it is now  ──► Screen::repaint ──► bytes that paint it on a watcher's screen
//! ```
//!
//! | file            | what it holds |
//! |-----------------|---------------|
//! | `cell.rs`       | one place on the screen: a letter, its colours and weight |
//! | `screen.rs`     | `Screen`: the grid, what a host and a drawer read, resizing |
//! | `scrollback.rs` | the lines that left the top of the screen |
//! | `edit.rs`       | what changes the grid: printing, moving, erasing, scrolling |
//! | `codes.rs`      | which control code means which change (the parser is `vte`) |
//! | `sgr.rs`        | the colour and weight codes (`ESC [ ... m`) |
//! | `keys.rs`       | a key or a paste, as the bytes a program expects |
//! | `repaint.rs`    | a screen written back as bytes, for one who starts watching late |
//! | `unfinished.rs` | the bytes of a code the program has begun and not finished |
//! | `session.rs`    | tests only: a whole session, and bytes that mean nothing |
//!
//! It follows xterm where programs depend on it (a full line wraps only
//! when the next letter arrives; erasing fills with the current background).
//! What it does not know, it leaves out without breaking the rest.

mod cell;
mod codes;
mod edit;
pub mod keys;
mod repaint;
mod unfinished;
mod screen;
mod scrollback;
#[cfg(test)]
mod session;
mod sgr;

pub use cell::{Cell, Colour, Style, Wide};
pub use keys::{Held, Key};
pub use screen::{Cursor, DEFAULT_SCROLLBACK, MOST_ACROSS, Modes, Mouse, Screen};

/// A screen of this size after a program wrote this to it. For the tests.
#[cfg(test)]
fn wrote(columns: usize, lines: usize, bytes: &str) -> Screen {
    let mut screen = Screen::new(columns, lines);
    screen.write(bytes.as_bytes());
    screen
}

/// Where the cursor is: its column, its line. For the tests.
#[cfg(test)]
fn at(screen: &Screen) -> (usize, usize) {
    (screen.cursor().column, screen.cursor().line)
}
