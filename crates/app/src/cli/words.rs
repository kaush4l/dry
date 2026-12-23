//! Words: how a session or an instance stands, and a length of time, as a
//! person reads them. The same words in every command that says them (`ls`
//! lists a state, `wait` says how a program ended).
//!
//! ```text
//!   SessionState::Ended(Code(7))  ──► "ended (exit code 7)"
//!   Doing::Working { tool }       ──► "working (terminal)"
//!   1.0, 0.3, 20.0 seconds        ──► "1 second", "0.3 seconds", "20 seconds"
//! ```

use dry_core::instances::Doing;
use dry_core::machine::Ended;
use dry_core::remote::SessionState;

/// How a program ended: `exit code 7`, `stopped`, `by a signal`.
pub fn ended(how: Ended) -> String {
    match how {
        Ended::Code(code) => format!("exit code {code}"),
        Ended::Signal => "by a signal".to_string(),
        Ended::Stopped => "stopped".to_string(),
    }
}

/// How a session stands, in a few words.
pub fn session(state: &SessionState) -> String {
    match state {
        SessionState::Asked => "asked".to_string(),
        SessionState::Running => "running".to_string(),
        SessionState::Ended(how) => format!("ended ({})", ended(*how)),
        SessionState::Failed(why) => format!("failed: {why}"),
        SessionState::Closed => "closed".to_string(),
    }
}

/// What an instance does now, in a few words.
pub fn doing(doing: &Doing) -> String {
    match doing {
        Doing::Waiting => "waiting".to_string(),
        Doing::Thinking => "thinking".to_string(),
        Doing::Working { tool } => format!("working ({tool})"),
        Doing::Asking => "asking".to_string(),
        Doing::Stopped => "stopped".to_string(),
        Doing::Failed { why } => format!("failed: {why}"),
    }
}

/// A number of seconds as it is said: `1 second`, `0.3 seconds`.
pub fn seconds(seconds: f64) -> String {
    match seconds {
        1.0 => "1 second".to_string(),
        // (`fract`: the part after the point; none of it, and the number
        // is written without one.)
        whole if whole.fract() == 0.0 && whole < 1e15 => format!("{whole:.0} seconds"),
        other => format!("{other} seconds"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_is_said_in_a_few_words() {
        assert_eq!(session(&SessionState::Asked), "asked");
        assert_eq!(session(&SessionState::Running), "running");
        assert_eq!(session(&SessionState::Ended(Ended::Code(7))), "ended (exit code 7)");
        assert_eq!(session(&SessionState::Ended(Ended::Stopped)), "ended (stopped)");
        assert_eq!(session(&SessionState::Ended(Ended::Signal)), "ended (by a signal)");
        assert_eq!(session(&SessionState::Failed("no such folder".into())), "failed: no such folder");
        assert_eq!(session(&SessionState::Closed), "closed");
        assert_eq!(doing(&Doing::Waiting), "waiting");
        assert_eq!(doing(&Doing::Working { tool: "terminal".into() }), "working (terminal)");
        assert_eq!(doing(&Doing::Failed { why: "no model".into() }), "failed: no model");
    }

    #[test]
    fn seconds_are_said_as_a_person_says_them() {
        assert_eq!(seconds(1.0), "1 second");
        assert_eq!(seconds(0.3), "0.3 seconds");
        assert_eq!(seconds(20.0), "20 seconds");
        assert_eq!(seconds(0.0), "0 seconds");
        assert_eq!(seconds(1.5), "1.5 seconds");
    }
}
