//! The pump: what moves a session's bytes between its terminal on a
//! machine and its screen in the window. A machine never speaks first
//! (`dry_core::machine`), so somebody has to keep asking; this does.
//!
//! ```text
//!   the machine                      one step                     terminals.rs (the screen)
//!   Ask::Resize ◄── another size than the program was told ◄───── wanted(id)
//!   Ask::Type   ◄── what was typed, in order ◄─────────────────── take_waiting(id)
//!   Ask::Take   ──► what the program wrote ─────────────────────► feed(id, bytes)
//!               ──► it ended, and how ──────────────────────────► end(id), and the pump stops
//! ```
//!
//! `step` is one round of that, on any machine: a test gives it a
//! `MemoryMachine` whose terminal is scripted. `run` is the rounds, one
//! after another, until the program ends or the stop flag is set. It
//! blocks, so it has a thread of its own (`running.rs` starts it).
//!
//! How often. A round that moves nothing takes two locks here and one look
//! at the program: under a millionth of a second on this Mac (0.9 µs
//! measured in a debug build with a real shell, 0.3 µs in a release one).
//! So the cost is in how often the thread wakes, not in what it does:
//!
//! | the terminal | a round | so |
//! |---|---|---|
//! | moved bytes in the last second | every 5 ms | a key's echo is on the screen before the next frame is drawn (16 ms) |
//! | quiet for a second | every 100 ms, or at once when a key is typed | ten rounds a second, as often as the element itself looks at a quiet screen |
//!
//! Ten wakes a second, a few millionths of a second of work in all: a
//! session nobody looks at costs next to nothing. And a quiet pump does
//! not sleep by the clock alone: it waits in
//! `terminals::until_wanted`, which a key, a new size or a stop ends at
//! once. So the first key after a long quiet waits for nothing. What the
//! program writes after a long quiet (a build that prints at last) is on
//! the screen within a tenth of a second, and from then on within 5 ms.
//! The times are the element's own (`terminal/grid.rs`): a second lively,
//! then ten looks a second.
//!
//! Bytes the machine dropped because nobody took them in time (`Took {
//! dropped }`, past a megabyte between two rounds) are not made up for: the
//! screen shows what came after.

use std::time::{Duration, Instant};

use dry_agent::Stop;
use dry_core::machine::{Answer, Ask, Ended, Machine};

use crate::terminals;

/// How long after bytes moved the pump still asks often.
const LIVELY: Duration = Duration::from_secs(1);
/// The wait between two rounds while lively.
const OFTEN: Duration = Duration::from_millis(5);
/// The longest wait between two rounds while quiet.
const SELDOM: Duration = Duration::from_millis(100);

/// One session's pump: which screen, which terminal of the machine, and
/// the size the program was last told.
#[derive(Clone, Debug, PartialEq)]
pub struct Pump {
    /// The session's id: its screen's id in `terminals`.
    pub id: String,
    /// The terminal's number on its machine.
    pub terminal: u32,
    /// The columns and lines the program was last told: the size it was
    /// opened with, then each one passed on.
    told: (usize, usize),
}

/// What one round did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// Nothing was typed and nothing written.
    Quiet,
    /// Bytes moved, or the size was passed on.
    Moved,
    /// The program ended, and how. Its last bytes are on the screen.
    Ended(Ended),
    /// The machine no longer has the terminal: it was closed elsewhere.
    Gone,
}

/// How a pump's rounds ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Finished {
    /// The program ended by itself, and how.
    Ended(Ended),
    /// The stop flag was set: the terminal was closed.
    Stopped,
    /// The terminal was closed elsewhere (the app is quitting).
    Gone,
}

impl Pump {
    /// The pump for the screen `id` and the machine's terminal, opened
    /// with this size.
    pub fn new(id: &str, terminal: u32, size: (usize, usize)) -> Pump {
        Pump { id: id.to_string(), terminal, told: size }
    }
}

/// One round: pass on a new size, then what was typed, then take what the
/// program wrote. A size is passed on once: whether the machine took it or
/// refused it, it is not asked again until the window wants another.
pub fn step(machine: &mut dyn Machine, pump: &mut Pump) -> Step {
    let terminal = pump.terminal;
    let mut moved = false;
    if let Some(wanted) = terminals::wanted(&pump.id).filter(|wanted| *wanted != pump.told) {
        pump.told = wanted;
        machine.answer(Ask::Resize { terminal, columns: cells(wanted.0), lines: cells(wanted.1) });
        moved = true;
    }
    let typed = terminals::take_waiting(&pump.id);
    if !typed.is_empty() {
        // Refused only when the program has just ended: the take says so.
        machine.answer(Ask::Type { terminal, bytes: typed });
        moved = true;
    }
    match machine.answer(Ask::Take { terminal }) {
        Answer::Took { bytes, ended, .. } => {
            if !bytes.is_empty() {
                terminals::feed(&pump.id, &bytes);
                moved = true;
            }
            match ended {
                Some(how) => {
                    terminals::end(&pump.id);
                    Step::Ended(how)
                }
                None if moved => Step::Moved,
                None => Step::Quiet,
            }
        }
        _ => {
            terminals::end(&pump.id);
            Step::Gone
        }
    }
}

/// A screen's count of cells as a machine takes it. (A screen is at most
/// 1000 across, so nothing is cut.)
fn cells(count: usize) -> u16 {
    u16::try_from(count).unwrap_or(u16::MAX)
}

/// How long to wait before the next round, `quiet` after bytes last moved,
/// and whether a key may end the wait early.
pub fn wait(quiet: Duration) -> (Duration, bool) {
    match quiet < LIVELY {
        true => (OFTEN, false),
        false => (SELDOM, true),
    }
}

/// Round after round, until the program ends or `stop` is set. Either way
/// the machine's terminal is closed before this returns. A stop kills the
/// program; the screen is then left to whoever set the flag (by then it
/// may be another program's).
pub fn run(machine: &mut dyn Machine, pump: &mut Pump, stop: &Stop) -> Finished {
    let mut moved_at = Instant::now();
    loop {
        if stop.stopped() {
            machine.answer(Ask::Close { terminal: pump.terminal });
            return Finished::Stopped;
        }
        match step(machine, pump) {
            Step::Quiet => {}
            Step::Moved => moved_at = Instant::now(),
            Step::Ended(how) => {
                // A machine keeps an ended terminal until it is closed, so
                // its last words can be taken: they were, with the end.
                machine.answer(Ask::Close { terminal: pump.terminal });
                return Finished::Ended(how);
            }
            Step::Gone => return Finished::Gone,
        }
        match wait(moved_at.elapsed()) {
            (how_long, false) => std::thread::sleep(how_long),
            (at_most, true) => terminals::until_wanted(&pump.id, pump.told, at_most),
        }
    }
}

// The screens are shared by the whole program, and tests run side by side,
// so each test uses an id no other test has.
#[cfg(test)]
mod tests {
    use super::*;
    use dry_core::engine::MemoryFolder;
    use dry_core::machine::MemoryMachine;

    /// A machine with one scripted terminal open, 80 by 24, a screen of
    /// that size under `id`, and the pump between them.
    fn opened(id: &str) -> (MemoryMachine, Pump) {
        let mut machine = MemoryMachine::holding(MemoryFolder::default()).with_terminals();
        let Answer::Opened { terminal } = machine.answer(Ask::Open { command: vec!["claude".into()], columns: 80, lines: 24, folder: None }) else {
            panic!("not opened");
        };
        terminals::open(id, 80, 24);
        (machine, Pump::new(id, terminal, (80, 24)))
    }

    fn text(id: &str) -> String {
        terminals::read(id, |terminal| terminal.screen.text()).unwrap()
    }

    /// A machine that writes down every ask it is given, then hands it on.
    struct Listening<'a> {
        to: &'a mut MemoryMachine,
        asked: Vec<Ask>,
    }

    impl Machine for Listening<'_> {
        fn answer(&mut self, ask: Ask) -> Answer {
            self.asked.push(ask.clone());
            self.to.answer(ask)
        }
    }

    #[test]
    fn what_the_program_wrote_reaches_the_screen() {
        let (mut machine, mut pump) = opened("pump-wrote");
        assert_eq!(step(&mut machine, &mut pump), Step::Quiet);
        let scripted = machine.terminals.as_mut().unwrap();
        scripted.writes(pump.terminal, b"$ ls\r\n");
        scripted.writes(pump.terminal, b"\x1b[1;34mdocs\x1b[0m");
        assert_eq!(step(&mut machine, &mut pump), Step::Moved);
        assert_eq!(text("pump-wrote"), "$ ls\ndocs");
        // Taken once: the next round has nothing to move.
        assert_eq!(step(&mut machine, &mut pump), Step::Quiet);
        assert_eq!(text("pump-wrote"), "$ ls\ndocs");
        terminals::close("pump-wrote");
    }

    #[test]
    fn what_was_typed_reaches_the_program_in_order() {
        let (mut machine, mut pump) = opened("pump-typed");
        terminals::send("pump-typed", b"ec");
        terminals::send("pump-typed", b"ho");
        assert_eq!(step(&mut machine, &mut pump), Step::Moved);
        terminals::send("pump-typed", b" hi\r");
        assert_eq!(step(&mut machine, &mut pump), Step::Moved);
        assert_eq!(step(&mut machine, &mut pump), Step::Quiet);
        assert_eq!(machine.terminals.as_ref().unwrap().terminal(pump.terminal).unwrap().typed, b"echo hi\r");
        terminals::close("pump-typed");
    }

    #[test]
    fn what_the_screen_answers_a_program_reaches_the_program_too() {
        let (mut machine, mut pump) = opened("pump-answers");
        // "Where is the cursor?": the screen answers, and the next round sends it.
        machine.terminals.as_mut().unwrap().writes(pump.terminal, b"ab\x1b[6n");
        assert_eq!(step(&mut machine, &mut pump), Step::Moved);
        assert_eq!(step(&mut machine, &mut pump), Step::Moved);
        assert_eq!(machine.terminals.as_ref().unwrap().terminal(pump.terminal).unwrap().typed, b"\x1b[1;3R");
        terminals::close("pump-answers");
    }

    #[test]
    fn a_new_size_is_passed_on_once() {
        let (mut machine, mut pump) = opened("pump-sized");
        let mut listening = Listening { to: &mut machine, asked: Vec::new() };
        // The size it was opened with is not told again.
        assert_eq!(step(&mut listening, &mut pump), Step::Quiet);
        terminals::want("pump-sized", 100, 30);
        assert_eq!(step(&mut listening, &mut pump), Step::Moved);
        assert_eq!(step(&mut listening, &mut pump), Step::Quiet);
        assert_eq!(step(&mut listening, &mut pump), Step::Quiet);
        let resizes: Vec<&Ask> = listening.asked.iter().filter(|ask| matches!(ask, Ask::Resize { .. })).collect();
        assert_eq!(resizes, [&Ask::Resize { terminal: pump.terminal, columns: 100, lines: 30 }]);
        let scripted = machine.terminals.as_ref().unwrap().terminal(pump.terminal).unwrap();
        assert_eq!((scripted.columns, scripted.lines), (100, 30));
        terminals::close("pump-sized");
    }

    #[test]
    fn an_end_is_told_with_how_and_the_pump_stops() {
        let (mut machine, mut pump) = opened("pump-ended");
        let scripted = machine.terminals.as_mut().unwrap();
        scripted.writes(pump.terminal, b"bye\r\n");
        scripted.ends(pump.terminal, Ended::Code(3));
        // The rounds end by themselves, with how the program ended.
        assert_eq!(run(&mut machine, &mut pump, &Stop::new()), Finished::Ended(Ended::Code(3)));
        // Its last words are on the screen, which takes no more typing.
        assert_eq!(text("pump-ended"), "bye");
        assert!(terminals::ended("pump-ended"));
        assert!(!terminals::send("pump-ended", b"x"));
        // The machine keeps nothing of it.
        assert_eq!(machine.answer(Ask::Terminals), Answer::Terminals { terminals: vec![] });
        terminals::close("pump-ended");
    }

    #[test]
    fn a_stop_closes_the_terminal() {
        let (mut machine, mut pump) = opened("pump-stopped");
        let stop = Stop::new();
        stop.stop();
        assert_eq!(run(&mut machine, &mut pump, &stop), Finished::Stopped);
        assert!(machine.terminals.as_ref().unwrap().terminal(pump.terminal).is_none(), "the machine has it no more");
        assert_eq!(machine.answer(Ask::Terminals), Answer::Terminals { terminals: vec![] });
        terminals::close("pump-stopped");
    }

    #[test]
    fn a_stop_set_from_another_thread_ends_a_quiet_pump_soon() {
        let (mut machine, mut pump) = opened("pump-stopped-later");
        let stop = Stop::new();
        let button = stop.clone();
        let pressing = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            button.stop();
            // As `running.rs` does: the screen is ended, which wakes the pump.
            terminals::end("pump-stopped-later");
        });
        let began = Instant::now();
        assert_eq!(run(&mut machine, &mut pump, &stop), Finished::Stopped);
        pressing.join().unwrap();
        assert!(began.elapsed() < Duration::from_secs(2), "{:?}", began.elapsed());
        terminals::close("pump-stopped-later");
    }

    #[test]
    fn a_terminal_closed_elsewhere_ends_the_pump() {
        let (mut machine, mut pump) = opened("pump-gone");
        assert_eq!(machine.answer(Ask::Close { terminal: pump.terminal }), Answer::Closed);
        assert_eq!(run(&mut machine, &mut pump, &Stop::new()), Finished::Gone);
        assert!(terminals::ended("pump-gone"));
        terminals::close("pump-gone");
    }

    #[test]
    fn a_lively_terminal_is_asked_often_and_a_quiet_one_seldom_or_at_a_key() {
        assert_eq!(wait(Duration::ZERO), (Duration::from_millis(5), false));
        assert_eq!(wait(Duration::from_millis(999)), (Duration::from_millis(5), false));
        assert_eq!(wait(Duration::from_secs(1)), (Duration::from_millis(100), true));
        assert_eq!(wait(Duration::from_secs(3600)), (Duration::from_millis(100), true));
    }
}
