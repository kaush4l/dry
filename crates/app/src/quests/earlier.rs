//! earlier.rs: the quests of before there were missions, to be read: each a line under the missions that are done, and
//! opened, what came of it. Nothing works on them.

use chat::quest::depth::{About, Record as Whole};
use chat::quest::watch::short;
use chat::quest::{self, Quest};
use dry_core::Record;
use dry_core::ui::word;

use super::missions::{Line, Page};
use crate::tasks::{Open, Task, some};

const TITLE: usize = 60;

pub fn title(quest: &Quest) -> String {
    quest.called.clone().unwrap_or_else(|| short(quest.wants.lines().next().unwrap_or_default(), TITLE))
}

/// The last one first.
pub fn quests(page: &Page) -> Vec<Task> {
    let read = |name: String| quest::quest(page.files, &name).ok();
    let mut every: Vec<Quest> = quest::quests(page.files).unwrap_or_default().into_iter().filter_map(read).collect();
    every.sort_by(|one, other| other.began.cmp(&one.began));
    let line = |quest: Quest| Task {
        name: title(&quest),
        sign: if quest.ended.is_some() { "good" } else { "left" },
        stands: quest.began.get(..10).unwrap_or_default().to_string(),
        is_stopped: quest.ended.is_none(),
        is_open: page.opened.quest.as_ref() == Some(&quest.name),
        id: quest.name,
        ..Task::default()
    };
    every.into_iter().map(line).collect()
}

pub fn open(page: &Page) -> Open {
    let Some(whole) = page.opened.quest.as_ref().and_then(|name| Whole::read(page.files, name).ok()) else { return Open::default() };
    let name = whole.quest.name.clone();
    let head = some([("quest", Some(name.clone())), ("name", Some(title(&whole.quest))), ("close", Some(page.say(word::QUESTS_CLOSE)))]);
    let part = |about: About, words: String| -> Line {
        let heading = match about {
            About::Made => word::QUESTS_MADE,
            About::Proved => word::QUESTS_PROVED,
            About::Chosen => word::QUESTS_CHOSEN,
            About::Open => word::QUESTS_OPEN,
            About::Answer => word::QUESTS_ANSWER,
            _ => return some([("said", Some(words))]),
        };
        some([("heading", Some(page.say(heading))), ("words", Some(words))])
    };
    let mut lines = vec![some([("heading", Some(page.say(word::QUESTS_YOU_ASKED))), ("words", Some(whole.quest.wants.clone()))])];
    lines.extend(whole.dive().into_iter().map(|one| part(one.about, one.words)));
    lines.push(some([("forget", Some(page.say(word::QUESTS_FORGET)))]));
    let lines = lines.into_iter().enumerate().map(|(n, line)| Record { id: format!("line-{n}"), values: [("quest".to_string(), name.clone())].into_iter().chain(line).collect() }).collect();
    Open { opened: vec![Record { id: name.clone(), values: head }], lines, ..Open::default() }
}
