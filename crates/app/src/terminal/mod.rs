//! The element `terminal`: a terminal's screen, drawn, and the keyboard
//! taken to its program. `ui/elements/terminal.md` says what it takes: the
//! id of one of the terminals the app shows (`terminals.rs`).
//!
//! ```text
//!   terminals.rs ── read ──► frame.rs ─► runs.rs ───► paint.rs ──► the window
//!   (the screens)            what one     letters      one shaped text for each
//!        ▲                   drawing      that look    run, a rectangle behind
//!        │ send              shows        the same     it, the cursor's block
//!        │
//!   keys.rs ◄── a key press        (named keys, control, alt)
//!   typing.rs, composing.rs ◄── text the platform typed (letters, input methods, a phone's keyboard, a paste)
//! ```
//!
//! | file           | what it holds |
//! |----------------|---------------|
//! | `mod.rs`       | the view: what it keeps between frames, its box, what is done to it |
//! | `paint.rs`     | the drawing itself, and the size of a letter |
//! | `typing.rs`    | what the platform's text input is answered |
//! | `frame.rs`     | what one drawing shows: every line's runs and the cursor |
//! | `runs.rs`      | a line of cells as runs of one style |
//! | `colours.rs`   | a program's colour as a real one: the theme's tokens, xterm's table |
//! | `grid.rs`      | how many letters fit a box, how high the box is; which line shows when scrolled back |
//! | `keys.rs`      | a key press as the key a program is sent |
//! | `composing.rs` | text from an input method as bytes |
//! | `sample.rs`    | a fixed screen with no program, for the gallery |
//!
//! The same code draws in the Mac's window and on a browser's page.
//! Everything but this file, `paint.rs` and `typing.rs` has no GPUI in it,
//! so it is tried without a window.
//!
//! Drawing a terminal is the person looking at it: the bells its program
//! rang are seen then (`terminals::looked`), and typing sees them too
//! (`terminals::send`). Until then a session whose program rang shows as
//! needing the person in the list of what runs (`running.rs`).
//!
//! It draws again when the terminal changed, and it finds that out by
//! looking (`look`), as the window looks at a growing answer (`follow.rs`):
//! the program's thread only writes to `terminals`, never to GPUI. It looks
//! once a frame for a second after a change or a key, and ten times a
//! second otherwise.

mod colours;
mod composing;
mod frame;
mod grid;
mod keys;
mod paint;
mod runs;
pub mod sample;
mod typing;

use dry_core::id as token;
use dry_core::terminal::{Held, Key, Modes, Style, keys as sends};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext, Context, FocusHandle, Focusable, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement, Render, ScrollEvent, Styled,
    Task, Window, canvas, div, px,
};
use web_time::Instant;

use self::colours::Palette;
use self::composing::Composing;
use self::keys::{Down, Press};
use self::paint::Letters;
use crate::bridge::{CurrentLook, hsla};
use crate::components::Typed;
use crate::terminals;

#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub use self::paint::time;

// How many letters fit a box: a pane of the workspace asks, to say what
// its terminal will be told before it is drawn (`workspace/boxes.rs`).
pub use self::grid::grid as letters_in;

/// How wide and how high one letter's cell is, in px, in the font a
/// terminal is drawn in now.
pub fn cell(window: &Window, cx: &App) -> (f32, f32) {
    let letters = paint::letters(window, cx);
    (letters.width.into(), letters.height.into())
}

/// The least height a terminal that fills is given, in px, in a window
/// this high (`grid::least_height`): the workspace is never lower.
pub fn least_height(window_height: f32, cell_height: f32, inset: f32) -> f32 {
    grid::least_height(window_height, cell_height, inset)
}

/// What it says while no terminal has its id.
const NO_TERMINAL: &str = "No terminal is open here.";

/// The most arrow keys one move of the wheel sends a program that shows
/// its own screen: a flick of a trackpad is hundreds of lines.
const MOST_ARROWS: usize = 5;

/// The element with the id `id`, showing the terminal `which`. `fills`:
/// it takes the height its place has left (the look `fill`), where the
/// fixed one is `grid::LINES` high.
pub fn draw(id: &str, which: &str, fills: bool, kept: &mut Typed, cx: &mut App) -> AnyElement {
    sample::keep_open(which);
    // Made again when the page names another terminal under the same id.
    let view = kept.get_or_make_from(id, which, || cx.new(|cx| View::new(which, cx)));
    // Said at every drawing: a page may be saved again with another look.
    view.update(cx, |view, _| (view.fills, view.exact) = (fills, false));
    view.into_any_element()
}

/// The element with the id `id`, showing the terminal `which`, exactly as
/// high as its place: a pane of the workspace gives it a box of its own
/// (`workspace/drawn.rs`), which it fills, with no least height of its
/// own. So the letters that fit that pane are what its program is told.
pub fn draw_in_a_pane(id: &str, which: &str, kept: &mut Typed, cx: &mut App) -> AnyElement {
    sample::keep_open(which);
    let view = kept.get_or_make_from(id, which, || cx.new(|cx| View::new(which, cx)));
    view.update(cx, |view, _| (view.fills, view.exact) = (true, true));
    view.into_any_element()
}

/// Give the keyboard to the terminal element with the id `id`, when a
/// page has drawn one: what is typed then goes to its program. A pane of
/// the workspace that gets the focus does this for its terminal.
pub fn take_the_keyboard(id: &str, kept: &Typed, window: &mut Window, cx: &mut App) {
    if let Some(view) = kept.find::<View>(id) {
        let focus = view.read(cx).focus.clone();
        window.focus(&focus, cx);
    }
}

/// One terminal on a page: what it keeps from one frame to the next.
pub struct View {
    /// The terminal's id in `terminals`.
    which: String,
    /// Whether it takes the height its place has left, or is of a fixed height.
    fills: bool,
    /// Whether it is exactly as high as its place, with no least of its
    /// own: in a pane of the workspace.
    exact: bool,
    /// Says whether this element has the keyboard.
    focus: FocusHandle,
    /// How many lines back it is scrolled; 0 shows the screen as it is now.
    back: usize,
    /// The px the wheel moved that were less than a line.
    wheel: f32,
    /// The terminal's count of changes when it was last looked at.
    seen: Option<u64>,
    /// When it last changed or was typed into: it is looked at often for
    /// a while after.
    lively: Option<Instant>,
    /// Text an input method is composing, not yet sent.
    composing: Composing,
    /// The size of a letter, measured when the element was last laid out.
    letters: Option<Letters>,
    /// The looking, which goes on for as long as the element is there.
    looking: Option<Task<()>>,
}

impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.keep_looking(cx);
        // Drawn, its terminal is looked at: a bell its program rang waits
        // for the person no longer (`terminals::looked`). When one did
        // wait, the list of what runs is read again, once this drawing is
        // done, so it stops saying so.
        if terminals::looked(&self.which) {
            cx.defer(crate::bells::show);
        }
        let letters = paint::letters(window, cx);
        let look = &cx.global::<CurrentLook>().0;
        let palette = Palette::of(look);
        let (inset, radius) = (px(look.size(token::SPACE_INSET_SM)), px(look.size(token::RADIUS_SM)));
        let fixed = px(grid::height_for(grid::LINES, letters.height.into(), inset.into()));
        let (_, down) = crate::view::room(window, cx);
        let least = px(grid::least_height(down.into(), letters.height.into(), inset.into()));
        let (fills, exact) = (self.fills, self.exact);
        self.letters = Some(letters);
        let inside = match terminals::changes(&self.which).is_some() {
            true => {
                let view = cx.entity();
                canvas(|_, _, _| (), move |bounds, (), window, cx| view.update(cx, |view, cx| view.paint(bounds, window, cx))).w_full().flex_1().into_any_element()
            }
            false => {
                let quiet = palette.drawn(Style { dim: true, ..Style::default() }).ink;
                div().w_full().flex_1().flex().items_center().justify_center().text_color(hsla(quiet)).child(NO_TERMINAL).into_any_element()
            }
        };
        div()
            .track_focus(&self.focus)
            // It says what it is, so whoever hears a key first knows a
            // terminal has the keyboard, and leaves it its chords (`keys.rs`).
            .key_context(crate::keys::TERMINAL)
            // A column of one: the screen grows (`flex_1`) into whatever
            // height this box ends up with, its own or the one it is
            // stretched to. (A share of a height not yet known is nothing:
            // `size_full` on the screen left a filling terminal in a card
            // with its least height and no line drawn in it.)
            .flex()
            .flex_col()
            .w_full()
            // Filling, it has no height of its own: its place stretches it
            // (`view::column`, `elements::draw`), and it only says how
            // low it may get. The lines shown are those that fit (`paint`).
            // In a pane it is as high as the pane's own box, whatever that is.
            .map(|screen| match (exact, fills) {
                (true, _) => screen.flex_1().min_h_0(),
                (false, true) => screen.min_h(least),
                (false, false) => screen.h(fixed),
            })
            .p(inset)
            .rounded(radius)
            .overflow_hidden()
            .bg(hsla(palette.background))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::pressed))
            .on_key_down(cx.listener(Self::key_down))
            .on_scroll(cx.listener(Self::wheeled))
            .child(inside)
    }
}

impl Focusable for View {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl View {
    fn new(which: &str, cx: &mut Context<Self>) -> View {
        View { which: which.to_string(), fills: false, exact: false, focus: cx.focus_handle(), back: 0, wheel: 0., seen: None, lively: None, composing: Composing::default(), letters: None, looking: None }
    }

    /// Look whether the terminal changed, again and again, until the
    /// element is gone (the task is the view's, and goes with it).
    fn keep_looking(&mut self, cx: &mut Context<Self>) {
        if self.looking.is_some() {
            return;
        }
        // (`cx.spawn`: a task on the window's own thread; the wait between
        // two looks holds nothing up.)
        self.looking = Some(cx.spawn(async move |view, cx| {
            loop {
                let Ok(wait) = view.read_with(cx, |view, _| grid::look_again_in(view.lively.map(|at| at.elapsed()))) else { return };
                cx.background_executor().timer(wait).await;
                if view.update(cx, |view, cx| view.look(cx)).is_err() {
                    return;
                }
            }
        }));
    }

    /// Look once: draw again if the terminal changed, or is there now, or
    /// is gone. New output shows the screen as it is now, wherever it was
    /// scrolled to.
    fn look(&mut self, cx: &mut Context<Self>) {
        let now = terminals::changes(&self.which);
        if now != self.seen {
            self.seen = now;
            self.lively = Some(Instant::now());
            self.back = 0;
            cx.notify();
        }
    }

    /// What the program asked the terminal for; nothing asked, when there
    /// is no terminal.
    fn modes(&self) -> Modes {
        terminals::read(&self.which, |terminal| terminal.screen.modes()).unwrap_or_default()
    }

    /// Bytes for the program. Typing shows the screen as it is now, and
    /// the answer is looked for at once.
    fn send(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        if bytes.is_empty() {
            return;
        }
        terminals::send(&self.which, bytes);
        self.lively = Some(Instant::now());
        // The look under way may be waiting its long wait: begin again.
        self.looking = None;
        self.keep_looking(cx);
        if self.back != 0 {
            self.back = 0;
            cx.notify();
        }
    }

    /// Pasted text, wrapped as a paste when the program asked for that.
    fn paste(&mut self, text: &str, cx: &mut Context<Self>) {
        let bytes = sends::paste(text, self.modes().bracketed_paste);
        self.send(&bytes, cx);
    }

    /// The platform put `text` in place of `replaced` (`typing.rs`).
    fn typed(&mut self, replaced: Option<std::ops::Range<usize>>, text: &str, cx: &mut Context<Self>) {
        let bytes = self.composing.typed(replaced, text);
        self.send(&bytes, cx);
        // What was being composed is gone from under the cursor.
        cx.notify();
    }

    /// A press takes the keyboard.
    fn pressed(&mut self, _: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        // A phone shows its keyboard for a tap, not for the focus alone.
        window.request_virtual_keyboard();
        cx.notify();
    }

    /// A key that is no text goes to the program as its bytes; the rest
    /// is left to the platform's text input and to the app (`keys.rs`).
    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (stroke, held) = (&event.keystroke, event.keystroke.modifiers);
        let down = Down { shift: held.shift, alt: held.alt, control: held.control, platform: held.platform };
        match keys::press(&stroke.key, stroke.key_char.as_deref(), down) {
            Press::Sends(key, held) => {
                let bytes = sends::bytes(key, held, &self.modes());
                self.send(&bytes, cx);
                // Ours: nothing else acts on it, and it is not typed as text.
                cx.stop_propagation();
            }
            Press::Pastes => self.paste_what_was_copied(cx),
            Press::Types | Press::NotOurs => {}
        }
    }

    /// The platform's paste key: what the clipboard holds goes to the program.
    #[cfg(not(target_family = "wasm"))]
    fn paste_what_was_copied(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|copied| copied.text()) {
            self.paste(&text, cx);
        }
        cx.stop_propagation();
    }

    /// A page cannot read the clipboard when it likes: the browser does
    /// the paste itself, and hands the text to `typing.rs`. So the key is
    /// left alone here, or the browser would not.
    #[cfg(target_family = "wasm")]
    fn paste_what_was_copied(&mut self, _: &mut Context<Self>) {}

    /// The wheel, a trackpad or a finger goes back through the kept lines. To a program showing
    /// its own screen (vi, a pager), which keeps none, it is arrow keys.
    /// A terminal with neither leaves the wheel to the page.
    fn wheeled(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(height) = self.letters.as_ref().map(|letters| letters.height) else { return };
        let Some((kept, modes)) = terminals::read(&self.which, |terminal| (terminal.screen.scrollback_len(), terminal.screen.modes())) else { return };
        if kept == 0 && !modes.alternate_screen {
            return;
        }
        let moved = event.delta.pixel_delta(height).y;
        let (lines, rest) = grid::whole_lines(self.wheel, moved.into(), height.into());
        self.wheel = rest;
        if modes.alternate_screen {
            let key = if lines > 0 { Key::Up } else { Key::Down };
            let presses = lines.unsigned_abs().min(MOST_ARROWS);
            self.send(&sends::bytes(key, Held::default(), &modes).repeat(presses), cx);
        } else {
            let back = grid::scrolled(self.back, lines, kept);
            if back != self.back {
                self.back = back;
                cx.notify();
            }
        }
        cx.stop_propagation();
    }
}
