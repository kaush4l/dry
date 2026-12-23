//! The terminal's front: what the person sees and types. It reads the
//! lines the person types, asks yes or no with an approver when a call
//! needs it, and prints each step. The app has its own front (buttons and
//! a page) over the same `Host`.
//!
//! ```text
//!   typed line ──► host.say ──► host.until_waiting ──► waits for the person: read the next line
//!                                      ├─► the model writes: its words are printed as they come
//!                                      └─► a call asks: approver ──► host.answer(yes or no) ──► carry on
//! ```

use crate::approver::{Approver, Choice};
use crate::host::{Happened, Host};
use crate::progress::{Progress, printable};
use std::io::Write;

/// Say the words, and run until the reply.
pub fn talk(host: &mut Host, approver: &mut dyn Approver, words: &str) -> Result<(), String> {
    host.say(words)?;
    carry_on(host, approver)
}

/// Do steps until the run waits for the person to say something, asking
/// the approver whenever a call needs a yes or no. When no one is there to
/// answer (the input ended), the run is stopped, and that is the problem.
pub fn carry_on(host: &mut Host, approver: &mut dyn Approver) -> Result<(), String> {
    let mut progress = Progress::default();
    let ended = do_steps(host, approver, &mut progress);
    // A model call that failed in the middle of a line leaves it open: the
    // problem is told on a line of its own.
    print_now(&progress.broke_off());
    ended
}

/// The steps of `carry_on`, with what is shown remembered in `progress`.
fn do_steps(host: &mut Host, approver: &mut dyn Approver, progress: &mut Progress) -> Result<(), String> {
    // (`while let`: go on as long as the run waits for a yes or no to a call.)
    while let Some(call) = host.until_waiting(&mut |happened| print_now(&progress.text(happened)))? {
        let yes = match approver.allows(&call) {
            Choice::Yes => true,
            Choice::No => false,
            Choice::NoOneThere => {
                host.stop()?;
                return Err("No one is there to answer yes or no (the input ended), so the run is stopped.".to_string());
            }
        };
        let happened = host.answer(yes);
        if let Happened::Problem(problem) = happened {
            return Err(problem);
        }
        print_now(&progress.text(&happened));
    }
    Ok(())
}

/// Each line typed is said, and the run goes until it waits again. Ends
/// when the input ends (Ctrl-D). A problem is shown, and the next line is
/// read: the same step is tried again with it.
pub fn converse(host: &mut Host, approver: &mut dyn Approver) -> Result<(), String> {
    loop {
        print_now("> ");
        let mut line = String::new();
        // (`std::io::stdin().read_line`: one line, without holding the input,
        // so the approver can read its answer the same way.)
        let read = std::io::stdin().read_line(&mut line).map_err(|problem| format!("The typed line could not be read: {problem}."))?;
        if read == 0 {
            // The input ended: end the prompt's line, so the shell's own starts clean.
            print_now("\n");
            return Ok(());
        }
        if line.trim().is_empty() {
            continue;
        }
        if let Err(problem) = talk(host, approver, line.trim()) {
            eprintln!("{}", printable(&problem));
        }
    }
}

/// Print at once. (A terminal that was closed cannot be printed to; that is
/// not a reason to stop the run, so the failure is let go.)
fn print_now(text: &str) {
    let mut out = std::io::stdout();
    let _ = out.write_all(text.as_bytes());
    let _ = out.flush();
}
