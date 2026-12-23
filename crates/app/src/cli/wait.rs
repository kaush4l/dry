//! `dry wait`: come back when something is so of a session or an
//! instance, or when the time given is up.
//!
//! ```text
//!   dry wait shell-1 --text ok --seconds 60
//!        │  POST /v1/wait {"id":"shell-1","until":{"text":"ok"},"seconds":30}   (30 seconds at a time)
//!        ▼
//!   the host's answer        exit code   stdout                          stderr
//!   matched                  0           shell-1 shows ok.
//!   ended (waited for)       0           shell-1 ended: exit code 0.
//!   quiet                    0           shell-1 was quiet for 2 seconds.
//!   replied                  0           the instance's answer
//!   ended, a text awaited    1                                           shell-1 ended (exit code 0) before it showed `ok`.
//!   timed_out, time left     asked again
//!   timed_out, time up       2                                           shell-1 did not show `ok` within 60 seconds.
//! ```
//!
//! The host holds no thread for a wait and looks each time the program
//! writes, so a wait costs nothing while nothing happens; this program
//! only asks again every 30 seconds, the longest one request is kept open.
//!
//! A program that ends while a quiet is waited for will write no more:
//! that wait is over, and it worked (exit code 0, said as its end). One
//! that ends before a text showed never shows it: that wait failed, and is
//! not a time-out.
//!
//! With `--json` the host's own answer (`Waited`) is on stdout whatever
//! the exit code: `{"waited":"timed_out"}` too.

use std::time::{Duration, Instant};

use dry_client::{LocalHost, MOST_WAIT_SECONDS};
use dry_core::remote::{Until, Waited};

use super::{DONE, Failed, REFUSED, Says, TIMED_OUT, words};

/// The longest `--seconds` counts for: a year. (A larger number is no
/// length of time a clock here can add.)
const MOST_SECONDS: f64 = 365.0 * 24.0 * 3600.0;

/// Wait until `until` is so of `id`, for `seconds` at most, and say how
/// the wait ended.
pub fn wait(host: &LocalHost, id: &str, until: &Until, seconds: f64, as_json: bool, says: &mut Says) -> Result<(), Failed> {
    let deadline = Instant::now() + Duration::from_secs_f64(seconds.min(MOST_SECONDS));
    let waited = loop {
        // (`saturating_duration_since`: the time left, or none when it is up.)
        let left = deadline.saturating_duration_since(Instant::now()).as_secs_f64();
        let waited = host.wait(id, until, left.min(MOST_WAIT_SECONDS)).map_err(Failed::refused)?;
        // Timed out with time left: that asking was only as long as one may be.
        if waited != Waited::TimedOut || left <= MOST_WAIT_SECONDS {
            break waited;
        }
    };
    let ended = how_it_ended(id, until, &waited, seconds);
    if as_json {
        says.json(&waited)?;
    } else if let Some(result) = &ended.result {
        says.line(result)?;
    }
    match ended.problem {
        Some(sentence) => Err(Failed { code: ended.code, sentence }),
        None => Ok(()),
    }
}

/// How a wait ended, for the person: the exit code, what is the result,
/// and what is said when it did not work.
#[derive(Clone, Debug, PartialEq)]
struct HowItEnded {
    code: i32,
    result: Option<String>,
    problem: Option<String>,
}

fn how_it_ended(id: &str, until: &Until, waited: &Waited, seconds: f64) -> HowItEnded {
    let worked = |result: String| HowItEnded { code: DONE, result: Some(result), problem: None };
    let did_not = |code: i32, problem: String| HowItEnded { code, result: None, problem: Some(problem) };
    match (waited, until) {
        (Waited::Matched { .. }, Until::Text(text)) => worked(format!("{id} shows {text}.")),
        (Waited::Matched { .. }, _) => worked(format!("{id} shows what was waited for.")),
        (Waited::Quiet, Until::Quiet(long)) => worked(format!("{id} was quiet for {}.", words::seconds(long.as_secs_f64()))),
        (Waited::Quiet, _) => worked(format!("{id} is quiet.")),
        (Waited::Replied { text }, _) => worked(text.clone()),
        (Waited::Ended { ended }, Until::Text(text)) => did_not(REFUSED, format!("{id} ended ({}) before it showed `{text}`.", words::ended(*ended))),
        (Waited::Ended { ended }, _) => worked(format!("{id} ended: {}.", words::ended(*ended))),
        (Waited::TimedOut, _) => {
            let within = words::seconds(seconds);
            let what = match until {
                Until::Text(text) => format!("did not show `{text}`"),
                Until::Ended => "did not end".to_string(),
                Until::Reply => "did not reply".to_string(),
                Until::Quiet(long) => format!("was not quiet for {}", words::seconds(long.as_secs_f64())),
            };
            did_not(TIMED_OUT, format!("{id} {what} within {within}."))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dry_core::machine::Ended;

    fn ended(until: Until, waited: Waited) -> (i32, Option<String>, Option<String>) {
        let how = how_it_ended("shell-1", &until, &waited, 20.0);
        (how.code, how.result, how.problem)
    }

    #[test]
    fn what_was_waited_for_is_the_result_with_code_0() {
        let text = Until::Text("it-is-42".into());
        assert_eq!(ended(text, Waited::Matched { text: "$ echo …\nit-is-42".into() }), (0, Some("shell-1 shows it-is-42.".into()), None));
        assert_eq!(ended(Until::Ended, Waited::Ended { ended: Ended::Code(7) }), (0, Some("shell-1 ended: exit code 7.".into()), None));
        assert_eq!(ended(Until::Ended, Waited::Ended { ended: Ended::Stopped }), (0, Some("shell-1 ended: stopped.".into()), None));
        assert_eq!(ended(Until::Quiet(Duration::from_millis(300)), Waited::Quiet), (0, Some("shell-1 was quiet for 0.3 seconds.".into()), None));
        assert_eq!(ended(Until::Reply, Waited::Replied { text: "Hello.".into() }), (0, Some("Hello.".into()), None));
        // A program that ended is quiet for good.
        assert_eq!(ended(Until::Quiet(Duration::from_secs(2)), Waited::Ended { ended: Ended::Signal }), (0, Some("shell-1 ended: by a signal.".into()), None));
    }

    #[test]
    fn a_program_that_ended_before_its_text_showed_failed_and_did_not_time_out() {
        let never = ended(Until::Text("never".into()), Waited::Ended { ended: Ended::Code(0) });
        assert_eq!(never, (1, None, Some("shell-1 ended (exit code 0) before it showed `never`.".into())));
    }

    #[test]
    fn time_that_ran_out_is_code_2_and_says_what_did_not_happen() {
        let late = |until: Until| ended(until, Waited::TimedOut);
        assert_eq!(late(Until::Text("never".into())), (2, None, Some("shell-1 did not show `never` within 20 seconds.".into())));
        assert_eq!(late(Until::Ended), (2, None, Some("shell-1 did not end within 20 seconds.".into())));
        assert_eq!(late(Until::Reply), (2, None, Some("shell-1 did not reply within 20 seconds.".into())));
        assert_eq!(late(Until::Quiet(Duration::from_secs(1))), (2, None, Some("shell-1 was not quiet for 1 second within 20 seconds.".into())));
    }
}
