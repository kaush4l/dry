//! numbers.rs: how long each prompt was and of what, how full its model is, how fast it answered, and how full the plan
//! is, as whoever answered says it. What nobody said is said to be not known; nothing here is guessed but the length of a
//! prompt no server counted, and that is told so.

use chat::mission::{Agent, LEADS, Mission};
use chat::quest::trace::{Prompt, trace};
use dry_core::ui::{Word, word};
use engine::inference::took::Took;

use super::log::{cut, see_item};
use super::missions::{Line, NUMBERS, PROMPT, Page};
use crate::moments::long_as;
use crate::tasks::some;
use crate::took;

/// The whole of a mission, in a line.
pub fn of_all(page: &Page, mission: &Mission) -> String {
    let (calls, used) = mission.used();
    let mut said = vec![page.calls(calls)];
    if used.read > 0 {
        said.push(page.say.fill(word::QUESTS_READ_WROTE, &[("read", &took::number(used.read, page.say)), ("wrote", &took::number(used.wrote, page.say))]));
    }
    if used.seconds > 0 {
        said.push(long_as(used.seconds, page.say));
    }
    said.join(" · ")
}

fn number(page: &Page, name: Word, value: u64) -> Line {
    some([("event", Some(page.say(name))), ("at", Some(took::number(value, page.say)))])
}

/// Of all: what everybody took, each by name. Of one: each of its prompts. At the end the plan, as it was said last.
pub fn lines(page: &Page, mission: &Mission, agent: Option<&Agent>) -> Vec<Line> {
    let (calls, used) = agent.map_or_else(|| mission.used(), |agent| (agent.calls, agent.used.clone()));
    let mut lines = vec![number(page, word::QUESTS_MODEL_CALLS, calls.into()), number(page, word::TOOK_ROW_READ, used.read), number(page, word::TOOK_ROW_CACHED, used.cached), number(page, word::TOOK_ROW_WROTE, used.wrote)];
    lines.push(some([("event", Some(page.say(word::QUESTS_TIME_OF_MODELS))), ("at", Some(long_as(used.seconds, page.say)))]));
    let mut last: Option<(String, Took)> = None;
    if agent.is_none() {
        lines.push(some([("over", Some(page.say(word::QUESTS_BY_WHOM)))]));
    }
    for one in mission.crew.iter().filter(|one| agent.is_none_or(|agent| agent.name == one.name)) {
        let prompts = page.prompts(mission, &one.name);
        let said = prompts.iter().rev().find_map(|prompt| Some((prompt.at.clone(), prompt.took.clone()?)));
        if said.as_ref().is_some_and(|(at, _)| last.as_ref().is_none_or(|(before, _)| at > before)) {
            last = said;
        }
        match agent {
            Some(_) => lines.extend(each(page, &prompts)),
            None => lines.push(some([
                ("text", Some(page.name(mission, &one.name))),
                ("at", Some([full(prompts.last()).map(|share| page.say.fill(word::QUESTS_PROMPT_FULL, &[("share", share.trim_end_matches('%'))])), Some(page.calls(one.calls))].into_iter().flatten().collect::<Vec<_>>().join(" · "))),
                ("item", Some(if one.name == LEADS { String::new() } else { one.name.clone() })),
                // (The super agent's are those of the mission's own page.)
                ("page", Some(if one.name == LEADS { PROMPT } else { NUMBERS }.into())),
                ("step", (one.name == LEADS).then(|| prompts.len().max(1).to_string())),
            ])),
        }
    }
    let plan = last.map(|(_, said)| Took { plan: said.plan, ..Took::default() });
    let rows: Vec<Line> = plan.iter().flat_map(|plan| took::rows(plan, page.say).into_iter().skip(took::rows(&Took::default(), page.say).len())).map(|(name, value)| some([("event", Some(name)), ("at", Some(value))])).collect();
    lines.push(some([("over", Some(page.say(word::QUESTS_THE_PLAN)))]));
    match rows.is_empty() {
        true => lines.push(some([("quiet", Some(page.say(word::QUESTS_PLAN_NOT_KNOWN)))])),
        false => lines.extend(rows),
    }
    lines
}

/// How full its model was with this prompt.
fn full(prompt: Option<&Prompt>) -> Option<String> {
    let prompt = prompt?;
    let took = prompt.took.as_ref();
    // (In a session only what is new is sent, and its model read all that came before as well.)
    let read = took.and_then(|took| took.read).unwrap_or(prompt.sent.tokens as u64);
    let window = took.and_then(|took| took.window).or(prompt.sent.window.map(|window| window as u64)).filter(|window| *window > 0)?;
    let share = read * 100 / window;
    // (A short prompt in a long window is not none.)
    Some(if share == 0 { "<1%".into() } else { format!("{share}%") })
}

fn each(page: &Page, prompts: &[Prompt]) -> Vec<Line> {
    let mut lines = vec![some([("over", Some(page.say(word::QUESTS_ITS_PROMPTS)))])];
    lines.extend(prompts.iter().enumerate().map(|(at, prompt)| {
        let took = prompt.took.as_ref();
        let long = took.and_then(|took| took.all).map(|all| long_as((all / 1000) as u32, page.say));
        let told = [full(Some(prompt)), took.and_then(|took| page.speed(took)), long].into_iter().flatten().collect::<Vec<_>>().join(" · ");
        some([
            ("text", Some(format!("{}. {}", at + 1, tokens(page, prompt)))),
            ("sign", prompt.failed.as_ref().map(|_| "failed".into())),
            ("at", Some(told)),
            ("page", Some(PROMPT.into())),
            ("step", Some((at + 1).to_string())),
        ])
    }));
    if prompts.is_empty() {
        lines.push(some([("quiet", Some(page.say(word::QUESTS_NO_PROMPT)))]));
    }
    lines
}

/// How long it was, as its server counted it where it did.
fn tokens(page: &Page, prompt: &Prompt) -> String {
    let counted = prompt.took.as_ref().and_then(|took| took.read).or_else(|| prompt.sent.is_counted.then_some(prompt.sent.tokens as u64));
    match counted {
        Some(tokens) => page.say.fill(word::QUESTS_TOKENS, &[("tokens", &took::number(tokens, page.say))]),
        None => page.say.fill(word::QUESTS_TOKENS_GUESSED, &[("tokens", &took::number(prompt.sent.tokens as u64, page.say))]),
    }
}

/// One prompt: what is in it, what its answer took, and of the last one its words.
pub fn prompt(page: &Page, mission: &Mission, agent: &Agent) -> Vec<Line> {
    let kept = trace(page.files, &mission.chat(&agent.name)).ok().flatten().unwrap_or_default();
    let every = kept.prompts.len();
    let n = page.opened.step.unwrap_or(every).clamp(1, every.max(1));
    let Some(prompt) = kept.prompts.get(n - 1) else { return vec![some([("quiet", Some(page.say(word::QUESTS_NO_PROMPT)))])] };
    let step = |to: usize, name: Word| some([("see", Some(page.say.fill(name, &[("step", &to.to_string())]))), ("see-page", Some(PROMPT.into())), ("see-step", Some(to.to_string())), ("see-item", see_item(agent))]);
    let mut lines = vec![some([("over", Some(page.say.fill(word::QUESTS_PROMPT_OF, &[("step", &n.to_string()), ("steps", &every.to_string()), ("time", Page::time(&prompt.at))])))])];
    let share = full(Some(prompt)).map(|share| share.trim_end_matches('%').to_string());
    let whole = match (&share, prompt.took.as_ref().and_then(|took| took.window).or(prompt.sent.window.map(|window| window as u64))) {
        (Some(share), Some(window)) => Some(page.say.fill(word::QUESTS_FULL_OF, &[("share", share), ("window", &took::number(window, page.say))])),
        _ => Some(page.say(word::QUESTS_WINDOW_NOT_KNOWN)),
    };
    lines.push(some([("full", Some(tokens(page, prompt))), ("part-about", whole), ("share", Some(share.filter(|share| !share.starts_with('<')).unwrap_or_else(|| "0".into())))]));
    let letters: usize = prompt.sent.parts.iter().map(|(_, letters)| letters).sum();
    if letters > 0 {
        lines.push(some([("over", Some(page.say(word::QUESTS_WHAT_IS_IN_IT)))]));
    }
    lines.extend(prompt.sent.parts.iter().filter(|(_, letters)| *letters > 0).map(|(name, long)| {
        let (name, about) = part(page, name);
        some([("part", Some(name)), ("part-about", about), ("number", Some(took::number(*long as u64, page.say))), ("share", Some((long * 100 / letters.max(1)).to_string()))])
    }));
    lines.push(some([("over", Some(page.say(word::QUESTS_WHAT_IT_TOOK)))]));
    let took = prompt.took.clone().unwrap_or_default();
    // (How full it is stands over it, and the plan where all of it is told.)
    let rows = took::rows(&Took { plan: Vec::new(), ..took.clone() }, page.say);
    lines.extend(rows.into_iter().take(7).map(|(name, value)| some([("event", Some(name)), ("at", Some(value))])));
    lines.push(some([("event", Some(page.say(word::QUESTS_ITS_SPEED))), ("at", Some(page.speed(&took).unwrap_or_else(|| page.say(word::TOOK_NOT_KNOWN))))]));
    lines.extend(prompt.failed.as_ref().map(|why| some([("event", Some(page.say.fill(word::QUESTS_NO_ANSWER, &[("why", why)]))), ("sign", Some("failed".into()))])));
    if n > 1 {
        lines.push(step(n - 1, word::QUESTS_PROMPT_BEFORE));
    }
    if n < every {
        lines.push(step(n + 1, word::QUESTS_PROMPT_AFTER));
    }
    lines.push(match n == every && !kept.last.is_empty() {
        true => some([("over", Some(page.say(word::QUESTS_TO_THE_LETTER))), ("code", Some(cut(page, &kept.last)))]),
        false => some([("quiet", Some(page.say(word::QUESTS_ONLY_LAST)))]),
    });
    lines
}

/// A section of a prompt by its name there, as a person reads it.
fn part(page: &Page, name: &str) -> (String, Option<String>) {
    let (name, about) = match name {
        "You" | "Instructions" => (word::QUESTS_PART_INSTRUCTIONS, None),
        "Tools" => (word::QUESTS_PART_TOOLS, None),
        "Skills" => (word::QUESTS_PART_SKILLS, None),
        "Asked" | "Quest" => (word::QUESTS_PART_TASK, Some(word::QUESTS_PART_TASK_ABOUT)),
        "Open" | "Context" => (word::QUESTS_PART_CONTEXT, Some(word::QUESTS_PART_CONTEXT_ABOUT)),
        "Goal" => (word::QUESTS_PART_GOAL, None),
        // What goes out to one that keeps what it was told (`react/talk.rs`).
        "What its calls gave" => (word::QUESTS_PART_GAVE, None),
        "The person" => (word::QUESTS_PART_YOU, None),
        "From dry" => (word::QUESTS_PART_FROM_APP, None),
        "Done so far" | "History" => (word::QUESTS_PART_HISTORY, Some(word::QUESTS_PART_HISTORY_ABOUT)),
        "Said before" => (word::QUESTS_PART_SAID, Some(word::QUESTS_PART_SAID_ABOUT)),
        "Now" => (word::QUESTS_PART_NOW, None),
        "Room" => (word::QUESTS_PART_ROOM, None),
        "How you answer" | "Response Format" => (word::QUESTS_PART_FORMAT, None),
        _ => return (name.to_string(), None),
    };
    (page.say(name), about.map(|about| page.say(about)))
}

#[cfg(test)]
mod tests {
    use engine::room::Sent;

    use super::*;

    /// What was seen: 93,073 tokens read of a million were told as 1%, since the program had not said its window with that answer.
    #[test]
    fn how_full_a_prompt_is_counts_all_that_was_read_also_where_the_answer_names_no_window() {
        let prompt = |read, window| Prompt { sent: Sent { tokens: 1_200, window: Some(1_000_000), is_counted: false, parts: Vec::new() }, took: Some(Took { read, window, ..Took::default() }), ..Prompt::default() };
        let told = |read, window| full(Some(&prompt(read, window))).unwrap();
        assert_eq!((told(Some(93_073), None), told(Some(93_679), Some(1_000_000)), told(Some(93_679), Some(200_000)), told(None, None)), ("9%".into(), "9%".into(), "46%".into(), "<1%".into()));
    }
}
