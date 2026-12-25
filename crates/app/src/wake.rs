//! Wake: how another thread has the window read the state again. The
//! host's thread (after a job came back, a session's program ended, or a
//! client acted through the server) and the client's threads (after the
//! mirror changed) each send on a channel, as does the thread that lists the
//! installed fonts (`fonts.rs`); the window waits on its end and
//! reloads. No timer is needed: the other thread says when.
//!
//! ```text
//!   other thread ── send(()) ──► channel ──► reload_when_woken ──► reload
//!                                                              └─► quit, when the app stayed without
//!                                                                  a window for what ran, and it ended
//!   the server's thread ── a local program asked the host to stop ──► quit_when_asked ──► quit
//! ```
//!
//! This is GPUI's way for another thread to reach the window's thread: the
//! window spawns a task that awaits work done in the background. The
//! background work here is only the wait (`recv`). It holds one of GPUI's
//! background threads for as long as the channel is open: one for the
//! host, one for a connection, one for the host's quit, one for the fonts.

use std::sync::mpsc::Receiver;

use gpui::App;

use crate::{quit_once_nothing_runs, reload, report};

/// Read the state again each time `woken` is told, without holding up the
/// window. Ends when every sender is dropped (the host stopped, or the
/// connection was left).
pub fn reload_when_woken(cx: &mut App, woken: Receiver<()>) {
    // (`cx.spawn`: a task on the window's own thread; `async move |cx|` is
    // the task, which takes `woken` with it. `detach`: it runs on by itself.)
    cx.spawn(async move |cx| {
        let mut woken = woken;
        loop {
            // (`async move`: the background task takes the receiver, waits
            // on it, and gives it back with what it heard.)
            let (back, heard) = cx.background_executor().spawn(async move { wait(woken) }).await;
            if !heard {
                return;
            }
            woken = back;
            cx.update(|cx| {
                if let Err(problem) = reload(cx) {
                    report(&format!("state not read again: {problem}"));
                }
                // What the app stayed for, with its window closed, may have ended.
                quit_once_nothing_runs(cx);
            });
        }
    })
    .detach();
}

/// Quit the app when `asked` is told: a program on this machine asked the
/// host this window started to stop (`dry quit`), and the app's quit is
/// what stops it. Ends, doing nothing, when every sender is dropped.
pub fn quit_when_asked(cx: &mut App, asked: Receiver<()>) {
    cx.spawn(async move |cx| {
        let told = cx.background_executor().spawn(async move { asked.recv().is_ok() }).await;
        if told {
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
}

/// Wait for the next word on the channel, then take any others already
/// sent (several at once need one reload). Gives the receiver back, and
/// whether a word came: `false` once every sender is gone.
fn wait(woken: Receiver<()>) -> (Receiver<()>, bool) {
    let heard = woken.recv().is_ok();
    while woken.try_recv().is_ok() {}
    (woken, heard)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn several_words_at_once_are_one_wake() {
        let (wake, woken) = channel();
        wake.send(()).unwrap();
        wake.send(()).unwrap();
        let (woken, heard) = wait(woken);
        assert!(heard);
        assert!(woken.try_recv().is_err(), "both taken at once");
    }

    #[test]
    fn the_wake_loop_ends_when_the_host_stops() {
        let (wake, woken) = channel::<()>();
        drop(wake);
        let (_, heard) = wait(woken);
        assert!(!heard);
    }
}
