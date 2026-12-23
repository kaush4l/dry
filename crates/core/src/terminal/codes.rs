//! Which control code means which change to the screen.
//!
//! The `vte` crate reads the bytes and finds where each code starts and
//! ends (it is the parser Alacritty uses). It gives no meaning to them:
//! for each one it calls a method here, and that method calls the `Screen`
//! method the code stands for.
//!
//! ```text
//!   bytes         vte calls               what it is                     here
//!   a             print('a')              a letter                       put it
//!   \r \n \t      execute(byte)           a control byte                 move the cursor
//!   BEL           execute(0x07)           the bell                       count it
//!   ESC [ 2 ; 5 H csi_dispatch([2,5],'H') a control sequence, numbered   place the cursor
//!   ESC [ ? 25 l  csi_dispatch(.., "?")   one of the terminal's own      hide the cursor
//!   ESC 7         esc_dispatch('7')       a short escape                 save the cursor
//!   ESC ] 0;t BEL osc_dispatch(["0","t"]) a string for the terminal      the title
//!   ESC P .. ESC \                        a string for a device          skipped
//! ```
//!
//! A code this terminal does not know calls nothing: it is read to its end
//! and left out, so it never shows as letters.

use super::screen::{Charset, Mouse, Screen};
use super::sgr;
use vte::{Params, Perform};

/// The screen, while it takes in what a program wrote.
// (A wrapper, so the parser's `Perform` trait is on a type only this module
// knows: nothing outside can call a screen's `print`.)
pub(super) struct Taking<'a>(pub(super) &'a mut Screen);

impl Perform for Taking<'_> {
    fn print(&mut self, letter: char) {
        self.0.print(letter);
    }

    /// A control byte: one below the space.
    fn execute(&mut self, byte: u8) {
        let screen = &mut *self.0;
        match byte {
            0x08 => screen.backspace(),
            0x09 => screen.tab(1),
            // Line feed, and vertical tab and form feed, which xterm takes as one.
            0x0a..=0x0c => screen.line_feed(),
            0x0d => screen.carriage_return(),
            // Shift out, shift in: use the second set of letters, or the first.
            0x0e => screen.shifted = true,
            0x0f => screen.shifted = false,
            // The bell: counted, and nothing else. (The parser gives the
            // BEL that ends a string to `osc_dispatch`, never here.)
            0x07 => screen.bells = screen.bells.saturating_add(1),
            _ => {} // the rest
        }
    }

    /// `ESC` and one letter, sometimes with a mark between.
    fn esc_dispatch(&mut self, intermediates: &[u8], ignore: bool, byte: u8) {
        if ignore {
            return;
        }
        let screen = &mut *self.0;
        match (intermediates, byte) {
            ([], b'7') => screen.save_cursor(),
            ([], b'8') => screen.restore_cursor(),
            ([], b'D') => screen.line_feed(),
            ([], b'E') => {
                screen.carriage_return();
                screen.line_feed();
            }
            ([], b'H') => screen.tabs[screen.column] = true,
            ([], b'M') => screen.reverse_line_feed(),
            ([], b'c') => screen.reset(),
            // Choose what the first, or the second, set of letters is: `0`
            // is the line-drawing one.
            ([b'('], set) => screen.charsets[0] = charset(set),
            ([b')'], set) => screen.charsets[1] = charset(set),
            _ => {}
        }
    }

    /// `ESC [`, numbers, and a letter: most of what a program sends.
    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: char) {
        if ignore {
            return;
        }
        let screen = &mut *self.0;
        // The number at a place, or `otherwise` when it is missing or 0
        // (a count of nothing means one; a line 0 means line 1).
        let number = |at: usize, otherwise: usize| match params.iter().nth(at).and_then(|param| param.first().copied()) {
            None | Some(0) => otherwise,
            Some(number) => usize::from(number),
        };
        match (intermediates, action) {
            ([], 'A') => screen.up(number(0, 1)),
            ([], 'B' | 'e') => screen.down(number(0, 1)),
            ([], 'C' | 'a') => screen.right(number(0, 1)),
            ([], 'D') => screen.left(number(0, 1)),
            ([], 'E') => {
                screen.down(number(0, 1));
                screen.carriage_return();
            }
            ([], 'F') => {
                screen.up(number(0, 1));
                screen.carriage_return();
            }
            ([], 'G' | '`') => screen.go_to_column(number(0, 1) - 1),
            ([], 'd') => screen.go_to_line(number(0, 1) - 1),
            ([], 'H' | 'f') => {
                screen.go_to_line(number(0, 1) - 1);
                screen.go_to_column(number(1, 1) - 1);
            }
            ([], 'I') => screen.tab(number(0, 1)),
            ([], 'Z') => screen.back_tab(number(0, 1)),
            ([] | [b'?'], 'J') => screen.erase_in_display(number(0, 0)),
            ([] | [b'?'], 'K') => screen.erase_in_line(number(0, 0)),
            ([], 'X') => screen.erase_letters(number(0, 1)),
            ([], '@') => screen.insert_blanks(number(0, 1)),
            ([], 'P') => screen.delete_letters(number(0, 1)),
            ([], 'L') => screen.insert_lines(number(0, 1)),
            ([], 'M') => screen.delete_lines(number(0, 1)),
            ([], 'S') => screen.scroll_up(number(0, 1)),
            // (With more numbers, `T` is an old way to ask for the mouse.)
            ([], 'T') if params.len() <= 1 => screen.scroll_down(number(0, 1)),
            ([], 'b') => {
                if let Some(letter) = screen.last_letter {
                    for _ in 0..number(0, 1) {
                        screen.put(letter);
                    }
                }
            }
            ([], 'g') => match number(0, 0) {
                0 => screen.tabs[screen.column] = false,
                3 => screen.tabs.fill(false),
                _ => {}
            },
            ([], 'r') => {
                // The scrolling part, from one line to another. One that
                // is not at least two lines is left out, as xterm does.
                let (top, bottom) = (number(0, 1), number(1, screen.lines).min(screen.lines));
                if top < bottom {
                    (screen.top, screen.bottom) = (top - 1, bottom - 1);
                    screen.go_to_column(0);
                    screen.go_to_line(0);
                }
            }
            // (With numbers, `s` sets left and right margins, which this
            // terminal does not have. With a mark, `u` belongs to a newer
            // keyboard protocol: the `[]` leaves those out.)
            ([], 's') if params.len() <= 1 => screen.save_cursor(),
            ([], 'u') => screen.restore_cursor(),
            ([], 'm') => sgr::apply(&mut screen.style, params),
            ([], 'h' | 'l') => {
                for param in params {
                    if param[0] == 4 {
                        screen.insert = action == 'h';
                    }
                }
            }
            ([b'?'], 'h' | 'l') => {
                for param in params {
                    own_mode(screen, param[0], action == 'h');
                }
            }
            // Questions. The answers go back to the program as if typed.
            ([], 'n') => match number(0, 0) {
                // "Are you there?" "Yes."
                5 => screen.replies.extend_from_slice(b"\x1b[0n"),
                // "Where is the cursor?" Its line and column, from 1.
                6 => {
                    let line = if screen.origin { screen.line.saturating_sub(screen.top) } else { screen.line };
                    screen.replies.extend_from_slice(format!("\x1b[{};{}R", line + 1, screen.column + 1).as_bytes());
                }
                _ => {}
            },
            // "What are you?" A VT100 with the advanced video option: the
            // plainest answer, which promises nothing this terminal lacks.
            ([], 'c') if number(0, 0) == 0 => screen.replies.extend_from_slice(b"\x1b[?1;2c"),
            // A soft reset: the modes as at first, the letters left alone.
            ([b'!'], 'p') => {
                screen.cursor_shown = true;
                screen.origin = false;
                screen.autowrap = true;
                screen.insert = false;
                screen.pending_wrap = false;
                (screen.top, screen.bottom) = (0, screen.lines - 1);
                screen.style = Default::default();
                screen.saved = None;
                screen.charsets = Default::default();
                screen.shifted = false;
                screen.modes.application_cursor_keys = false;
            }
            _ => {}
        }
    }

    /// `ESC ]`, a number, and words: a string for the terminal itself.
    /// 0 and 2 name the window. The rest (links, the clipboard, colour
    /// questions) are read to their end and left out.
    fn osc_dispatch(&mut self, params: &[&[u8]], _ended_by_bell: bool) {
        let [kind, words @ ..] = params else { return };
        if !matches!(*kind, b"0" | b"2") || words.is_empty() {
            return;
        }
        // The words were cut at each `;`, which a title may hold.
        let title: String = String::from_utf8_lossy(&words.join(&b';')).chars().filter(|letter| !letter.is_control()).collect();
        if title != self.0.title {
            self.0.title = title;
            self.0.touch_else();
        }
    }

    // A string for a device (`ESC P`), and the ones for an application
    // (`ESC _`), private use (`ESC ^`) and "start of string" (`ESC X`): the
    // parser reads each to its end, and with no method for them here,
    // nothing comes of it.
}

/// The set of letters a program chose by this byte.
fn charset(byte: u8) -> Charset {
    if byte == b'0' { Charset::Drawing } else { Charset::Plain }
}

/// Turn one of the terminal's own modes (`ESC [ ? number h` or `l`) on or off.
fn own_mode(screen: &mut Screen, mode: u16, on: bool) {
    match mode {
        1 => screen.modes.application_cursor_keys = on,
        6 => {
            screen.origin = on;
            screen.go_to_column(0);
            screen.go_to_line(0);
        }
        7 => {
            screen.autowrap = on;
            screen.pending_wrap &= on;
        }
        25 => screen.cursor_shown = on,
        // A program's own screen. The two older codes switch and nothing more.
        47 | 1047 => {
            screen.show_alternate(on);
        }
        1048 if on => screen.save_cursor(),
        1048 => screen.restore_cursor(),
        // The one programs use now also keeps the shell's cursor, starts
        // from an empty screen, and puts the cursor back on leaving. (Only
        // on really leaving: a program that says "leave" without having
        // entered must not send the shell's cursor home.)
        1049 if on => {
            if screen.aside.is_none() {
                screen.save_cursor();
            }
            screen.show_alternate(true);
            screen.erase_in_display(2);
        }
        1049 => {
            if screen.show_alternate(false) {
                screen.restore_cursor();
            }
        }
        9 | 1000 => screen.modes.mouse = if on { Mouse::Clicks } else { Mouse::Off },
        1002 => screen.modes.mouse = if on { Mouse::Drags } else { Mouse::Off },
        1003 => screen.modes.mouse = if on { Mouse::Moves } else { Mouse::Off },
        1004 => screen.modes.focus_reporting = on,
        1006 => screen.modes.mouse_sgr = on,
        2004 => screen.modes.bracketed_paste = on,
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Colour, Modes, Mouse, Screen, Style, at, wrote};

    /// A screen of five lines, each holding its own number, after `more`.
    fn five(more: &str) -> Screen {
        wrote(5, 5, &format!("1\r\n2\r\n3\r\n4\r\n5{more}"))
    }

    // ---- moving the cursor ----

    #[test]
    fn the_cursor_moves_by_a_count_and_stops_at_the_edges() {
        let mut screen = wrote(10, 5, "\x1b[3;4H");
        let mut after = |code: &str| {
            screen.write(code.as_bytes());
            at(&screen)
        };
        assert_eq!(after(""), (3, 2));
        assert_eq!(after("\x1b[A"), (3, 1));
        assert_eq!(after("\x1b[2B"), (3, 3));
        assert_eq!(after("\x1b[3C"), (6, 3));
        assert_eq!(after("\x1b[D"), (5, 3));
        assert_eq!(after("\x1b[0D"), (4, 3), "a count of nothing is one");
        assert_eq!(after("\x1b[99A"), (4, 0));
        assert_eq!(after("\x1b[99B"), (4, 4));
        assert_eq!(after("\x1b[99C"), (9, 4));
        assert_eq!(after("\x1b[99D"), (0, 4));
        // The same by their other names.
        assert_eq!(after("\x1b[3a"), (3, 4));
        assert_eq!(after("\x1b[99A\x1b[2e"), (3, 2));
    }

    #[test]
    fn the_cursor_is_placed_by_line_and_column_counted_from_one() {
        assert_eq!(at(&wrote(10, 5, "abc\x1b[H")), (0, 0));
        assert_eq!(at(&wrote(10, 5, "\x1b[2;3f")), (2, 1));
        assert_eq!(at(&wrote(10, 5, "\x1b[99;99H")), (9, 4));
        assert_eq!(at(&wrote(10, 5, "\x1b[;4H")), (3, 0));
        assert_eq!(at(&wrote(10, 5, "\x1b[3H")), (0, 2));
        assert_eq!(at(&wrote(10, 5, "abc\x1b[0;0H")), (0, 0));
    }

    #[test]
    fn the_cursor_goes_to_a_column_a_line_or_the_start_of_a_line_near_by() {
        assert_eq!(at(&wrote(10, 5, "\x1b[3;4H\x1b[7G")), (6, 2));
        assert_eq!(at(&wrote(10, 5, "\x1b[3;4H\x1b[7`")), (6, 2));
        assert_eq!(at(&wrote(10, 5, "\x1b[3;4H\x1b[2d")), (3, 1));
        assert_eq!(at(&wrote(10, 5, "\x1b[3;4H\x1b[2E")), (0, 4));
        assert_eq!(at(&wrote(10, 5, "\x1b[3;4H\x1b[F")), (0, 1));
        assert_eq!(at(&wrote(10, 5, "\x1b[99G\x1b[99d")), (9, 4));
    }

    #[test]
    fn moving_the_cursor_forgets_a_wrap_that_was_waiting() {
        assert_eq!(wrote(3, 2, "abc\x1b[Dx").text(), "axc");
        assert_eq!(wrote(3, 2, "abc\x1b[1;3Hx").text(), "abx");
        assert_eq!(wrote(3, 2, "abc\rx").text(), "xbc");
    }

    // ---- the scrolling part ----

    #[test]
    fn a_line_feed_at_the_bottom_of_the_scrolling_part_moves_only_that_part() {
        let screen = five("\x1b[2;4r\x1b[4;1H\n");
        assert_eq!((screen.text(), at(&screen)), ("1\n3\n4\n\n5".to_string(), (0, 3)));
        assert_eq!(screen.scrollback_len(), 0, "a part that does not start at the top keeps nothing");
    }

    #[test]
    fn setting_the_scrolling_part_sends_the_cursor_home() {
        assert_eq!(at(&five("\x1b[2;4r")), (0, 0));
        // Without numbers it is the whole screen again.
        let screen = five("\x1b[2;4r\x1b[r\x1b[5;1H\n");
        assert_eq!((screen.text(), screen.scrollback_len()), ("2\n3\n4\n5".to_string(), 1));
    }

    #[test]
    fn a_scrolling_part_that_makes_no_sense_is_left_out() {
        for code in ["\x1b[4;2r", "\x1b[3;3r", "\x1b[9;12r"] {
            let screen = five(&format!("{code}\n"));
            assert_eq!(screen.text(), "2\n3\n4\n5", "{code:?}");
        }
        // A bottom past the last line is the last line.
        assert_eq!(five("\x1b[2;99r\x1b[5;1H\n").text(), "1\n3\n4\n5");
    }

    #[test]
    fn the_scrolling_part_scrolls_up_and_down_by_a_count() {
        assert_eq!(five("\x1b[2;4r\x1b[S").text(), "1\n3\n4\n\n5");
        assert_eq!(five("\x1b[2;4r\x1b[T").text(), "1\n\n2\n3\n5");
        assert_eq!(five("\x1b[2;4r\x1b[99S").text(), "1\n\n\n\n5");
        assert_eq!(five("\x1b[2T").text(), "\n\n1\n2\n3");
    }

    #[test]
    fn scrolling_the_whole_shell_screen_up_keeps_the_lines_that_leave() {
        let screen = wrote(5, 3, "a\r\nb\r\nc\x1b[2S");
        assert_eq!((screen.text(), screen.scrollback_len()), ("c".to_string(), 2));
        assert_eq!((screen.scrollback_text(0), screen.scrollback_text(1)), ("a".to_string(), "b".to_string()));
    }

    #[test]
    fn index_reverse_index_and_next_line_move_or_scroll() {
        let screen = wrote(5, 3, "ab\x1bDc\x1bEd");
        assert_eq!(screen.text(), "ab\n  c\nd");
        // Reverse index at the top of the scrolling part moves it down.
        let scrolled = five("\x1b[2;4r\x1b[2;3H\x1bM");
        assert_eq!((scrolled.text(), at(&scrolled)), ("1\n\n2\n3\n5".to_string(), (2, 1)));
        // Anywhere else it is one line up.
        assert_eq!(at(&five("\x1b[3;3H\x1bM")), (2, 1));
        // Index at the bottom scrolls, as a line feed does.
        assert_eq!(five("\x1bD").text(), "2\n3\n4\n5");
    }

    #[test]
    fn inside_the_scrolling_part_the_cursor_stops_at_its_edges() {
        assert_eq!(at(&five("\x1b[2;4r\x1b[3;1H\x1b[9A")), (0, 1));
        assert_eq!(at(&five("\x1b[2;4r\x1b[3;1H\x1b[9B")), (0, 3));
        // From outside it, it goes on to the screen's edge.
        assert_eq!(at(&five("\x1b[2;4r\x1b[5;1H\x1b[9B")), (0, 4));
        assert_eq!(at(&five("\x1b[2;4r\x1b[1;1H\x1b[9A")), (0, 0));
    }

    #[test]
    fn in_origin_mode_lines_are_counted_from_the_scrolling_part() {
        let mut screen = five("\x1b[2;4r\x1b[?6h");
        assert_eq!(at(&screen), (0, 1));
        screen.write(b"\x1b[2;2H");
        assert_eq!(at(&screen), (1, 2));
        screen.write(b"\x1b[6n");
        assert_eq!(screen.take_replies(), b"\x1b[2;2R");
        screen.write(b"\x1b[99;1H");
        assert_eq!(at(&screen), (0, 3));
        screen.write(b"\x1b[1d");
        assert_eq!(at(&screen), (0, 1));
        screen.write(b"\x1b[?6l");
        assert_eq!(at(&screen), (0, 0));
    }

    // ---- keeping the cursor ----

    #[test]
    fn a_saved_cursor_comes_back_with_its_colours() {
        let screen = wrote(10, 5, "\x1b[2;3H\x1b[31m\x1b7\x1b[H\x1b[0m\x1b8x");
        assert_eq!(at(&screen), (3, 1));
        assert_eq!(screen.cell(2, 1).unwrap().style.ink, Colour::Named(1));
        assert_eq!(at(&wrote(10, 5, "\x1b[2;3H\x1b[s\x1b[H\x1b[u")), (2, 1));
        // With nothing saved, it goes home.
        assert_eq!(at(&wrote(10, 5, "\x1b[2;3H\x1b8")), (0, 0));
        // The same pair as a mode.
        assert_eq!(at(&wrote(10, 5, "\x1b[2;3H\x1b[?1048h\x1b[H\x1b[?1048l")), (2, 1));
    }

    #[test]
    fn codes_that_only_look_like_save_and_restore_are_left_alone() {
        // A newer keyboard protocol: `CSI > 1 u` turns it on, `CSI ? u` asks about it.
        assert_eq!(at(&wrote(10, 5, "\x1b[2;3H\x1b[>1u\x1b[?u\x1b[<u")), (2, 1));
        // Left and right margins, which this terminal does not have.
        assert_eq!(at(&wrote(10, 5, "\x1b[s\x1b[2;3H\x1b[1;5s\x1b[H\x1b[u")), (0, 0));
    }

    // ---- a program's own screen ----

    #[test]
    fn a_program_gets_its_own_screen_and_the_shell_screen_comes_back() {
        let mut screen = wrote(10, 3, "main\x1b[?1049h");
        assert!(screen.modes().alternate_screen);
        assert_eq!((screen.text(), at(&screen)), (String::new(), (4, 0)));
        screen.write(b"\x1b[2;2Halt");
        assert_eq!(screen.text(), "\n alt");
        screen.write(b"\x1b[?1049l");
        assert!(!screen.modes().alternate_screen);
        assert_eq!((screen.text(), at(&screen)), ("main".to_string(), (4, 0)));
        // Entering again finds it empty.
        screen.write(b"\x1b[?1049h");
        assert_eq!(screen.text(), "");
    }

    #[test]
    fn the_older_own_screen_codes_leave_the_cursor_where_the_program_left_it() {
        for mode in ["47", "1047"] {
            let screen = wrote(10, 3, &format!("main\x1b[?{mode}h\x1b[2;1Halt\x1b[?{mode}l"));
            assert_eq!((screen.text(), at(&screen)), ("main".to_string(), (3, 1)), "{mode}");
        }
    }

    #[test]
    fn a_program_s_own_screen_keeps_no_lines_and_has_its_own_scrolling_part() {
        let screen = wrote(5, 2, "\x1b[?1049ha\r\nb\r\nc\r\nd");
        assert_eq!((screen.text(), screen.scrollback_len()), ("c\nd".to_string(), 0));
        // The shell's scrolling part, lines 1 and 2, is still there afterwards.
        let back = wrote(5, 4, "a\r\nb\r\nc\r\nd\x1b[1;2r\x1b[?1049hx\r\n\n\n\n\n\x1b[?1049l\x1b[2;1H\n");
        assert_eq!((back.text(), back.scrollback_text(0)), ("b\n\nc\nd".to_string(), "a".to_string()));
    }

    #[test]
    fn leaving_a_screen_never_entered_changes_nothing() {
        let screen = wrote(10, 3, "ab\x1b[?1049l\x1b[?47l");
        assert_eq!((screen.text(), at(&screen)), ("ab".to_string(), (2, 0)));
    }

    // ---- modes ----

    #[test]
    fn the_cursor_can_be_hidden_and_shown() {
        let mut screen = wrote(10, 3, "\x1b[?25l");
        assert!(!screen.cursor().shown);
        screen.write(b"\x1b[?25h");
        assert!(screen.cursor().shown);
    }

    #[test]
    fn a_host_can_read_the_modes_a_program_asked_for() {
        let modes = |code: &str| wrote(10, 3, code).modes();
        assert_eq!(modes("\x1b[?1h"), Modes { application_cursor_keys: true, ..Modes::default() });
        assert_eq!(modes("\x1b[?1h\x1b[?1l"), Modes::default());
        assert_eq!(modes("\x1b[?2004h"), Modes { bracketed_paste: true, ..Modes::default() });
        assert_eq!(modes("\x1b[?1004h"), Modes { focus_reporting: true, ..Modes::default() });
        assert_eq!(modes("\x1b[?1000h").mouse, Mouse::Clicks);
        assert_eq!(modes("\x1b[?1002h").mouse, Mouse::Drags);
        assert_eq!(modes("\x1b[?1003h").mouse, Mouse::Moves);
        assert_eq!(modes("\x1b[?1003h\x1b[?1003l").mouse, Mouse::Off);
        // Several in one code, as programs send them.
        assert_eq!(modes("\x1b[?1000;1006;2004h"), Modes { mouse: Mouse::Clicks, mouse_sgr: true, bracketed_paste: true, ..Modes::default() });
    }

    #[test]
    fn a_full_reset_starts_again_and_keeps_only_the_title() {
        let screen = wrote(5, 3, "a\r\nb\r\nc\r\nd\x1b[31m\x1b[?1h\x1b[?25l\x1b[2;3r\x1b[?1049h\x1b]2;t\x07\x1bcx");
        assert_eq!((screen.text(), at(&screen), screen.scrollback_len()), ("x".to_string(), (1, 0), 0));
        assert_eq!((screen.modes(), screen.cursor().shown, screen.title()), (Modes::default(), true, "t"));
        assert_eq!(screen.cell(0, 0).unwrap().style, Style::default());
    }

    #[test]
    fn a_soft_reset_puts_the_modes_back_and_leaves_the_letters() {
        let screen = five("\x1b[?25l\x1b[?6h\x1b[2;3r\x1b[31m\x1b[4h\x1b[!p\x1b[3;1Hx\x1b[5;1H\n");
        assert!(screen.cursor().shown);
        assert_eq!(screen.text(), "2\nx\n4\n5");
        assert_eq!(screen.cell(0, 1).unwrap().style, Style::default());
    }

    // ---- answers ----

    #[test]
    fn a_program_that_asks_is_answered() {
        let asked = |code: &str| wrote(10, 5, code).take_replies();
        assert_eq!(asked("\x1b[5n"), b"\x1b[0n");
        assert_eq!(asked("\x1b[3;5H\x1b[6n"), b"\x1b[3;5R");
        assert_eq!(asked("\x1b[c"), b"\x1b[?1;2c");
        assert_eq!(asked("\x1b[0c"), b"\x1b[?1;2c");
        assert_eq!(asked("\x1b[5n\x1b[c"), b"\x1b[0n\x1b[?1;2c", "in the order asked");
        // Questions this terminal does not answer.
        assert_eq!(asked("\x1b[>c\x1b[=c\x1b[1c\x1b[?6n\x1b[?u\x1b[?2026$p"), b"");
    }

    #[test]
    fn answers_are_taken_once() {
        let mut screen = wrote(10, 5, "\x1b[5n");
        assert_eq!(screen.take_replies(), b"\x1b[0n");
        assert_eq!(screen.take_replies(), b"");
    }

    #[test]
    fn the_cursor_reported_after_a_full_line_is_on_the_last_column() {
        assert_eq!(wrote(3, 1, "abc\x1b[6n").take_replies(), b"\x1b[1;3R");
    }

    // ---- strings ----

    #[test]
    fn a_program_names_the_window() {
        let ended_by_bell = wrote(10, 2, "\x1b]0;hello\x07x");
        assert_eq!((ended_by_bell.title(), ended_by_bell.text()), ("hello", "x".to_string()));
        assert_eq!(wrote(10, 2, "\x1b]2;a;b\x1b\\").title(), "a;b");
        assert_eq!(wrote(10, 2, "\x1b]2;caf\u{e9} \u{4e16}\x07").title(), "caf\u{e9} \u{4e16}");
        // The icon's name is not the window's.
        assert_eq!(wrote(10, 2, "\x1b]2;one\x07\x1b]1;two\x07").title(), "one");
        assert_eq!(wrote(10, 2, "\x1b]2;one\x07\x1b]2;\x07").title(), "");
    }

    // ---- the bell ----

    #[test]
    fn a_bell_is_counted_each_time_it_rings_and_shows_nothing() {
        let mut screen = wrote(10, 2, "a\x07b");
        assert_eq!((screen.bells(), screen.text()), (1, "ab".to_string()));
        screen.write(b"\x07\x07");
        assert_eq!(screen.bells(), 3);
        // A screen nobody rang says none.
        assert_eq!(wrote(10, 2, "quiet").bells(), 0);
    }

    #[test]
    fn the_byte_that_ends_a_title_or_another_string_is_not_a_bell() {
        // The same byte, 0x07, ends a string for the terminal: there it rings nothing.
        assert_eq!(wrote(10, 2, "\x1b]0;hello\x07x").bells(), 0);
        assert_eq!(wrote(10, 2, "\x1b]2;one\x07\x1b]52;c;aGVsbG8=\x07\x1b]11;?\x07").bells(), 0);
        // A title, then a bell of its own after it.
        assert_eq!(wrote(10, 2, "\x1b]0;claude\x07\x07").bells(), 1);
        // The title's end arrives in a later write: still no bell.
        let mut split = wrote(10, 2, "\x1b]0;hel");
        split.write(b"lo\x07");
        assert_eq!((split.bells(), split.title()), (0, "hello"));
    }

    #[test]
    fn the_count_of_bells_goes_on_through_a_full_reset() {
        // It is only ever compared with an earlier count, so it never goes back.
        assert_eq!(wrote(10, 2, "\x07\x1bc\x07").bells(), 2);
    }

    #[test]
    fn strings_it_does_not_know_are_skipped_and_leave_nothing_on_the_screen() {
        // A link, the clipboard, a colour question: each an OSC.
        let mut screen = wrote(20, 2, "\x1b]8;;http://x\x1b\\link\x1b]8;;\x1b\\ \x1b]52;c;aGVsbG8=\x07ok\x1b]11;?\x07");
        assert_eq!((screen.text(), screen.title()), ("link ok".to_string(), ""));
        assert_eq!(screen.take_replies(), b"");
        // A device control string, an application command, a private message, a start of string.
        assert_eq!(wrote(20, 2, "a\x1bP1$r0m\x1b\\b\x1b_Gf=100;AAAA\x1b\\c\x1b^pm\x1b\\d\x1bXsos\x1b\\e").text(), "abcde");
        // One far longer than the parser keeps.
        let long = format!("a\x1b]52;c;{}\x07b\x1bP{}\x1b\\c", "A".repeat(5000), "q".repeat(5000));
        assert_eq!(wrote(20, 2, &long).text(), "abc");
    }

    #[test]
    fn codes_it_does_not_know_are_left_out() {
        let screen = wrote(20, 2, "a\x1b[?2026h\x1b[>4;2m\x1b[=1c\x1b[5 q\x1b[?12h\x1b[1;2;3;4tb\x1b=\x1b>\x1b#8\x1b(Ac");
        assert_eq!(screen.text(), "abc");
        assert_eq!(screen.cell(1, 0).unwrap().style, Style::default(), "`CSI > 4 ; 2 m` is not underline and dim");
    }

    #[test]
    fn a_code_or_a_letter_may_arrive_in_pieces() {
        let mut screen = Screen::new(10, 2);
        for piece in [&b"\x1b"[..], b"[3", b"1", b"mx", b"\xc3", b"\xa9", b"\xf0\x9f", b"\x98", b"\x80", b"\x1b]2;ti", b"tle\x1b", b"\\"] {
            screen.write(piece);
        }
        assert_eq!((screen.text(), screen.title()), ("x\u{e9}\u{1f600}".to_string(), "title"));
        assert_eq!(screen.cell(0, 0).unwrap().style.ink, Colour::Named(1));
    }

    #[test]
    fn bytes_that_are_no_letter_show_as_the_replacement_letter() {
        assert_eq!(wrote(10, 1, "a").text(), "a");
        let mut screen = Screen::new(10, 1);
        screen.write(b"a\xffb");
        assert_eq!(screen.text(), "a\u{fffd}b");
    }
}
