//! What the super agent's page has open, as tools: a mission, one who works on it, or a quest of before. Each
//! writes only what is open.

use chat::mission;
use chat::quest;
use chat::quest::depth::{Record as Whole, markdown};

use super::*;
use crate::quests::missions::PAGES;
use crate::tasks::Opened;

fn told(problem: engine::Error) -> String {
    problem.to_string()
}

tool! {
    /// Open a mission on the page Super agent, beside the map, or a quest of
    /// before, and say how it stands or what came of it. Without one what is
    /// open is closed, and every quest of before is said, a line each.
    fn open_quest(
        store: &dyn Store,
        /// The name of the mission or the quest; left out, none is open.
        quest: Option<String>,
        /// The name of one who works on the mission; left out, all of it.
        item: Option<String>,
        /// "log" (what was said and done), "goal", "files", "actions",
        /// "preview", "terminal", "numbers" (its prompts and what they took)
        /// or "prompt" (one of them). Left out: the log.
        page: Option<String>,
        /// The call that is unfolded, or the prompt, by its number from 1.
        step: Option<String>,
        /// A file of its folder, whose changed lines are shown; or a folder
        /// that is unfolded, with a / at its end.
        file: Option<String>,
    ) -> Result<String, String> {
        let some = |name: Option<String>| name.map(|name| name.trim().to_string()).filter(|name| !name.is_empty());
        let files = store.agents()?;
        let before = Opened::read(store);
        let Some(name) = some(quest) else {
            let line = |name: String| quest::quest(&files, &name).ok().map(|quest| format!("- {name}: {}{}", crate::quests::earlier::title(&quest), if quest.ended.is_some() { " (done)" } else { "" }));
            let lines: Vec<String> = quest::quests(&files).map_err(told)?.into_iter().filter_map(line).collect();
            Opened { all: before.all, ..Opened::default() }.keep(store)?;
            return Ok(if lines.is_empty() { "no quest of before".to_string() } else { lines.join("\n") });
        };
        let page = some(page).map(|page| PAGES.contains(&page.as_str()).then_some(page.clone()).ok_or(format!("{page}: no such page; there are {}", PAGES.join(", ")))).transpose()?;
        let step = some(step).map(|step| step.parse::<usize>().map_err(|_| format!("{step}: no number of a step"))).transpose()?;
        let item = some(item);
        let says = if mission::missions(&files).map_err(told)?.contains(&name) {
            let mission = mission::mission(&files, &name).map_err(told)?;
            item.as_ref().map(|item| mission.agent(item).map(|_| ())).transpose()?;
            format!("{name}: {}", super::missions::stands(&mission))
        } else {
            markdown(&Whole::read(&files, &name).map_err(told)?.dive())
        };
        Opened { quest: Some(name), item, page, step, file: some(file), all: before.all }.keep(store)?;
        Ok(says)
    }
}

tool! {
    /// List all that is done on the page Super agent, or only the last ones.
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
        Ok(if all { "all that is done is listed" } else { "the last that were done are listed" }.to_string())
    }
}
