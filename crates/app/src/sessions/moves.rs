//! The moves: what to do so the terminals that run are as the sessions'
//! documents say. Decided once, for the desktop's window and for a browser
//! page: both read the documents, both hold terminals that run, and the
//! same things can have happened between two looks.
//!
//! ```text
//!   the documents (kept) ───────────┐
//!   the terminals that run here ────┤
//!   those that ended since, and how ┼──► moves ──► Ended, Runs, Stop, Forget, Start
//!   the screens opened here ────────┘                  │
//!                                                      ▼
//!                    done by `running.rs` (a pty and a pump's thread, on a computer)
//!                    or by `web/sessions.rs` (the page's own kernel, in a browser)
//! ```
//!
//! Decides only: nothing here starts a program or writes a document, so a
//! test gives it plain lists.

use super::{Session, State};

/// One thing to do so the terminals are as the documents say.
#[derive(Clone, Debug, PartialEq)]
pub enum Move {
    /// Its program ended by itself: its document says how.
    Ended(String, State),
    /// It was asked for while its program runs: its document says it runs.
    Runs(String),
    /// Stop its program, which closes its terminal. Its screen stays, ended.
    Stop(String),
    /// It was removed: stop its program, and take its screen away.
    Forget(String),
    /// Open its terminal, and start its program.
    Start(String),
}

/// What to do, from the sessions as kept, the ids of the terminals that
/// run, those that ended by themselves since the last look (and how), and
/// the ids of the screens opened here. Decides only.
pub fn moves(kept: &[Session], running: &[String], finished: &[(String, State)], screens: &[String]) -> Vec<Move> {
    let state_of = |id: &str| kept.iter().find(|session| session.id == id).map(|session| &session.state);
    let mut moves = Vec::new();
    // An end is written only over "running": a stop the person asked for
    // meanwhile, or a new start, is what the document keeps.
    for (id, how) in finished.iter().filter(|(id, _)| state_of(id) == Some(&State::Running)) {
        moves.push(Move::Ended(id.clone(), how.clone()));
    }
    for id in screens.iter().filter(|id| state_of(id).is_none()) {
        moves.push(Move::Forget(id.clone()));
    }
    for id in running {
        match state_of(id) {
            Some(State::Running) | None => {}
            Some(State::Asked) => moves.push(Move::Runs(id.clone())),
            Some(_) => moves.push(Move::Stop(id.clone())),
        }
    }
    for session in kept.iter().filter(|session| session.state == State::Asked && !running.contains(&session.id)) {
        moves.push(Move::Start(session.id.clone()));
    }
    moves
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use dry_core::machine::{Ended, Mode};

    #[test]
    fn the_moves_make_the_terminals_as_the_documents_say() {
        let session = |id: &str, state: State| Session { id: id.into(), number: 1, kind: "shell".into(), mode: Mode::Native, folder: "/tmp".into(), ran: true, run: None, state };
        let ids = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect::<Vec<String>>();
        // Asked for, and no terminal: started. Running with one: left alone.
        let kept = [session("shell-1", State::Asked), session("shell-2", State::Running)];
        assert_eq!(moves(&kept, &ids(&["shell-2"]), &[], &ids(&["shell-2"])), [Move::Start("shell-1".into())]);
        // Its program ended by itself: the document says how.
        let ended = [("shell-2".to_string(), State::Ended(Ended::Code(0)))];
        assert_eq!(moves(&kept[1..], &[], &ended, &ids(&["shell-2"])), [Move::Ended("shell-2".into(), State::Ended(Ended::Code(0)))]);
        // Stopped by the person: its program is stopped, and an end that
        // comes in the same moment does not write over "stopped".
        let stopped = [session("shell-2", State::Ended(Ended::Stopped))];
        assert_eq!(moves(&stopped, &ids(&["shell-2"]), &[], &ids(&["shell-2"])), [Move::Stop("shell-2".into())]);
        assert_eq!(moves(&stopped, &[], &ended, &ids(&["shell-2"])), []);
        // Removed: its program is stopped and its screen taken away, running or not.
        assert_eq!(moves(&[], &ids(&["shell-2"]), &[], &ids(&["shell-2", "shell-3"])), [Move::Forget("shell-2".into()), Move::Forget("shell-3".into())]);
        // Asked for while it runs (stopped and opened between two looks): it runs on.
        let asked = [session("shell-2", State::Asked)];
        assert_eq!(moves(&asked, &ids(&["shell-2"]), &[], &ids(&["shell-2"])), [Move::Runs("shell-2".into())]);
        // Ended, and asked for again before the end was seen: started anew.
        assert_eq!(moves(&asked, &[], &ended, &ids(&["shell-2"])), [Move::Start("shell-2".into())]);
        // Ended, failed or closed with no terminal: nothing to do.
        let quiet = [session("a-1", State::Closed), session("a-2", State::Failed("no".into())), session("a-3", State::Ended(Ended::Signal))];
        assert_eq!(moves(&quiet, &[], &[], &[]), []);
    }
}
