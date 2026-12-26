//! goal.rs: what a mission is to come to, and one who works on it: what was said, what is to be there and by what it is
//! seen, how much each part was thought to be and what it took, and what comes next.

use chat::mission::list::{Item, Mark};
use chat::mission::{Agent, LEADS, Mission, State};
use dry_core::ui::{Word, word};

use super::missions::{Line, Page, is_done, marked};
use crate::tasks::some;

fn part(page: &Page, heading: Word, words: &str) -> Line {
    if words.trim().is_empty() { Line::new() } else { some([("heading", Some(page.say(heading))), ("words", Some(words.trim().into()))]) }
}

/// What is to be made, each with how large it was thought and what it took; under it by what it is seen, or was.
fn items(page: &Page, mission: &Mission, of: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    for item in mission.list_of(of) {
        // (Its own maker is no other place to go to.)
        let who = mission.crew.iter().rfind(|agent| agent.parent == of && agent.item == Some(item.n));
        let name = item.title().to_string();
        lines.push(some([
            (if who.is_some() { "text" } else { "event" }, Some(name)),
            ("sign", Some(marked(item.mark).into())),
            ("at", Some(page.size(item))),
            ("item", who.map(|agent| agent.name.clone())),
        ]));
        lines.push(some([("quiet", Some(proof(page, item)))]));
    }
    lines
}

/// Without the rulers a test draws between its lines, and the marks of a heavier word.
fn plain(words: &str) -> String {
    let is_ruler = |word: &str| word.chars().count() > 3 && word.chars().all(|letter| "-=._*~".contains(letter));
    let line = |line: &str| line.split(' ').filter(|word| !is_ruler(word)).collect::<Vec<_>>().join(" ").replace("**", "");
    words.lines().map(line).collect::<Vec<_>>().join("\n")
}

fn proof(page: &Page, item: &Item) -> String {
    match item.mark {
        Mark::Made if !item.seen.is_empty() => page.say.fill(word::QUESTS_SEEN_BY, &[("what", &plain(&item.seen))]),
        _ if !item.when.is_empty() => page.say.fill(word::QUESTS_SEEN_WHEN, &[("what", &item.when)]),
        _ => String::new(),
    }
}

pub fn of_all(page: &Page, mission: &Mission) -> Vec<Line> {
    let paper = &mission.paper;
    let mut lines = vec![part(page, word::QUESTS_YOU_ASKED, &paper.mission), part(page, word::QUESTS_YOU_SAID_SINCE, &paper.direction.replace(&chrono::Local::now().format("%Y-%m-%d ").to_string(), "")), part(page, word::QUESTS_WHAT_IT_IS, &plain(&paper.goal))];
    if !paper.ideas.is_empty() {
        lines.push(some([("over", Some(page.say(word::QUESTS_FEATURES)))]));
        lines.extend(items(page, mission, LEADS));
    }
    lines.extend([part(page, word::QUESTS_WHAT_NEXT, &plain(&paper.next)), part(page, word::QUESTS_THE_WAY, &plain(&paper.way)), part(page, word::QUESTS_WHAT_WAS_SEEN, &plain(&paper.seen)), part(page, word::QUESTS_MISSION_PROPOSES, &mission.proposes.join("\n")), part(page, word::QUESTS_FACT_FOLDER, &mission.folder)]);
    if mission.state != State::AtWork && (is_done(mission) || mission.is_stopped()) {
        lines.push(some([("forget", Some(page.say(word::QUESTS_FORGET)))]));
    }
    lines
}

pub fn of_one(page: &Page, mission: &Mission, agent: &Agent) -> Vec<Line> {
    let item = agent.item.and_then(|n| mission.list_of(&agent.parent).iter().find(|item| item.n == n));
    let mut lines = Vec::new();
    if let Some(item) = item {
        lines.push(some([("over", Some(page.say(word::QUESTS_ITS_STEP)))]));
        lines.push(some([("event", Some(item.title().into())), ("sign", Some(marked(item.mark).into())), ("at", Some(page.size(item)))]));
        lines.push(some([("quiet", Some(proof(page, item)))]));
    }
    lines.push(part(page, word::QUESTS_FACT_GOAL, &plain(&agent.goal)));
    if !agent.pad.is_empty() {
        lines.push(some([("over", Some(page.say(word::QUESTS_STEPS)))]));
        lines.extend(items(page, mission, &agent.name));
    }
    lines.push(part(page, word::QUESTS_IT_CALLED_BACK, &plain(&agent.came)));
    lines
}
