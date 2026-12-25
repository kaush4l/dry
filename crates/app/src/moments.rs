//! moments.rs: what goes on at one moment, said the same way wherever the app says it: on a task's place on the map,
//! under a chat's messages, and in the frame's list of what runs.
//!
//! ```text
//!   Moment (`chat::quest::moment`) ─► now   "local is thinking · 12 s"     what goes on, with a clock
//!                                 ├─► words "…so the page needs a clock"  what is to be seen of it
//!                                 └─► is_quiet                            nothing heard for long: it can be stopped
//! ```
//!
//! | it                                   | is said as                    |
//! |--------------------------------------|-------------------------------|
//! | makes its next request               | takes its next step · 4 s     |
//! | stands in its server's line          | in line for local · 4 s       |
//! | was asked, and nothing came yet      | waits for local to answer · 9 s |
//! | thinks, or writes                    | local is thinking · 12 s      |
//! | runs a tool                          | runs terminal.run · 40 s      |
//! | said nothing for two minutes         | nothing from local · 2 min 5 s |

use chat::quest::moment::{Does, Moment};
use chat::quest::watch::short;
use dry_core::ui::{Language, word};

/// The time it is as it is said.
pub type Time = chrono::DateTime<chrono::Local>;

/// For so many seconds a model may say nothing before that is a thing to look at.
const QUIET: u32 = 120;
/// The most letters of what was done last.
const LAST: usize = 220;

/// So many whole seconds passed since then.
pub fn seconds(since: &str, at: Time) -> Option<u32> {
    let since = chrono::DateTime::parse_from_rfc3339(since).ok()?;
    u32::try_from((at.fixed_offset() - since).num_seconds()).ok()
}

/// What goes on at this time, with a clock. `model`: whom it asks, as the person calls it.
pub fn now(moment: &Moment, at: Time, model: Option<&str>, say: &Language) -> String {
    let quiet = is_quiet(moment, at);
    let since = if quiet { moment.heard.as_ref().unwrap_or(&moment.since) } else { &moment.since };
    // (That it gets ready is over before it can be read, most times.)
    let long = seconds(since, at).filter(|seconds| moment.does != Does::GetsReady || *seconds >= 3).map(|seconds| long_as(seconds, say));
    [Some(does(moment, at, model, say)), long].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// The same with no clock.
pub fn does(moment: &Moment, at: Time, model: Option<&str>, say: &Language) -> String {
    let word = match &moment.does {
        Does::GetsReady => word::QUESTS_GETS_READY,
        Does::Runs(_) => word::QUESTS_RUNS_NOW,
        _ if is_quiet(moment, at) => word::QUESTS_SAYS_NOTHING,
        Does::WaitsForModel => word::QUESTS_IN_LINE,
        Does::Thinks => word::QUESTS_THINKS_NOW,
        Does::Writes => word::QUESTS_WRITES_NOW,
        Does::IsAnswered => word::QUESTS_ASKED_NOW,
    };
    let what = match &moment.does {
        Does::Runs(call) => call,
        _ => model.unwrap_or(say.say(word::QUESTS_ITS_MODEL)),
    };
    say.fill(word, &[("what", what)])
}

/// Its model was asked, and nothing was heard of it for long.
pub fn is_quiet(moment: &Moment, at: Time) -> bool {
    let since = moment.heard.as_ref().unwrap_or(&moment.since);
    matches!(moment.does, Does::IsAnswered | Does::Thinks | Does::Writes) && seconds(since, at).is_some_and(|seconds| seconds >= QUIET)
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
fn long_as(seconds: u32, say: &Language) -> String {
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
