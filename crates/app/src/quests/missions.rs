//! missions.rs: what the canvas is told of the missions, in the plain form of `crate::tasks`: each in a line, who works
//! on the one that is shown, what they ask the person, and the head of what is open.
//!
//! ```text
//!   the record of a mission ─┬─► a line, where another is shown
//!                            ├─► places: the mission ─► each of its features, with who leads it ─► who works for that one
//!                            ├─► questions: what only the person can answer, the one that waits longest first
//!                            └─► open: head and pages (`log.rs`, `goal.rs`, `files.rs`, `work.rs`, `numbers.rs`)
//! ```

use std::sync::Arc;

use chat::folder::Run;
use chat::mission::list::{Item, Mark, Size};
use chat::mission::{self, Agent, LEADS, Mission, Stands, State};
use chat::quest::moment::{Does, Moment};
use chat::quest::trace::{Prompt, trace};
use chat::quest::watch::short;
use dry_core::Record;
use dry_core::ui::{Language, Word, word};
use engine::Store as Files;
use engine::inference::took::Took;

use super::files::Folder;
use super::{earlier, files, goal, log, numbers, work};
use crate::moments::{self, long_as};
use crate::tasks::{Open, Opened, Spot, Task, Told, some};

/// The most answers a question has a button for.
const ANSWERS: usize = 4;
/// The most letters of the way back: it is one line on a phone too.
const PARENT: usize = 32;
/// The most letters of a name on the map, of a mission's name, and of what goes on.
const NAMED: usize = 46;
const TITLE: usize = 60;
const DOING: usize = 70;
/// And of those what a clock takes.
const CLOCK: usize = 14;

/// The pages of what is open.
pub const LOG: &str = "log";
pub const GOAL: &str = "goal";
pub const FILES: &str = "files";
pub const ACTIONS: &str = "actions";
pub const PREVIEW: &str = "preview";
pub const TERMINAL: &str = "terminal";
/// The two that have no name among the others: how long each prompt was and what it took, and one of them.
pub const NUMBERS: &str = "numbers";
pub const PROMPT: &str = "prompt";
pub const PAGES: [&str; 8] = [LOG, GOAL, FILES, ACTIONS, PREVIEW, TERMINAL, NUMBERS, PROMPT];

/// What a line of the page says, by the names of `ui/objects/loop-lines.md`.
pub type Line = Vec<(String, String)>;

/// What there is of a mission outside its record: on the computer that works on it.
pub trait Around {
    /// What this one does at this moment; none: nobody here knows.
    fn moment(&self, mission: &str, agent: &str) -> Option<Moment>;
    /// The folder as it is, held against how it was: that of all, or the copy this one works in.
    fn folder(&self, mission: &Mission, agent: Option<&Agent>) -> Folder;
    /// A file's text as it was and as it is; none where it was not there, is gone, or is no text.
    fn texts(&self, mission: &Mission, agent: Option<&Agent>, file: &str) -> (Option<String>, Option<String>);
    /// What it started and is there still, or ended.
    fn runs(&self, mission: &Mission) -> Vec<Run>;
    /// The last picture that was taken in its folder: its source, and what it is of.
    fn picture(&self, mission: &Mission) -> Option<(String, String)>;
}

pub struct Page<'a> {
    pub files: &'a Arc<dyn Files>,
    pub around: &'a dyn Around,
    pub opened: &'a Opened,
    pub say: &'static Language,
}

/// It waits for the person's answer; one that is stopped asks nothing until it goes on.
fn asks(mission: &Mission) -> bool {
    !mission.is_stopped() && mission.open_questions().next().is_some()
}

fn per_second(took: &Took) -> Option<u64> {
    (took.wrote? * 1000).checked_div(took.all?)
}

/// Nothing is left of it but what the person may want next.
pub fn is_done(mission: &Mission) -> bool {
    matches!(mission.state, State::Waits(_)) && mission.open_questions().next().is_none() && !mission.paper.ideas.is_empty() && mission.paper.ideas.iter().all(|idea| idea.mark == Mark::Made)
}

/// What it wants, in a line: the first sentence of its goal, or of the person's own words.
pub fn title(mission: &Mission) -> String {
    let wants = if mission.paper.goal.trim().is_empty() { &mission.paper.mission } else { &mission.paper.goal };
    let line = wants.lines().map(|line| line.trim_start_matches(['#', '-', ' '])).find(|line| !line.is_empty()).unwrap_or(&mission.name);
    short(line.split_once(". ").map_or(line, |(first, _)| first).trim_end_matches('.'), TITLE)
}

fn sign(stands: Stands) -> &'static str {
    match stands {
        Stands::AtWork => "now",
        Stands::Rests => "waits",
        Stands::Done => "good",
        Stands::Stuck => "stuck",
        Stands::Stopped => "off",
    }
}

pub fn marked(mark: Mark) -> &'static str {
    match mark {
        Mark::Open => "next",
        Mark::AtWork => "now",
        Mark::Made => "good",
        Mark::Stuck => "stuck",
    }
}

/// All that the canvas is told.
pub fn told(page: &Page, is_modelless: bool, notes: &mut Vec<String>) -> Told {
    let mut every = Vec::new();
    for name in mission::missions(page.files).unwrap_or_default() {
        match mission::mission(page.files, &name) {
            Ok(one) => every.push(one),
            Err(problem) => notes.push(problem.to_string()),
        }
    }
    every.sort_by(|one, other| one.began.cmp(&other.began));
    let (done, going): (Vec<&Mission>, Vec<&Mission>) = every.iter().partition(|one| is_done(one));
    let opened = every.iter().find(|one| page.opened.quest.as_ref() == Some(&one.name));
    // The one that is shown: what is open, else the last that somebody works on, else the last that is not done.
    let shown = opened.or_else(|| going.iter().copied().rfind(|one| one.state == State::AtWork)).or_else(|| going.last().copied());
    let mut asks: Vec<(String, Record)> = every.iter().filter_map(|one| page.question(one)).collect();
    asks.sort_by(|one, other| one.0.cmp(&other.0));
    let asks: Vec<Record> = asks.into_iter().map(|(_, asked)| asked).collect();
    let line = |one: &&Mission| page.task(one, shown.is_some_and(|shown| shown.name == one.name));
    let before = earlier::quests(page);
    let mut lines: Vec<Task> = done.iter().rev().map(line).collect();
    let every_done = lines.len() + before.len();
    lines.extend(before);
    lines.truncate(page.opened.most_done());
    let open = match opened {
        Some(one) => page.open(one, &asks),
        None => earlier::open(page),
    };
    // (Said once, over what it asks, and not with each command that waits.)
    let note = going.iter().find(|one| !one.is_stopped() && !one.cannot_hold.is_empty()).map(|one| page.say.fill(word::QUESTS_CANNOT_HOLD, &[("why", &one.cannot_hold)]));
    Told { note, going: going.iter().map(line).collect(), done: lines, every_done, places: shown.map(|one| page.places(one)).unwrap_or_default(), asks, open, is_modelless }
}

impl Page<'_> {
    pub fn say(&self, word: Word) -> String {
        self.say.say(word).to_string()
    }

    pub fn count(&self, count: usize, one: Word, many: Word) -> String {
        if count == 1 { self.say(one) } else { self.say.fill(many, &[("count", &crate::took::number(count as u64, self.say))]) }
    }

    pub fn calls(&self, calls: u32) -> String {
        self.count(calls as usize, word::QUESTS_CALLS_ONE, word::QUESTS_CALLS_MANY)
    }

    /// `10:21`
    pub fn time(at: &str) -> &str {
        at.get(11..16).unwrap_or_default()
    }

    /// The prompts of one, as they were sent.
    pub fn prompts(&self, mission: &Mission, agent: &str) -> Vec<Prompt> {
        trace(self.files, &mission.chat(agent)).ok().flatten().map(|trace| trace.prompts).unwrap_or_default()
    }

    /// `31 tokens/s`; none where whoever answered did not say it. The time is all of the answer's: what was written
    /// counts the thoughts, and those are made before its first word comes.
    pub fn speed(&self, took: &Took) -> Option<String> {
        let speed = per_second(took)?;
        Some(self.say.fill(word::QUESTS_SPEED, &[("count", &speed.to_string())]))
    }

    // ── Names, and how one stands ────────────────────────────────────────

    /// What one is called: by what it makes, as its maker's list has it.
    pub fn name(&self, mission: &Mission, agent: &str) -> String {
        if agent == LEADS {
            return self.say(word::QUESTS_ROLE_SUPER_AGENT);
        }
        let Ok(agent) = mission.agent(agent) else { return agent.to_string() };
        let made = agent.item.and_then(|n| mission.list_of(&agent.parent).iter().find(|item| item.n == n));
        let title = made.map(|item| item.title()).filter(|title| title.chars().count() <= NAMED);
        title.map_or_else(|| begins(&agent.name.replace('-', " ")), str::to_string)
    }

    fn is_at_work(mission: &Mission, agent: &Agent) -> bool {
        mission.state == State::AtWork && agent.stands == Stands::AtWork
    }

    /// What it does at this moment, in a line.
    pub fn doing(&self, mission: &Mission, agent: &Agent) -> Option<String> {
        if !Self::is_at_work(mission, agent) {
            return None;
        }
        let said = |moment: Moment| {
            let does = match (&moment.does, &moment.words) {
                (Does::Runs(call), given) => format!("{call}({})", given.as_deref().unwrap_or_default()),
                _ => moments::now(&moment, None, self.say).split(" · ").next().unwrap_or_default().to_string(),
            };
            match moments::goes_on(&moment) {
                Some(seconds) => format!("{} · {}", short(&mission::list::one_line(&does), DOING - CLOCK), long_as(seconds, self.say)),
                None => does,
            }
        };
        let status = || agent.status.as_ref().map(|status| status.now.clone()).filter(|now| !now.is_empty());
        let line = self.around.moment(&mission.name, &agent.name).map(said).or_else(status).unwrap_or_else(|| self.say(word::QUESTS_GETS_READY));
        Some(short(&mission::list::one_line(&line), DOING))
    }

    /// `31 tokens/s · 24 s · 12 calls`: of one that is over without the speed.
    fn took(&self, mission: &Mission, agent: &Agent) -> String {
        let speed = Self::is_at_work(mission, agent).then(|| self.prompts(mission, &agent.name).iter().rev().find_map(|prompt| self.speed(prompt.took.as_ref()?))).flatten();
        let long = (agent.used.seconds > 0).then(|| long_as(agent.used.seconds, self.say));
        [speed, long, Some(self.calls(agent.calls))].into_iter().flatten().collect::<Vec<_>>().join(" · ")
    }

    /// `small · about 12 calls`; once it is made, `9 calls, about 12 thought`.
    pub fn size(&self, item: &Item) -> String {
        let size = item.size.map(|size| self.say(match size {
            Size::Small => word::QUESTS_SIZE_SMALL,
            Size::Middle => word::QUESTS_SIZE_MIDDLE,
            Size::Large => word::QUESTS_SIZE_LARGE,
        }));
        let calls = match (item.took, item.calls) {
            (Some(took), Some(most)) => Some(self.say.fill(word::QUESTS_TOOK_OF, &[("took", &took.to_string()), ("count", &most.to_string())])),
            (Some(took), None) => Some(self.calls(took)),
            (None, Some(most)) => Some(self.say.fill(word::QUESTS_ABOUT_CALLS, &[("count", &most.to_string())])),
            (None, None) => None,
        };
        [size, calls].into_iter().flatten().collect::<Vec<_>>().join(" · ")
    }

    /// How a mission stands, in a few words.
    pub fn stands(&self, mission: &Mission) -> String {
        let (all, made) = (mission.paper.ideas.len(), mission.paper.ideas.iter().filter(|idea| idea.mark == Mark::Made).count());
        let how = match &mission.state {
            _ if asks(mission) => Some(self.say(word::QUESTS_WAITS)),
            State::AtWork => None,
            State::Waits(_) if is_done(mission) => None,
            State::Waits(_) => Some(self.say(word::QUESTS_MISSION_RESTS)),
            State::Stopped(_) if mission.is_ending => Some(self.say(word::QUESTS_IS_ENDING)),
            State::Stopped(why) if why.is_empty() => Some(self.say(word::QUESTS_STOPPED)),
            State::Stopped(_) => Some(self.say(word::QUESTS_SIGN_STUCK)),
        };
        let made = (all > 0).then(|| self.say.fill(word::QUESTS_MADE_OF, &[("made", &made.to_string()), ("all", &all.to_string())]));
        // (By size, and only what was proved.)
        let share = mission.progress().filter(|share| *share > 0 && *share < 100).map(|share| self.say.fill(word::QUESTS_SHARE, &[("share", &share.to_string())]));
        let seconds = mission.used().1.seconds;
        [how, made, share, (seconds > 0).then(|| long_as(seconds, self.say))].into_iter().flatten().collect::<Vec<_>>().join(" · ")
    }

    fn stands_sign(&self, mission: &Mission) -> &'static str {
        match &mission.state {
            _ if asks(mission) => "you",
            State::AtWork => "now",
            State::Waits(_) if is_done(mission) => "good",
            State::Waits(_) => "waits",
            State::Stopped(why) if why.is_empty() => "off",
            State::Stopped(_) => "stuck",
        }
    }

    fn needs(mission: &Mission) -> bool {
        asks(mission) || matches!(&mission.state, State::Stopped(why) if !why.is_empty())
    }

    /// The button that starts what it made, or ends that.
    fn run_end(&self, mission: &Mission) -> (Option<String>, Option<String>) {
        let has = !mission.opens.is_empty();
        ((has && !mission.is_open).then(|| self.say(word::QUESTS_MISSION_RUN)), mission.is_open.then(|| self.say(word::QUESTS_MISSION_END)))
    }

    fn task(&self, mission: &Mission, is_on_the_map: bool) -> Task {
        let (run, end) = self.run_end(mission);
        Task {
            id: mission.name.clone(),
            name: title(mission),
            sign: self.stands_sign(mission),
            stands: self.stands(mission),
            is_at_work: mission.state == State::AtWork,
            // (Between two turns nobody is, and it goes on all the same.)
            at_it: if mission.state == State::AtWork { mission.crew.iter().filter(|agent| Self::is_at_work(mission, agent)).count().max(1) } else { 0 },
            needs: Self::needs(mission),
            is_stopped: mission.is_stopped(),
            is_on_the_map,
            is_open: self.opened.quest.as_ref() == Some(&mission.name),
            run,
            end,
        }
    }

    // ── Who works on it ──────────────────────────────────────────────────

    fn places(&self, mission: &Mission) -> Vec<Spot> {
        let is_open = |item: Option<&str>| {
            let is_it = self.opened.quest.as_ref() == Some(&mission.name) && self.opened.item.as_deref() == item;
            // (From a page that has no name among the others one step leads back to the first.)
            is_it.then(|| if matches!(self.opened.page.as_deref(), Some(NUMBERS | PROMPT)) { LOG } else { "yes" }.to_string())
        };
        let leads = mission.agent(LEADS).ok();
        let mut spots = vec![Spot {
            task: mission.name.clone(),
            name: title(mission),
            sign: self.stands_sign(mission),
            doing: leads.and_then(|leads| self.doing(mission, leads)).or_else(|| (mission.state == State::AtWork).then(|| self.say(word::QUESTS_WAITS_FOR_ITS_OWN))),
            foot: Some(self.stands(mission)),
            key: LEADS.into(),
            is_at_work: mission.state == State::AtWork,
            needs: Self::needs(mission),
            open: is_open(None),
            ..Spot::default()
        }];
        let asks = |name: &str| asks(mission) && mission.open_questions().any(|(_, question)| question.from == name);
        let one = |agent: &Agent, item: Option<&Item>| {
            let is_at_work = Self::is_at_work(mission, agent);
            let is_let_go = mission.is_stopped() && !agent.stands.is_over();
            // (Its proof counts, not its word: until then what it made is only said. And what was made in the end is made,
            // whoever did it: one that got stuck at it before is nothing to look at.)
            let is_made = !is_at_work && item.is_some_and(|item| item.mark == Mark::Made);
            let sign = match item {
                _ if asks(&agent.name) => "you",
                _ if is_made => "good",
                _ if is_let_go => "off",
                Some(item) if agent.stands == Stands::Done && item.mark != Mark::Made => "made",
                _ => sign(agent.stands),
            };
            let stuck = || (agent.stands == Stands::Stuck && !is_made).then(|| short(&mission::list::one_line(agent.status.as_ref().map(|status| status.stuck.as_str()).filter(|stuck| !stuck.is_empty()).unwrap_or(&agent.came)), DOING));
            Spot {
                task: mission.name.clone(),
                item: Some(agent.name.clone()),
                page: None,
                name: self.name(mission, &agent.name),
                sign,
                doing: self.doing(mission, agent).or_else(stuck),
                foot: Some(self.took(mission, agent)),
                key: agent.name.clone(),
                within: Some(agent.parent.clone()),
                after: Vec::new(),
                is_at_work,
                needs: asks(&agent.name),
                open: is_open(Some(&agent.name)),
            }
        };
        // Who has an item now: the last that was made for it.
        let has = |parent: &str, n: usize| mission.crew.iter().rfind(|agent| agent.parent == parent && agent.item == Some(n));
        let key = |idea: &Item| has(LEADS, idea.n).map_or_else(|| format!("idea-{}", idea.n), |agent| agent.name.clone());
        for idea in &mission.paper.ideas {
            let after: Vec<String> = mission.paper.ideas.iter().filter(|other| idea.needs.contains(&other.n)).map(key).collect();
            let spot = match has(LEADS, idea.n) {
                Some(agent) => one(agent, Some(idea)),
                None => Spot { task: mission.name.clone(), page: Some(GOAL.into()), name: short(idea.title(), NAMED), sign: marked(idea.mark), foot: Some(self.size(idea)), key: key(idea), within: Some(LEADS.into()), ..Spot::default() },
            };
            // (One that was cut short has the name its lead gave it, and no feature's: then the feature's is said.)
            let name = if spot.item.is_some() { short(idea.title(), NAMED) } else { spot.name };
            spots.push(Spot { name, after, ..spot });
        }
        for agent in mission.crew.iter().filter(|agent| agent.name != LEADS) {
            let item = agent.item.and_then(|n| mission.list_of(&agent.parent).iter().find(|item| item.n == n));
            let is_there = spots.iter().any(|spot| spot.key == agent.name);
            let is_the_last = agent.item.is_none_or(|n| has(&agent.parent, n).is_some_and(|last| last.name == agent.name));
            if !is_there && is_the_last {
                let needs = item.map(|item| item.needs.clone()).unwrap_or_default();
                let after = needs.iter().filter_map(|n| Some(has(&agent.parent, *n)?.name.clone())).collect();
                spots.push(Spot { after, ..one(agent, item) });
            }
        }
        spots
    }

    // ── What it asks ─────────────────────────────────────────────────────

    /// What only the person can answer: the oldest question of it, or why it could not go on; with since when.
    fn question(&self, mission: &Mission) -> Option<(String, Record)> {
        let of = |values: Line| Record { id: mission.name.clone(), values };
        let quest = ("quest", Some(mission.name.clone()));
        if let State::Stopped(why) = &mission.state {
            let asks = (!why.is_empty()).then(|| format!("{}: {}", title(mission), self.say.fill(word::QUESTS_WRONG, &[("why", why)])))?;
            let values = some([quest, ("asks", Some(asks)), ("go-on", Some(self.say(word::QUESTS_GO_ON))), ("forget", Some(self.say(word::QUESTS_FORGET)))]);
            return Some((mission.began.clone(), of(values)));
        }
        let (n, question) = mission.open_questions().next()?;
        let what = match &question.command {
            Some(_) => self.say(word::QUESTS_MAY_RUN),
            None => question.what.clone(),
        };
        let mut values = some([quest, ("asks", Some(format!("{}: {what}", self.name(mission, &question.from)))), ("thing", question.command.clone()), ("question", Some((n + 1).to_string()))]);
        // (The first answer is the one that is advised; a yes to a command is never.)
        let name = |at: usize| if at == 0 && question.command.is_none() { "advised-1".to_string() } else { format!("answer-{}", at + 1) };
        let answer = |answer: &String| match (question.command.is_some(), answer.as_str()) {
            (true, "yes") => self.say(word::QUESTS_YES),
            (true, "no") => self.say(word::QUESTS_NO),
            _ => answer.clone(),
        };
        if question.command.is_none() {
            values.extend(some([("own", Some(self.say(word::QUESTS_OWN_ANSWER))), ("own-send", Some(self.say(word::QUESTS_OWN_SEND)))]));
        }
        values.extend(question.answers.iter().take(ANSWERS).enumerate().map(|(at, words)| (name(at), answer(words))));
        Some((question.at.clone(), of(values)))
    }

    // ── What is open ─────────────────────────────────────────────────────

    fn open(&self, mission: &Mission, asks: &[Record]) -> Open {
        let agent = self.opened.item.as_deref().and_then(|name| mission.agent(name).ok()).filter(|agent| agent.name != LEADS);
        let id = format!("{}/{}", mission.name, agent.map_or("", |agent| &agent.name));
        let page = self.opened.page.as_deref().unwrap_or(LOG);
        let is_at_numbers = matches!(page, NUMBERS | PROMPT);
        let who = agent.or_else(|| mission.agent(LEADS).ok());
        let took = match agent {
            Some(agent) => format!("{} · {}", agent.role, self.took(mission, agent)),
            None => numbers::of_all(self, mission),
        };
        let is_going = !mission.is_stopped() && !is_done(mission);
        let head = some([
            ("quest", Some(mission.name.clone())),
            ("item", agent.map(|agent| agent.name.clone())),
            ("name", Some(agent.map_or_else(|| title(mission), |agent| self.name(mission, &agent.name)))),
            ("parent", agent.map(|_| format!("‹ {}", chat::quest::watch::short(&title(mission), PARENT)))),
            ("close", Some(self.say(word::QUESTS_CLOSE))),
            ("stop", (is_going && agent.is_none()).then(|| self.say(word::QUESTS_STOP))),
            ("go-on", (mission.is_stopped() && agent.is_none()).then(|| self.say(word::QUESTS_GO_ON))),
            ("took", Some(took)),
            ("took-open", is_at_numbers.then(|| LOG.to_string())),
            ("took-page", Some(if is_at_numbers { LOG } else { NUMBERS }.into())),
            ("say", Some(self.say(if agent.is_some() { word::QUESTS_SAY_TO_IT } else { word::QUESTS_SAY_ABOUT_IT }))),
            ("tell", Some(self.say(word::QUESTS_TELL))),
        ]);
        let mut lines = match page {
            GOAL => agent.map_or_else(|| goal::of_all(self, mission), |agent| goal::of_one(self, mission, agent)),
            FILES => files::lines(self, mission, agent),
            ACTIONS => log::actions(self, mission, agent),
            PREVIEW => work::preview(self, mission),
            TERMINAL => work::terminal(self, mission),
            NUMBERS => numbers::lines(self, mission, agent),
            PROMPT => who.map(|who| numbers::prompt(self, mission, who)).unwrap_or_default(),
            _ => who.map(|who| log::lines(self, mission, who)).unwrap_or_default(),
        };
        let item = agent.map(|agent| ("item".to_string(), agent.name.clone()));
        let lines = lines.drain(..).filter(|line| !line.is_empty()).enumerate().map(|(n, line)| {
            let has_item = line.iter().any(|(name, _)| name == "item");
            let mut values = vec![("quest".to_string(), mission.name.clone())];
            values.extend(item.clone().filter(|_| !has_item));
            // (An empty one leads to all of it.)
            values.extend(line.into_iter().filter(|(name, words)| name != "item" || !words.is_empty()));
            Record { id: format!("{page}-{n}"), values }
        });
        let lines: Vec<Record> = lines.collect();
        let (log, lines) = if page == LOG { (lines, Vec::new()) } else { (Vec::new(), lines) };
        let asks = asks.iter().filter(|asked| asked.id == mission.name).cloned().collect();
        Open { opened: vec![Record { id, values: head }], asks, tabs: self.tabs(mission, agent, page), log, lines }
    }

    /// Each page once it has something.
    fn tabs(&self, mission: &Mission, agent: Option<&Agent>, page: &str) -> Vec<Record> {
        let has_calls = agent.map_or_else(|| mission.used().0 > 0, |agent| agent.calls > 0);
        let has_runs = agent.is_none() && (page == TERMINAL || has_calls && !self.around.runs(mission).is_empty());
        let every = [
            (LOG, word::QUESTS_LOG, true),
            (GOAL, word::QUESTS_PART_GOAL, true),
            (FILES, word::QUESTS_FILES, has_calls),
            (ACTIONS, word::QUESTS_ACTIONS, has_calls),
            (PREVIEW, word::QUESTS_PREVIEW, agent.is_none() && (!mission.opens.is_empty() || page == PREVIEW)),
            (TERMINAL, word::QUESTS_TERMINAL, has_runs),
        ];
        let tab = |(name, text, _): (&str, Word, bool)| {
            let values = some([("text", Some(self.say(text))), ("quest", Some(mission.name.clone())), ("page", Some(name.into())), ("open", (name == page).then(|| "yes".into())), ("item", agent.map(|agent| agent.name.clone()))]);
            Record { id: name.into(), values }
        };
        every.into_iter().filter(|(.., is_there)| *is_there).map(tab).collect()
    }
}

/// With a large letter, where it begins a line.
pub fn begins(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What needs the person is what they can answer there: a stopped one shows no question, so it counts as none.
    #[test]
    fn a_stopped_mission_needs_nobody_though_it_had_asked() {
        let files: Arc<dyn Files> = Arc::new(engine::Markdown::new(Arc::new(engine::Memory::default())));
        let name = mission::begin(&files, "A shop", None, mission::May::default(), Vec::new(), None).unwrap().name;
        let after = |state: State| {
            mission::change(&files, &name, |mission| {
                mission.asked = vec![mission::Question { what: "Blue?".into(), ..mission::Question::default() }];
                mission.state = state;
                Ok(())
            })
            .unwrap();
            Page::needs(&mission::mission(&files, &name).unwrap())
        };
        assert!(after(State::Waits("a question".into())) && !after(State::Stopped(String::new())) && after(State::Stopped("no room on the disk".into())));
    }

    /// Three commands may wait: why they do stands over them once, and nowhere where none does.
    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn why_every_command_waits_is_said_once_over_the_questions() {
        let note = |name: &str| {
            let sample = crate::quests::sample::EVERY.iter().find(|(known, _)| *known == name).unwrap().1;
            sample.shown().said.into_iter().find(|(part, _)| part == "note").map(|(_, words)| words).unwrap_or_default()
        };
        assert!(note("asks-command").contains("each one waits for your yes. Why: bwrap is there, and the system refuses it"), "{}", note("asks-command"));
        assert!(note("asks-command").ends_with("docs/super-agent.md, section 10.") && note("asks").is_empty());
    }

    /// Thoughts are written before the first word is there: 36 tokens in 1311 ms, of which 1300 went by before it, are
    /// no 3272 in a second.
    #[test]
    fn a_speed_is_that_of_the_whole_answer() {
        let took = |wrote, all| per_second(&Took { wrote, first: Some(1300), all, ..Took::default() });
        assert_eq!((took(Some(36), Some(1311)), took(Some(36), None), took(Some(36), Some(0))), (Some(27), None, None));
    }
}
