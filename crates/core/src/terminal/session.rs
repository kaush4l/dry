//! Tests of the whole terminal at once: a session as a shell and a
//! full-screen program would write it, and bytes that mean nothing at all.

use super::{Colour, Modes, Mouse, Screen, Style, Wide, at};

const PROMPT: &str = "\x1b]0;me@box: ~/src\x07\x1b[?2004h\x1b[1;32mme@box\x1b[0m:\x1b[1;34m~/src\x1b[0m$ ";

/// What a shell and its programs write during a short session, a stage at
/// a time: a prompt, a coloured listing, a full-screen program.
pub(super) fn stages() -> Vec<String> {
    vec![
        // The shell: a title, bracketed paste on, a coloured prompt. The
        // person types `ls --color`, which the shell echoes, and presses Enter.
        format!("{PROMPT}ls --color\r\n\x1b[?2004l"),
        // `ls --color`: a folder in bold blue, a program in bold green.
        "\x1b[0m\x1b[01;34mdocs\x1b[0m  \x1b[01;32mrun.sh\x1b[0m\r\nnotes.txt  todo.md\r\n".to_string(),
        format!("{PROMPT}top\r\n\x1b[?2004l"),
        // A full-screen program: its own screen, arrows as application
        // keys, no cursor, everything cleared.
        "\x1b[?1049h\x1b[?1h\x1b[?25l\x1b[H\x1b[2J".to_string(),
        // A heading in inverse, the rest of its line erased.
        "\x1b[1;1H\x1b[7m top - 3 tasks \x1b[0m\x1b[K".to_string(),
        // Lines 2 to 5 scroll; each row is placed by its address.
        "\x1b[2;5r\x1b[2;1Hpid 1 init\x1b[3;1Hpid 2 sh\x1b[4;1Hpid 3 top\x1b[5;1Hpid 4 ls\x1b[6;1H\x1b[7mq:quit\x1b[0m".to_string(),
        // "Where is the cursor?", as a program asks to learn the screen's size.
        "\x1b[6n".to_string(),
        // One more row: a line feed at the bottom of the scrolling part
        // moves only that part up.
        "\x1b[5;1H\npid 5 vi".to_string(),
    ]
}

/// The whole of that session, in order.
fn transcript() -> Vec<u8> {
    stages().concat().into_bytes()
}

/// The same session's end: the program puts everything back and leaves.
pub(super) fn leaving() -> Vec<u8> {
    let mut all = String::from("\x1b[r\x1b[?25h\x1b[?1l\x1b[?1049l");
    all += PROMPT;
    all += "echo done\r\n\x1b[?2004ldone\r\n";
    all += PROMPT;
    all.into_bytes()
}

#[test]
fn a_shell_a_listing_and_a_full_screen_program_leave_the_screen_a_person_expects() {
    let mut screen = Screen::new(30, 6);
    screen.write(&transcript());

    // Inside the full-screen program.
    assert_eq!(screen.text(), " top - 3 tasks\npid 2 sh\npid 3 top\npid 4 ls\npid 5 vi\nq:quit");
    assert_eq!(screen.modes(), Modes { application_cursor_keys: true, alternate_screen: true, ..Modes::default() });
    assert!(!screen.cursor().shown);
    assert!(screen.cell(1, 0).unwrap().style.inverse && !screen.cell(20, 0).unwrap().style.inverse);
    assert_eq!(screen.take_replies(), b"\x1b[6;7R");
    assert_eq!(screen.scrollback_len(), 0);

    screen.write(&leaving());

    // Back in the shell: its screen as it was, then one more command, which
    // pushed the first line off the top.
    assert_eq!(
        screen.text(),
        "docs  run.sh\nnotes.txt  todo.md\nme@box:~/src$ top\nme@box:~/src$ echo done\ndone\nme@box:~/src$"
    );
    assert_eq!(screen.scrollback_len(), 1);
    assert_eq!(screen.scrollback_text(0), "me@box:~/src$ ls --color");
    assert_eq!(at(&screen), (14, 5));
    assert!(screen.cursor().shown);
    assert_eq!(screen.title(), "me@box: ~/src");
    assert_eq!(screen.modes(), Modes { bracketed_paste: true, mouse: Mouse::Off, ..Modes::default() });
    // The listing kept its colours; plain names stayed plain.
    let bold = |ink: u8| Style { bold: true, ink: Colour::Named(ink), ..Style::default() };
    assert_eq!(screen.cell(0, 0).unwrap().style, bold(4));
    assert_eq!(screen.cell(6, 0).unwrap().style, bold(2));
    assert_eq!(screen.cell(0, 1).unwrap().style, Style::default());
    assert_eq!(screen.scrollback_cells(0)[0].style, bold(2));
}

#[test]
fn a_session_cut_into_pieces_anywhere_gives_the_same_screen() {
    let all = [transcript(), leaving()].concat();
    let mut whole = Screen::new(30, 6);
    whole.write(&all);
    for size in [1, 2, 3, 7] {
        let mut pieces = Screen::new(30, 6);
        for piece in all.chunks(size) {
            pieces.write(piece);
        }
        assert_eq!(pieces.text(), whole.text(), "pieces of {size}");
        assert_eq!(pieces.scrollback_text(0), whole.scrollback_text(0));
        assert_eq!((pieces.title(), pieces.cursor()), (whole.title(), whole.cursor()));
        assert_eq!(pieces.take_replies(), b"\x1b[6;7R");
    }
}

/// The next number of a small generator (xorshift): the same numbers every
/// run, so a failure can be found again.
pub(super) fn next(state: &mut u32) -> u32 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    *state
}

/// Bytes a terminal might be sent, about `pieces` of them: mostly parts of
/// control codes, so whole codes with numbers come up; whole letters, wide
/// ones and marks among them; and sometimes anything at all.
pub(super) fn some_bytes(state: &mut u32, pieces: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    for _ in 0..pieces {
        let n = next(state);
        let pick = |from: &[u8]| from[(n >> 8) as usize % from.len()];
        match n % 16 {
            0 | 1 => bytes.push(0x1b),
            2 | 3 => bytes.push(b'['),
            4..=6 => bytes.push(pick(b"0123456789")),
            7 => bytes.push(pick(b";:?>!")),
            8 | 9 => bytes.push(pick(b"ABCDEFGHIJKLMPSTXZ@`abcdefghilmnprsu78()]\\")),
            10 => bytes.push(pick(b"\r\n\x08\t\x0e\x0f\x07")),
            11 | 12 => bytes.extend_from_slice(["世", "😀", "e\u{301}", "界", "a", "Z"][(n >> 8) as usize % 6].as_bytes()),
            // One byte of a letter of several: no letter at all.
            13 => bytes.push(pick("世😀".as_bytes())),
            _ => bytes.push((n >> 8) as u8),
        }
    }
    bytes
}

/// What must hold whatever was written: the cursor is on the grid, every
/// line is exactly as long as the screen is wide, and a wide letter's two
/// halves are side by side.
fn check(screen: &Screen, columns: usize, lines: usize) {
    assert_eq!((screen.columns(), screen.lines()), (columns, lines));
    let cursor = screen.cursor();
    assert!(cursor.column < columns && cursor.line < lines, "{cursor:?} on {columns}x{lines}");
    for line in 0..lines {
        let cells = screen.cells(line);
        assert_eq!(cells.len(), columns);
        for (column, cell) in cells.iter().enumerate() {
            let before = column.checked_sub(1).map(|before| cells[before].wide);
            let after = cells.get(column + 1).map(|after| after.wide);
            match cell.wide {
                Wide::First => assert_eq!(after, Some(Wide::Second), "line {line}, column {column}"),
                Wide::Second => assert_eq!(before, Some(Wide::First), "line {line}, column {column}"),
                Wide::No => {}
            }
        }
    }
    assert!(screen.text().lines().count() <= lines);
}

#[test]
fn no_bytes_at_all_make_it_panic_or_put_the_cursor_off_the_grid() {
    for (columns, lines) in [(1, 1), (1, 5), (5, 1), (2, 2), (7, 3), (80, 24)] {
        for seed in 1..=6u32 {
            let mut state = seed.wrapping_mul(2_654_435_761);
            let mut screen = Screen::with_scrollback(columns, lines, 50);
            for _ in 0..40 {
                screen.write(&some_bytes(&mut state, 100));
                check(&screen, columns, lines);
            }
            assert!(screen.scrollback_len() <= 50);
        }
    }
}

#[test]
fn resizing_in_the_middle_of_anything_keeps_the_screen_whole() {
    let mut state = 7u32;
    let mut screen = Screen::with_scrollback(20, 6, 30);
    for round in 0..300 {
        screen.write(&some_bytes(&mut state, 40));
        let (columns, lines) = match round % 5 {
            0 => (1, 1),
            1 => (next(&mut state) as usize % 40 + 1, next(&mut state) as usize % 12 + 1),
            2 => (0, 0),
            _ => (screen.columns(), screen.lines()),
        };
        screen.resize(columns, lines);
        check(&screen, columns.max(1), lines.max(1));
    }
}
