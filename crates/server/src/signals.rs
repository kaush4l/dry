//! Signals: a word when the system asks the program to stop. For a host
//! with no window (`dry serve`), which nobody can close: Ctrl-C in its
//! terminal, `kill`, or the terminal going away must end it cleanly, its
//! terminals closed and its jobs stopped, not cut it off.
//!
//! ```text
//!   Ctrl-C (interrupt) ─┐
//!   kill (terminate) ───┼─► a thread of its own, waiting ──► told()   once
//!   the terminal closed │
//!   (hang-up) ──────────┘   or, for a host that left its terminal behind: passed over
//! ```
//!
//! Why it is here, in the server's crate: waiting for a signal safely
//! needs an event loop that the system can wake, and the server's (actix,
//! on tokio) is the one this program already has. It gives signals as a
//! stream to await, so nothing here is code the compiler cannot check.
//! The thread started here has a small loop of its own, apart from the
//! server's: a server is stopped and started again when its port changes,
//! and the wait must outlast it.
//!
//! Once a signal is waited for, the system no longer ends the program for
//! it: from then on stopping is the program's own to do, in `told`.
//!
//! Windows has no such signals but Ctrl-C, so there that is the one waited for.

use actix_web::rt::System;
#[cfg(unix)]
use actix_web::rt::signal::unix::{SignalKind, signal};
#[cfg(unix)]
use futures_util::future::{Either, select};
#[cfg(unix)]
use std::pin::pin;
use std::sync::mpsc::{Sender, channel};
use std::thread;

/// What the terminal going away (a hang-up) means for the program.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hangup {
    /// It stops, as for Ctrl-C: a host run in a terminal ends with it.
    Stops,
    /// Nothing: a host that was sent to the background outlives the
    /// terminal it was started from.
    PassedOver,
}

/// Call `told` once, on a thread of its own, when the system asks the
/// program to stop: an interrupt (Ctrl-C), a terminate (`kill`), and a
/// hang-up when `hangup` says so. Returns once the signals are waited for,
/// or with a sentence saying why they cannot be.
// (`impl FnOnce() + Send + 'static`: a function called once, which another
// thread may take and keep; as a Java `Runnable` handed to a thread.)
pub fn on_stop_signal(hangup: Hangup, told: impl FnOnce() + Send + 'static) -> Result<(), String> {
    // The new thread says how setting up went, through a channel.
    let (ready, heard) = channel::<Result<(), String>>();
    let waiting = move || {
        // (An actix "system" is an event loop; this one only waits for signals.)
        System::new().block_on(async move {
            if asked_to_stop(hangup, ready).await {
                told();
            }
        });
    };
    thread::Builder::new().name("dry-signals".to_string()).spawn(waiting).map_err(|problem| format!("The thread that waits for stop signals could not start: {problem}"))?;
    match heard.recv() {
        Ok(ready) => ready,
        Err(_) => Err("The thread that waits for stop signals ended before it waited.".to_string()),
    }
}

/// Wait until the system asks the program to stop; false when that cannot
/// be waited for. `ready` is told which, before the wait begins.
#[cfg(unix)]
async fn asked_to_stop(hangup: Hangup, ready: Sender<Result<(), String>>) -> bool {
    let failed = |problem: std::io::Error| format!("The stop signals cannot be waited for: {problem}");
    let all = (signal(SignalKind::interrupt()), signal(SignalKind::terminate()), signal(SignalKind::hangup()));
    let (mut interrupt, mut terminate, mut hangs_up) = match all {
        (Ok(interrupt), Ok(terminate), Ok(hangs_up)) => (interrupt, terminate, hangs_up),
        (Err(problem), _, _) | (_, Err(problem), _) | (_, _, Err(problem)) => {
            let _ = ready.send(Err(failed(problem)));
            return false;
        }
    };
    let _ = ready.send(Ok(()));
    loop {
        // (`select`: wait for whichever comes first. `pin!`: keeps each
        // wait in place while both are looked at.)
        let (interrupted, terminated, hung_up) = (pin!(interrupt.recv()), pin!(terminate.recv()), pin!(hangs_up.recv()));
        match select(select(interrupted, terminated), hung_up).await {
            // A hang-up passed over: wait again. The system no longer ends
            // the program for it, which is the point.
            Either::Right(_) if hangup == Hangup::PassedOver => {}
            _ => return true,
        }
    }
}

#[cfg(not(unix))]
async fn asked_to_stop(_hangup: Hangup, ready: Sender<Result<(), String>>) -> bool {
    let _ = ready.send(Ok(()));
    actix_web::rt::signal::ctrl_c().await.is_ok()
}
