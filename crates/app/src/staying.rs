//! Staying: whether the app goes on once its last window is closed. It
//! does while something still runs in its host (a session's program, an
//! instance's step) and a window can be opened again; closing the window
//! of an app that runs nothing quits it, as closing always did.
//!
//! ```text
//!   the last window is closed ──► something runs, and a window can come back ──► the app stays, with no window
//!                             └─► nothing runs, or no way back ───────────────► the app quits
//!   while it stays ──► the Dock icon ──► a window again
//!                  └─► the last thing that ran ended ──► the app quits
//!   Quit (cmd-Q, the app's menu, the Dock's Quit) ──► always: the host stops, and what runs ends
//! ```
//!
//! A way back is what makes staying safe: on a Mac the Dock icon opens a
//! window again. Where there is none, an app without a window would be a
//! process nobody can see or reach, so there closing still quits.
//!
//! This file only decides; `main.rs` asks it when a window closed and
//! each time the host says something changed.

/// Whether a closed window can be opened again on this system: on a Mac,
/// by the Dock icon.
pub const CAN_COME_BACK: bool = cfg!(target_os = "macos");

/// Whether the app goes on: `windows` are open, `alive` things run in its
/// host, and `can_come_back` says whether a window can be opened again.
pub fn stays(windows: usize, alive: usize, can_come_back: bool) -> bool {
    windows > 0 || (alive > 0 && can_come_back)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_the_last_window_keeps_the_app_only_while_something_runs_and_a_window_can_come_back() {
        // Nothing runs: closing quits, as it always did.
        assert!(!stays(0, 0, true));
        // A session's program, an instance's step, or both: it stays.
        assert!(stays(0, 1, true));
        assert!(stays(0, 3, true));
        // No way to open a window again: an app nobody can reach quits.
        assert!(!stays(0, 1, false));
        assert!(!stays(0, 0, false));
    }

    #[test]
    fn an_app_with_a_window_open_stays_whatever_runs() {
        assert!(stays(1, 0, true));
        assert!(stays(1, 0, false));
        assert!(stays(2, 5, false));
    }

    #[test]
    fn an_app_that_stayed_quits_once_the_last_thing_that_ran_ended() {
        // Asked again each time the host says something changed.
        assert!(stays(0, 2, true));
        assert!(stays(0, 1, true));
        assert!(!stays(0, 0, true));
    }
}
