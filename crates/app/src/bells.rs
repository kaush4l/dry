//! Bells: the window keeps the list of what runs up with the terminals
//! whose bell waits for the person, between two reloads.
//!
//! ```text
//!   reload ──► keep_up(the bells the list shows as waiting) ──► twice a second, while any terminal is open:
//!                 are the same terminals waiting as the list shows? ── yes ──► nothing is done
//!                        │ no (a program rang; or it was typed into from elsewhere)
//!                      reload ──► the list says so
//!   the terminal's own element is drawn ──► terminals::looked ──► seen ──► reload at once (`terminal/`)
//! ```
//!
//! Why a look and no word from the program's thread: a bell is rung in
//! `terminals::feed`, on a pty's thread or in a page's callback, neither
//! of which reaches GPUI (`terminals.rs` says why), and it changes no
//! document, so the host has nothing to say (`wake.rs`). The look costs
//! one lock taken and let go, and nothing is looked at while no terminal
//! is open: an app with only instances never looks.
//!
//! The same on a computer and in a browser page.

use std::time::Duration;

use gpui::{App, Global};

use crate::{reload, report, terminals};

/// How often the window looks whether a bell rang or was seen: a person
/// who is told half a second late is told in time.
const LOOK_EVERY: Duration = Duration::from_millis(500);

/// What the window needs to know a bell from the ones it has shown: set
/// again by each reload.
// (`Global`: GPUI keeps one value of this type for the whole app.)
struct Shown {
    /// The terminals the list shows as waiting, by id.
    rang: Vec<String>,
    /// Whether the timer runs already, so there is never a second.
    looking: bool,
}

impl Global for Shown {}

/// After a reload: `rang` are the terminals whose bell the list now shows
/// as waiting (`sessions::shown::Shown::rang`, read with the documents).
/// The looking starts when there is a terminal to ring, and goes on until
/// there is none.
pub fn keep_up(cx: &mut App, rang: Vec<String>) {
    let looking = cx.try_global::<Shown>().is_some_and(|shown| shown.looking);
    let start = !looking && terminals::any();
    cx.set_global(Shown { rang, looking: looking || start });
    if start {
        look_again_and_again(cx);
    }
}

/// Read the state again, so the list of what runs shows the bells as they
/// are now: one rang, or one was seen.
pub fn show(cx: &mut App) {
    if let Err(problem) = reload(cx) {
        report(&format!("state not read again: {problem}"));
    }
}

/// Look every `LOOK_EVERY`, until no terminal is open.
fn look_again_and_again(cx: &mut App) {
    // (`cx.spawn`: a task on the window's own thread; the wait between two
    // looks holds nothing up. `detach`: it runs on by itself.)
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(LOOK_EVERY).await;
            if !cx.update(look) {
                return;
            }
        }
    })
    .detach();
}

/// Look once: read again when other terminals wait than the list shows.
/// Gives whether to look again.
fn look(cx: &mut App) -> bool {
    if !terminals::any() {
        cx.global_mut::<Shown>().looking = false;
        return false;
    }
    if differ(&cx.global::<Shown>().rang, &terminals::rung()) {
        show(cx);
    }
    true
}

/// Whether the terminals that wait now are others than those shown.
fn differ(shown: &[String], now: &[String]) -> bool {
    shown != now
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bell rung, and a bell seen, are each a difference; the same
    /// terminals waiting as shown are none, so nothing is read again.
    #[test]
    fn the_list_is_read_again_only_when_other_bells_wait_than_it_shows() {
        let ids = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect::<Vec<String>>();
        assert!(!differ(&ids(&[]), &ids(&[])));
        assert!(!differ(&ids(&["claude-2", "shell-1"]), &ids(&["claude-2", "shell-1"])));
        assert!(differ(&ids(&[]), &ids(&["claude-2"])), "one rang");
        assert!(differ(&ids(&["claude-2"]), &ids(&[])), "it was seen");
        assert!(differ(&ids(&["claude-2"]), &ids(&["shell-1"])), "one seen, another rang");
    }
}
