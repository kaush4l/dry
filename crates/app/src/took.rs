//! took.rs: what one model call took, said the same way wherever the app says it: on one quiet line, and all of it
//! in a table. What nobody told is not said on the line, and is "not known" in the table.
//!
//! ```text
//!   Took (`engine::inference::took`) ─► line   read 12,300 tokens · 11,000 of them kept from before · wrote 210 · 3 s
//!                                   └─► rows   each number by its name, with how full the plan is and until when
//! ```

use chrono::{DateTime, Local};
use dry_core::ui::{Language, word};
use engine::inference::took::{Plan, Took};

/// The share of a plan, in percent, from which on it is worth a word on the line.
const WORTH_A_WORD: u32 = 80;

pub fn line(took: &Took, say: &Language) -> String {
    let tokens = |tokens: u64| number(tokens, say);
    let said = [
        took.read.map(|read| say.fill(word::TOOK_READ, &[("tokens", &tokens(read))])),
        took.cached.filter(|cached| *cached > 0).map(|cached| say.fill(word::TOOK_CACHED, &[("tokens", &tokens(cached))])),
        took.wrote.map(|wrote| say.fill(word::TOOK_WROTE, &[("tokens", &tokens(wrote))])),
        took.all.map(|all| long(all, say)),
        took.full().map(|full| say.fill(word::TOOK_FULL, &[("percent", &full.to_string())])),
    ];
    let plans = took.plan.iter().filter_map(|plan| match plan.full {
        _ if plan.is_reached => Some(reached(plan, say)),
        Some(full) if full >= WORTH_A_WORD => Some(say.fill(word::TOOK_PLAN, &[("percent", &full.to_string()), ("kind", &kind(plan, say))])),
        _ => None,
    });
    said.into_iter().flatten().chain(plans).collect::<Vec<_>>().join(" · ")
}

/// Every number by its name.
pub fn rows(took: &Took, say: &Language) -> Vec<(String, String)> {
    let unknown = || say.say(word::TOOK_NOT_KNOWN).to_string();
    let tokens = |tokens: Option<u64>| tokens.map_or_else(unknown, |tokens| number(tokens, say));
    let time = |time: Option<u64>| time.map_or_else(unknown, |time| long(time, say));
    let mut rows = vec![
        (word::TOOK_ROW_MODEL, if took.model.is_empty() { unknown() } else { took.model.clone() }),
        (word::TOOK_ROW_READ, tokens(took.read)),
        (word::TOOK_ROW_CACHED, tokens(took.cached)),
        (word::TOOK_ROW_KEPT, tokens(took.kept)),
        (word::TOOK_ROW_WROTE, tokens(took.wrote)),
        (word::TOOK_ROW_FIRST, time(took.first)),
        (word::TOOK_ROW_ALL, time(took.all)),
        (word::TOOK_ROW_FULL, took.full().map_or_else(unknown, |full| format!("{full}%"))),
    ]
    .into_iter()
    .map(|(name, value)| (say.say(name).to_string(), value))
    .collect::<Vec<_>>();
    rows.extend(took.plan.iter().map(|plan| {
        let used = plan.full.map(|full| full.to_string());
        let value = match (used, plan.resets) {
            _ if plan.is_reached => reached(plan, say),
            (Some(used), Some(resets)) => say.fill(word::TOOK_USED_UNTIL, &[("percent", &used), ("when", &when(resets, say).unwrap_or_default())]),
            (Some(used), None) => say.fill(word::TOOK_USED, &[("percent", &used)]),
            (None, _) => unknown(),
        };
        (say.fill(word::TOOK_ROW_PLAN, &[("kind", &kind(plan, say))]), value)
    }));
    rows
}

/// A time in seconds since 1970, as a person here reads it.
pub fn when(seconds: i64, say: &Language) -> Option<String> {
    Some(crate::words::moment(&DateTime::from_timestamp(seconds, 0)?.with_timezone(&Local), say))
}

fn reached(plan: &Plan, say: &Language) -> String {
    match plan.resets.and_then(|resets| when(resets, say)) {
        Some(when) => say.fill(word::TOOK_PLAN_REACHED, &[("kind", &kind(plan, say)), ("when", &when)]),
        None => say.fill(word::TOOK_PLAN_REACHED_NOW, &[("kind", &kind(plan, say))]),
    }
}

/// For what time a limit holds. One that has no word here is said by its own name.
fn kind(plan: &Plan, say: &Language) -> String {
    match plan.kind.as_str() {
        "five_hour" => say.say(word::TOOK_FIVE_HOURS).to_string(),
        "seven_day" => say.say(word::TOOK_WEEK).to_string(),
        other => other.replace('_', " "),
    }
}

/// `0.8 s`, `12 s`, `2 min 5 s`.
fn long(milliseconds: u64, say: &Language) -> String {
    match milliseconds {
        short if short < 10_000 => say.fill(word::QUESTS_SECONDS, &[("seconds", &format!("{:.1}", short as f64 / 1000.0))]),
        long => crate::moments::long_as((long / 1000) as u32, say),
    }
}

/// `12,300`, by the language's own mark.
pub fn number(number: u64, say: &Language) -> String {
    let digits = number.to_string();
    let parts: Vec<&str> = digits.as_bytes().rchunks(3).rev().map(|part| std::str::from_utf8(part).unwrap_or_default()).collect();
    parts.join(say.say(word::QUESTS_THOUSANDS))
}

#[cfg(test)]
mod tests {
    use dry_core::ui::LANGUAGES;

    use super::*;

    #[test]
    fn the_line_says_what_is_known_and_the_table_names_all_of_it() {
        let took = Took { model: "big-1".into(), read: Some(12_300), cached: Some(11_000), wrote: Some(210), all: Some(3_200), window: Some(200_000), plan: vec![Plan { kind: "seven_day".into(), full: Some(27), resets: Some(1_798_632_000), is_reached: false, is_beyond: false }], ..Took::default() };
        let say = &LANGUAGES[0];
        assert_eq!(line(&took, say), "read 12,300 tokens · 11,000 of them kept from before · wrote 210 · 3.2 s · the model is 6% full");
        assert_eq!(line(&Took::default(), say), "");
        let rows = rows(&took, say);
        assert!(rows.contains(&("Tokens read".into(), "12,300".into())) && rows.contains(&("First word after".into(), "not known".into())));
        assert!(rows.last().is_some_and(|(name, value)| name == "Plan for the week" && value.starts_with("27% used, begins anew on ")));
        let full = Took { plan: vec![Plan { kind: "five_hour".into(), full: None, resets: None, is_reached: true, is_beyond: false }], ..Took::default() };
        assert_eq!(line(&full, say), "the plan for five hours is used up");
    }
}
