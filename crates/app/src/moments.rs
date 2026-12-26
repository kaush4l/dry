//! moments.rs: what goes on at one moment, said the same way wherever the app says it: on a task's place on the map,
//! under a chat's messages, and in the frame's list of what runs.
//!
//! ```text
//!   Moment (`chat::quest::moment`) ─► now   "muse is thinking · 12 s"     what goes on, with a clock
//!                                 ├─► words "…so the page needs a clock"  what is to be seen of it
//!                                 └─► is_quiet                            nothing heard for long: ways out are offered
//! ```
//!
//! | it                                   | is said as                    |
//! |--------------------------------------|-------------------------------|
//! | makes its next request               | takes its next step · 4 s     |
//! | stands in its server's line          | in line for muse · 4 s        |
//! | is paid by a plan that is used up     | the plan of claude is used up: it goes on by itself on 25 Dec, 18:00 |
//! | was asked, and nothing came yet      | waits for muse to answer · 9 s |
//! | thinks, or writes                    | muse is thinking · 12 s       |
//! | runs a tool                          | runs terminal.run · 40 s      |
//! | said nothing for two minutes         | nothing from muse · 2 min 5 s |

use chat::quest::moment::{Does, Moment};
use chat::quest::watch::short;
use dry_core::ui::{Language, word};
use engine::message::seconds_since;

/// For so many seconds a model may say nothing before that is a thing to look at.
const QUIET: u32 = 120;
/// The clock of what goes on moves in steps of so many seconds, where a page is drawn anew for it.
pub const CLOCK_EVERY: u32 = 10;
/// The most letters of what was done last.
const LAST: usize = 220;

/// What goes on, with a clock. `model`: whom it asks, as the person calls it.
pub fn now(moment: &Moment, model: Option<&str>, say: &Language) -> String {
    let quiet = is_quiet(moment);
    let word = match &moment.does {
        // (That is over before it can be read, most times.)
        Does::GetsReady if seconds_since(&moment.since).is_none_or(|seconds| seconds < 3) => return say.say(word::QUESTS_GETS_READY).to_string(),
        Does::WaitsForPlan(until) => {
            let what = model.unwrap_or(say.say(word::QUESTS_ITS_MODEL));
            return match until.and_then(|until| crate::took::when(until, say)) {
                Some(when) => say.fill(word::QUESTS_PLAN_IS_FULL, &[("what", what), ("when", &when)]),
                None => say.fill(word::QUESTS_PLAN_IS_FULL_NOW, &[("what", what)]),
            };
        }
        Does::GetsReady => word::QUESTS_GETS_READY,
        Does::Runs(_) => word::QUESTS_RUNS_NOW,
        _ if quiet => word::QUESTS_SAYS_NOTHING,
        Does::WaitsForModel => word::QUESTS_IN_LINE,
        Does::Thinks => word::QUESTS_THINKS_NOW,
        Does::Writes => word::QUESTS_WRITES_NOW,
        Does::IsAnswered => word::QUESTS_ASKED_NOW,
    };
    let what = match &moment.does {
        Does::Runs(call) => call,
        _ => model.unwrap_or(say.say(word::QUESTS_ITS_MODEL)),
    };
    let since = if quiet { moment.heard.as_ref().unwrap_or(&moment.since) } else { &moment.since };
    let long = seconds_since(since).map(|seconds| long_as(seconds, say));
    [Some(say.fill(word, &[("what", what)])), long].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// How long it goes on, in tens of seconds: whoever looks sees that it lives, and it is not drawn anew each second.
pub fn goes_on(moment: &Moment) -> Option<u32> {
    let is_a_wait_for_a_day = matches!(moment.does, Does::WaitsForPlan(_));
    seconds_since(&moment.since).map(|seconds| seconds / CLOCK_EVERY * CLOCK_EVERY).filter(|seconds| *seconds > 0 && !is_a_wait_for_a_day)
}

/// Its model was asked, and nothing was heard of it for long.
pub fn is_quiet(moment: &Moment) -> bool {
    let since = moment.heard.as_ref().unwrap_or(&moment.since);
    matches!(moment.does, Does::IsAnswered | Does::Thinks | Does::Writes) && seconds_since(since).is_some_and(|seconds| seconds >= QUIET)
}

/// What there is to see of it: the last words as they come, what the call was given, else what was done last.
pub fn words(moment: &Moment, most: usize, say: &Language) -> Option<String> {
    let last = || moment.last.as_ref().map(|last| say.fill(word::QUESTS_LAST_DID, &[("what", &short(last, LAST))]));
    match (&moment.does, &moment.words) {
        (Does::Thinks | Does::Writes, Some(words)) => Some(last_of(words, most)).filter(|words| !words.is_empty()).or_else(last),
        (Does::Runs(_), Some(given)) => Some(given.clone()),
        _ => last(),
    }
}

/// `12 s`, `2 min 5 s`.
pub fn long_as(seconds: u32, say: &Language) -> String {
    let (minutes, seconds) = (seconds / 60, seconds % 60);
    let seconds = say.fill(word::QUESTS_SECONDS, &[("seconds", &seconds.to_string())]);
    if minutes == 0 { seconds } else { format!("{} {seconds}", say.fill(word::QUESTS_MINUTES, &[("minutes", &minutes.to_string())])) }
}

/// The last of what a model writes, on one line.
fn last_of(words: &str, most: usize) -> String {
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    match words.char_indices().rev().nth(most - 1) {
        Some((from, _)) if from > 0 => format!("…{}", &words[from..]),
        _ => words,
    }
}

#[cfg(test)]
mod tests {
    use dry_core::ui::LANGUAGES;

    use super::*;

    #[test]
    fn a_plan_that_is_used_up_is_said_with_when_it_begins_anew_and_is_no_silence_to_worry_about() {
        let moment = |until| Moment { chat: String::new(), does: Does::WaitsForPlan(until), since: "2026-12-25T08:00:00+00:00".into(), heard: None, words: None, last: None, goal: None, open: None };
        let said = now(&moment(Some(1_798_632_000)), Some("big"), &LANGUAGES[0]);
        assert!(said.starts_with("the plan of big is used up: it goes on by itself on ") && said.contains("Dec, "), "{said}");
        assert_eq!(now(&moment(None), Some("big"), &LANGUAGES[0]), "the plan of big is used up: it goes on by itself");
        assert!(!is_quiet(&moment(None)) && goes_on(&moment(None)).is_none());
    }

    #[test]
    fn a_long_call_shows_that_it_lives_and_a_short_one_no_clock() {
        let since = |ago| Moment { chat: String::new(), does: Does::Writes, since: (chrono::Local::now() - chrono::Duration::seconds(ago)).to_rfc3339(), heard: None, words: None, last: None, goal: None, open: None };
        assert_eq!((goes_on(&since(4)), goes_on(&since(14)), goes_on(&since(75))), (None, Some(10), Some(70)));
    }
}
