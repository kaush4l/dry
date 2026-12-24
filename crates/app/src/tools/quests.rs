//! The super agent's page, as tools: what each writes is one record of a quest, or what the page has
//! open. None of them runs anything: the window that does the work looks after each (`crate::quests`).

use chat::quest::depth::{Record as Whole, markdown};
use chat::quest::{self, asks};

use super::*;
use crate::quests::shown::{Depth, Opened};

fn told(problem: engine::Error) -> String {
    problem.to_string()
}

tool! {
    /// Give the super agent something to do, in the person's own words. It
    /// answers it, asks, or has it made and tried; the page Super agent
    /// says how it goes and what came of it. With a quest, more is said to
    /// that one, at any time: it goes to the letter to all who work on it.
    fn give_quest(
        store: &dyn Store,
        /// What is wanted, as the person says it.
        wants: String,
        /// The name of a quest there is, to say more to it; left out, it is a
        /// new one.
        quest: Option<String>,
        /// The name of one item of that quest, as the page has it ("1.2"): it
        /// is sent back, with `wants` as the reason, and made again.
        item: Option<String>,
    ) -> Result<String, String> {
        let some = |name: Option<String>| name.filter(|name| !name.trim().is_empty());
        match (some(quest), some(item)) {
            (Some(name), Some(item)) => return quest::send_back(&store.agents()?, &name, &item, &wants).map(|()| format!("{name}: {item} is sent back")).map_err(told),
            (Some(name), None) => return quest::say(&store.agents()?, &name, &wants).map(|()| format!("{name}: said to all who work on it")).map_err(told),
            (None, Some(item)) => return Err(format!("{item}: say of which quest it is")),
            (None, None) => {}
        }
        let quest = quest::give(&store.agents()?, &wants, &[]).map_err(told)?;
        Ok(format!("{}: given to the super agent", quest.name))
    }
}

tool! {
    /// Answer what a quest asks the person: a yes to a command or a change,
    /// or one of the answers to a question. Whoever waits for it goes on.
    fn answer_quest(
        store: &dyn Store,
        /// The quest's name.
        quest: String,
        /// The number of its question, from 1, as the page has it.
        question: String,
        /// The number of the answer, from 1, in the order they are shown.
        answer: String,
    ) -> Result<String, String> {
        let number = |what: &str, words: &str| words.trim().parse::<usize>().ok().and_then(|n| n.checked_sub(1)).ok_or_else(|| format!("{words}: no number of {what}; they count from 1"));
        let (n, with) = (number("a question", &question)?, number("an answer", &answer)?);
        let files = store.agents()?;
        crate::quests::answer(&files, &quest, n, with)?;
        let asked = quest::quest(&files, &quest).map_err(told)?;
        Ok(format!("{quest}: answered: {}", asked.questions.get(n).and_then(asks::Question::answer).unwrap_or_default()))
    }
}

tool! {
    /// Stop a quest: who works on it lets go at once, and it goes on where it
    /// was when the person says so (go_on_with_quest).
    fn stop_quest(
        store: &dyn Store,
        /// The quest's name.
        quest: String,
    ) -> Result<String, String> {
        quest::stop(&store.agents()?, &quest, "").map_err(told)?;
        Ok(format!("{quest}: stopped"))
    }
}

tool! {
    /// Let a quest that was stopped, or could not go on, go on where it was.
    fn go_on_with_quest(
        store: &dyn Store,
        /// The quest's name.
        quest: String,
    ) -> Result<String, String> {
        quest::go_on(&store.agents()?, &quest).map_err(told)?;
        Ok(format!("{quest}: goes on"))
    }
}

tool! {
    /// Remove a quest that is done or stopped, with all that is kept of how it
    /// went. The files it made stay where they are.
    fn forget_quest(
        store: &dyn Store,
        /// The quest's name.
        quest: String,
    ) -> Result<String, String> {
        let files = store.agents()?;
        let kept = quest::quest(&files, &quest).map_err(told)?;
        if kept.ended.is_none() && kept.stopped.is_none() {
            return Err(format!("{quest}: it is worked on; stop it first"));
        }
        quest::forget(&files, &quest).map_err(told)?;
        Ok(format!("{quest}: forgotten; the files it made stay in {}", kept.folder()))
    }
}

tool! {
    /// Open a quest on the page Super agent, and say what came of it until
    /// now. Without a quest, every quest there is, a line each.
    fn open_quest(
        store: &dyn Store,
        /// The quest's name; left out, none is opened.
        quest: Option<String>,
        /// How deep: "nutshell" (two sentences), "dive" (half a page) or
        /// "deep dive" (all that is kept). Left empty, the quest is closed.
        depth: Option<String>,
    ) -> Result<String, String> {
        let files = store.agents()?;
        let Some(name) = quest.filter(|name| !name.trim().is_empty()) else {
            let line = |name: String| quest::quest(&files, &name).ok().map(|quest| format!("- {name}: {}{}", crate::quests::shown::title(&quest), if quest.ended.is_some() { " (done)" } else { "" }));
            let lines: Vec<String> = quest::quests(&files).map_err(told)?.into_iter().filter_map(line).collect();
            return Ok(if lines.is_empty() { "no quest yet".to_string() } else { lines.join("\n") });
        };
        let whole = Whole::read(&files, &name).map_err(told)?;
        let opened = Opened::read(store);
        let depth = depth.filter(|depth| !depth.trim().is_empty()).map(|depth| Depth::named(&depth)).transpose()?;
        Opened { quest: depth.map(|_| name.clone()), depth: depth.unwrap_or_default(), ..opened }.keep(store)?;
        Ok(depth.map_or(format!("{name}: closed"), |depth| markdown(&depth.parts(&whole))))
    }
}

tool! {
    /// List every quest that is done on the page Super agent, or only the last ones.
    fn show_done_quests(
        store: &dyn Store,
        /// "yes": every one. "no": the last ones.
        all: String,
    ) -> Result<String, String> {
        let all = match all.trim() {
            "yes" => true,
            "no" => false,
            other => return Err(format!("{other}: say yes or no")),
        };
        Opened { all, ..Opened::read(store) }.keep(store)?;
        Ok(if all { "every quest that is done is listed" } else { "the last quests that are done are listed" }.to_string())
    }
}
