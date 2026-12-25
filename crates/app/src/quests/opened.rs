//! opened.rs: what is open beside the map: a task, one of its parts, or the super agent itself. In short, for whoever
//! wants to know where it stands; and in its details, for whoever wants to know how: step by step, what
//! it wrote, how it was judged, and who does it with what.
//!
//! ```text
//!   the record and its jobs ─► in short: where it stands, what comes next, what you asked
//!   a turn's messages (`steps.rs`) ─► its steps, what it wrote, and how whoever tried it found it
//!   the item's own record ─► against what it was judged, and what was off
//! ```
//!
//! Each is a list of lines (`loop-lines`), of which `ui/components/loop-line.md` says how one looks.

use chat::job::{Item, Job, State};
use chat::quest::depth::About;
use chat::quest::how::How;
use chat::quest::watch::short;
use chat::quest::{self, Nudge, Quest, Turn};
use chat::which;
use dry_core::diff::Diff;
use dry_core::ui::{Word, word};
use dry_core::Record;
use engine::Called;

use super::shown::{Loop, Page, SAID, alone, called, time, title};
use super::steps::{self, Change, Judged, Step, Steps};
use crate::moments;
use crate::tasks::{LEAD, Open, Side, begins, some};

/// The lines of a text that stand there before the rest is asked for.
const LINES: usize = 12;
/// The same of a file.
const FILE_LINES: usize = 24;
/// How many things the super agent did last are told in short.
const LAST_DID: usize = 5;
/// The pages of the details.
const PAGES: [(&str, Word); 4] = [("steps", word::QUESTS_STEPS), ("files", word::QUESTS_FILES), ("judged", word::QUESTS_JUDGED), ("about", word::QUESTS_FACTS)];

/// The lines of a page, as they are put together.
#[derive(Default)]
struct Lines(Vec<Record>);

impl Lines {
    fn add<const N: usize>(&mut self, values: [(&str, Option<String>); N]) {
        let mut values = some(values);
        // When and by whom stands with what it is about; with no words under it, that is a line of its own.
        if let Some(at) = values.iter().position(|(name, _)| name == "aside") {
            let (_, aside) = values.remove(at);
            match values.iter_mut().find(|(name, _)| name == "heading") {
                Some((_, heading)) => *heading = format!("{heading} · {aside}"),
                None => values.push(("heading".into(), aside)),
            }
        }
        if !values.iter().any(|(name, _)| name == "words") && let Some((name, _)) = values.iter_mut().find(|(name, _)| name == "heading") {
            *name = "over".into();
        }
        if !values.is_empty() {
            self.0.push(Record { id: format!("line-{}", self.0.len()), values });
        }
    }

    /// Words with what they are about over them.
    fn said(&mut self, heading: &str, words: Option<String>) {
        if let Some(words) = words.filter(|words| !words.trim().is_empty()) {
            self.add([("heading", Some(heading.to_string())), ("words", Some(words))]);
        }
    }
}

/// What is open: the task, its part where it is one, and the turns that are about it, each with its number.
struct Of<'a> {
    one: &'a Loop<'a>,
    item: Option<(&'a Job, usize, &'a Item)>,
    /// The part's name, where a part is open and not the task it is all of.
    part: Option<String>,
    turns: Vec<(usize, &'a Turn)>,
}

impl<'a> Of<'a> {
    fn quest(&self) -> &'a Quest {
        self.one.quest
    }

    /// Its turns by the time it was made: one is over when somebody makes it again after it was tried.
    fn tries(&self) -> Vec<Vec<(usize, &'a Turn)>> {
        let mut tries: Vec<Vec<(usize, &Turn)>> = Vec::new();
        for (n, turn) in &self.turns {
            let is_new = tries.last().and_then(|last| last.last()).is_none_or(|(_, last)| last.is_trying && !turn.is_trying);
            if is_new && self.item.is_some() || tries.is_empty() {
                tries.push(Vec::new());
            }
            tries.last_mut().expect("one was begun").push((*n, turn));
        }
        tries
    }
}

/// Cut to so many lines, and how many there are where it was.
fn cut(text: &str, most: usize, whole: bool) -> (String, Option<usize>) {
    let count = text.lines().count();
    if whole || count <= most { (text.to_string(), None) } else { (text.lines().take(most).collect::<Vec<_>>().join("\n"), Some(count)) }
}

fn quoted(words: &str) -> String {
    format!("“{}”", words.trim())
}

impl Page<'_> {
    fn say(&self, word: Word) -> String {
        self.say.say(word).to_string()
    }

    /// `7,627`, as the language writes it.
    fn number(&self, number: usize) -> String {
        let digits = number.to_string();
        let mark = self.say.say(word::QUESTS_THOUSANDS);
        let parts: Vec<&str> = digits.as_bytes().rchunks(3).rev().map(|part| std::str::from_utf8(part).unwrap_or_default()).collect();
        parts.join(mark)
    }

    fn sides(&self, quest: &str, item: Option<&str>) -> Vec<Record> {
        let side = self.by.opened.side;
        let one = |is: Side, name: Word| {
            let values = [("text", Some(self.say(name))), ("quest", Some(quest.to_string())), ("item", item.map(str::to_string)), ("side", Some(is.name().to_string())), ("open", (is == side).then(|| "yes".into()))];
            Record { id: is.name().to_string(), values: some(values) }
        };
        vec![one(Side::Short, word::QUESTS_IN_SHORT), one(Side::Details, word::QUESTS_DETAILS)]
    }

    fn tabs(&self, quest: &str, item: Option<&str>, page: &str, pages: &[&str]) -> Vec<Record> {
        let every = PAGES.iter().filter(|(name, _)| pages.contains(name));
        every
            .map(|(name, says)| {
                let values = [("text", Some(self.say(*says))), ("quest", Some(quest.to_string())), ("item", item.map(str::to_string)), ("page", Some(name.to_string())), ("open", (*name == page).then(|| "yes".into()))];
                Record { id: name.to_string(), values: some(values) }
            })
            .collect()
    }

    /// The page that is open: the one that was asked for, else how it was judged where something was wrong with it.
    fn page<'a>(&'a self, pages: &[&'a str], is_judged: bool) -> &'a str {
        let asked = self.by.opened.page.as_deref().filter(|page| pages.contains(page));
        asked.unwrap_or(if is_judged && pages.contains(&"judged") { "judged" } else { "steps" })
    }

    // ── A task, or a part of it ──────────────────────────────────────────

    pub(super) fn open(&self, one: &Loop, needs: Option<&Record>) -> Open {
        let (quest, opened) = (one.quest, self.by.opened);
        let items = self.placed(one);
        let asked = opened.item.as_deref().and_then(|name| {
            let every = one.whole.iter().flat_map(|whole| &whole.jobs).flat_map(|job| job.numbered().map(move |(n, item)| (job, n, item)));
            every.into_iter().find(|(job, n, _)| quest::name_of(&job.name, *n) == name)
        });
        let sole = match &items[..] {
            [only] => Some(*only),
            _ => None,
        };
        let part = asked.filter(|asked| sole.is_none_or(|sole| !std::ptr::eq(sole.2, asked.2))).map(|(_, _, item)| called(item));
        let item = asked.or(sole);
        let is_its = |turn: &Turn| match item {
            Some((job, n, _)) => (turn.job.as_str(), turn.item) == (job.name.as_str(), n),
            None => turn.item == 0,
        };
        let turns = quest.turns.iter().enumerate().filter(|(_, turn)| is_its(turn)).map(|(at, turn)| (at + 1, turn)).collect();
        let of = Of { one, item, part, turns };
        let tries = of.tries();
        // (Of those that are looked at, the one that was picked; else the last.)
        let at = opened.turn.and_then(|picked| tries.iter().position(|each| each.iter().any(|(n, _)| *n == picked))).unwrap_or(tries.len().saturating_sub(1));
        let is_last = at + 1 >= tries.len();
        let its_try: &[(usize, &Turn)] = tries.get(at).map_or(&[], Vec::as_slice);
        let turn = match opened.turn {
            // (Who has not begun has no turn.)
            Some(0) => None,
            picked => its_try.iter().find(|(n, _)| Some(*n) == picked).or(its_try.last()).copied(),
        };
        let is_judged = item.is_some_and(|(job, n, item)| item.why_again().is_some() && !matches!(item.state, State::Done { .. }) || quest.nudges.iter().any(|nudge| (nudge.job.as_str(), nudge.item) == (job.name.as_str(), n) && nudge.helped != Some(true)) && one.turn(job, n).is_some());
        let pages: Vec<&str> = PAGES.iter().map(|(name, _)| *name).collect();
        let page = self.page(&pages, is_judged);
        let name = opened.item.as_deref();
        let is_short = opened.side == Side::Short;
        let mut lines = Lines::default();
        match (is_short, page) {
            (true, _) => self.short(&of, &mut lines),
            (_, "steps") => self.steps_of(&of, turn, &mut lines),
            (_, "files") => self.files_of(&of, turn, &mut lines),
            (_, "judged") => self.judged(&of, its_try, is_last, &mut lines),
            _ => self.about(&of, turn, &mut lines),
        }
        for line in &mut lines.0 {
            if !line.values.iter().any(|(name, _)| name == "quest") {
                line.values.push(("quest".into(), quest.name.clone()));
                line.values.extend(name.map(|item| ("item".into(), item.to_string())));
            }
        }
        Open {
            opened: vec![self.head(&of)],
            asks: needs.into_iter().cloned().collect(),
            tries: if tries.len() > 1 { self.tries(&of, &tries, at) } else { Vec::new() },
            who: self.who_of(&of, its_try, is_last, turn.map(|(n, _)| n).filter(|_| !is_short)),
            sides: self.sides(&quest.name, name),
            tabs: if is_short { Vec::new() } else { self.tabs(&quest.name, name, page, &pages) },
            lines: lines.0,
        }
    }

    fn head(&self, of: &Of) -> Record {
        let quest = of.quest();
        let is_over = quest.ended.is_some();
        let good = of.item.filter(|(_, _, item)| matches!(item.state, State::Done { .. } | State::NotTried { .. })).filter(|_| of.part.is_some() || is_over);
        let is_here = self.by.place != crate::tasks::Place::Elsewhere;
        let several = self.placed(of.one).len();
        let hear = match (good.is_some() || is_over, several) {
            (true, _) => self.say(word::QUESTS_THEN_AGAIN),
            (_, 2..) => self.say.fill(word::QUESTS_ALL_HEAR, &[("count", &several.to_string())]),
            _ => self.say(word::QUESTS_ONE_HEARS),
        };
        let (say, tell) = if good.is_some() { (word::QUESTS_SEND_BACK_SAY, word::QUESTS_SEND_BACK) } else { (word::QUESTS_SAY_MORE, word::QUESTS_TELL) };
        let can = |word: Word, is: bool| (is && is_here).then(|| self.say(word));
        let trail = self.trail(of);
        let values = [
            ("quest", Some(quest.name.clone())),
            ("name", Some(of.part.clone().unwrap_or_else(|| title(quest)))),
            ("parent", of.part.as_ref().map(|_| title(quest))),
            ("close", Some(self.say(word::QUESTS_CLOSE))),
            ("map", Some(self.say(word::QUESTS_THE_MAP))),
            ("trail", Some(trail)),
            ("say", Some(self.say(say))),
            ("tell", Some(self.say(tell))),
            ("back", good.map(|(job, n, _)| quest::name_of(&job.name, n))),
            ("hear", Some(hear)),
            ("stop", can(word::QUESTS_STOP_ALL, !is_over && quest.stopped.is_none())),
            ("go-on", can(word::QUESTS_GO_ON, !is_over && quest.stopped.as_deref() == Some(""))),
            ("forget", can(word::QUESTS_FORGET, is_over || quest.stopped.as_deref() == Some(""))),
        ];
        Record { id: format!("{}{}", quest.name, self.by.opened.item.as_deref().map(|item| format!("/{item}")).unwrap_or_default()), values: some(values) }
    }

    /// The signs of who works on it, for where the map is not to be seen.
    fn trail(&self, of: &Of) -> String {
        let steps = match of.item {
            Some((job, n, item)) => self.makers(of.one, job, n, item),
            None => self.placed(of.one).into_iter().map(|(job, n, item)| (self.makers(of.one, job, n, item).last().map_or("next", |(sign, _)| *sign), called(item))).collect(),
        };
        steps.iter().map(|(sign, name)| format!("{}: {name}", sign.split(' ').next().unwrap_or_default())).collect::<Vec<_>>().join("\n")
    }

    fn tries(&self, of: &Of, tries: &[Vec<(usize, &Turn)>], open: usize) -> Vec<Record> {
        let one = |(at, each): (usize, &Vec<(usize, &Turn)>)| {
            let about = match self.judged_in(of, each) {
                Some(judged) => self.say(match judged.found {
                    How::Right => word::QUESTS_SIGN_GOOD,
                    How::Wrong => word::QUESTS_SIGN_WRONG,
                    _ => word::QUESTS_SIGN_UNTRIED,
                }),
                // (How it stands just now is said below: this keeps its width.)
                None => of.item.filter(|_| at + 1 == tries.len()).map(|(job, n, item)| match of.one.turn(job, n) {
                    Some(turn) => self.say(if turn.is_trying { word::QUESTS_IS_TRIED } else { word::QUESTS_IS_MADE }),
                    None => self.stands(of.one, job, n, item),
                }).unwrap_or_default(),
            };
            let values = [("text", Some(self.say.fill(word::QUESTS_TRY_N, &[("number", &(at + 1).to_string())]))), ("about", Some(about)), ("quest", Some(of.quest().name.clone())), ("item", self.by.opened.item.clone()), ("turn", each.last().map(|(n, _)| n.to_string())), ("open", (at == open).then(|| "yes".into()))];
            Record { id: format!("try-{}", at + 1), values: some(values) }
        };
        tries.iter().enumerate().map(one).collect()
    }

    /// Who made it that time, and who tried it: each opens its own turn.
    fn who_of(&self, of: &Of, its_try: &[(usize, &Turn)], is_last: bool, open: Option<usize>) -> Vec<Record> {
        let Some((job, n, item)) = of.item else { return Vec::new() };
        let last = |is_trying: bool| its_try.iter().rev().find(|(_, turn)| turn.is_trying == is_trying);
        let now = self.makers(of.one, job, n, item);
        let is_none = self.by.opened.turn == Some(0) && self.by.opened.side == Side::Details;
        [false, true]
            .into_iter()
            .map(|is_trying| {
                let turn = last(is_trying);
                let (sign, name) = match (is_last, turn) {
                    (false, Some((_, turn))) => (if is_trying { "wrong" } else { "made" }, self.role(&turn.role)),
                    _ if is_trying => now.last().cloned().unwrap_or(("next", String::new())),
                    _ => now[0].clone(),
                };
                let sign = sign.split(' ').next().unwrap_or_default().to_string();
                let is_open = turn.map_or(is_none, |(n, _)| Some(*n) == open);
                let values = [("text", Some(name)), ("sign", Some(sign)), ("quest", Some(of.quest().name.clone())), ("item", self.by.opened.item.clone()), ("side", Some("details".into())), ("turn", Some(turn.map_or(0, |(n, _)| *n).to_string())), ("open", is_open.then(|| "yes".into()))];
                Record { id: if is_trying { "tries-it" } else { "makes-it" }.to_string(), values: some(values) }
            })
            .collect()
    }

    // ── In short ─────────────────────────────────────────────────────────

    fn short(&self, of: &Of, lines: &mut Lines) {
        let quest = of.quest();
        if quest.ended.is_some() && of.part.is_none() {
            return self.short_done(of, lines);
        }
        let (words, last) = match of.item {
            Some((job, n, item)) => self.where_it_stands(of.one, job, n, item),
            // (How each of several stands is said by itself, right below.)
            None => {
                let stands = self.stands_whole(of.one);
                let stands = if self.placed(of.one).len() > 1 { stands.split(" · ").next().unwrap_or_default() } else { &stands };
                (format!("{}.", begins(stands)), None)
            }
        };
        lines.add([("heading", Some(self.say(word::QUESTS_WHERE_IT_STANDS))), ("words", Some(words)), ("last", last), ("door-judged", self.judged_last(of).map(|_| self.say(word::QUESTS_SEE_PROOF)))]);
        self.off_now(of, lines);
        self.items_of(of, lines);
        if let Some((job, n, item)) = of.item {
            lines.said(&self.say(word::QUESTS_WHAT_NEXT), self.what_next(of.one, job, n, item));
            lines.add([("quiet", of.one.now.and_then(|now| now.in_turn).or(job.in_turn).map(|why| self.in_turn(why)))]);
        }
        let turn = of.turns.last().map(|(_, turn)| *turn);
        lines.add([("quiet", turn.and_then(|turn| self.instead(turn)))]);
        lines.add([("quiet", turn.filter(|turn| turn.ended.is_none()).and_then(|turn| self.long(quest, turn)))]);
        self.behind(of, lines);
        lines.said(&self.say(word::QUESTS_YOU_ASKED), Some(quoted(&self.asked(of))));
        lines.said(&self.say(word::QUESTS_YOU_SAID_SINCE), Some(self.since(quest, of.item, None).iter().map(|words| quoted(words)).collect::<Vec<_>>().join("\n")));
        lines.said(&self.say(word::QUESTS_NOT_TO_HAPPEN), Some(quest.never.join("\n")));
        if let Some((job, _, item)) = of.item {
            lines.said(&self.say(word::QUESTS_WHEN_DONE), Some(item.done_when.clone()));
            lines.add([("quiet", self.helpers(job, item))]);
        }
    }

    /// One that is done: what came of it, how much of it was seen, and what is open.
    fn short_done(&self, of: &Of, lines: &mut Lines) {
        let Some(whole) = &of.one.whole else { return };
        lines.add([("words", Some(alone(&whole.nutshell()))), ("quiet", Some(self.counted(whole)))]);
        self.items_of(of, lines);
        for part in whole.dive().iter().filter(|part| !matches!(part.about, About::Nutshell | About::Counted | About::Item | About::Decided)) {
            for (name, words) in self.part(whole, part).chunks(2).filter_map(|pair| Some((pair.first()?.1.clone(), pair.get(1)?.1.clone()))) {
                lines.said(&name, Some(alone(&words)));
            }
        }
        lines.said(&self.say(word::QUESTS_YOU_SAID_SINCE), Some(self.since(of.quest(), None, None).iter().map(|words| quoted(words)).collect::<Vec<_>>().join("\n")));
        self.behind(of, lines);
    }

    /// Each part, with how it stands: pressed, it is what is open.
    fn items_of(&self, of: &Of, lines: &mut Lines) {
        // (Of one that is all of its task, what it needed beside it.)
        let its = |item: &Item| of.item.is_some_and(|(_, _, own)| std::ptr::eq(own, item));
        for (job, n, item) in self.listed(of.one).iter().filter(|(.., item)| of.part.is_none() && !its(item)) {
            let sign = match &item.state {
                State::Done { .. } => "good",
                State::NotTried { .. } => "untried",
                _ => {
                    let makers = self.makers(of.one, job, *n, item);
                    let is_said = |sign: &&str| !matches!(*sign, "made" | "next" | "next back" | "wrong back");
                    makers.iter().map(|(sign, _)| *sign).find(is_said).unwrap_or("next")
                }
            };
            lines.add([("text", Some(called(item))), ("sign", Some(sign.to_string())), ("at", Some(self.stands(of.one, job, *n, item))), ("quest", Some(of.quest().name.clone())), ("item", Some(quest::name_of(&job.name, *n)))]);
        }
    }

    /// In a sentence or two; and what was done last, which is another every moment.
    fn where_it_stands(&self, one: &Loop, job: &Job, n: usize, item: &Item) -> (String, Option<String>) {
        let stands = format!("{}.", begins(&self.stands_now(one, job, n, item)));
        let words = match &item.state {
            State::Done { by, saw, .. } if by == chat::job::ITSELF => vec![self.say.fill(word::QUESTS_SEEN_ITSELF, &[("saw", saw)])],
            State::Done { by, saw, .. } => vec![self.say.fill(word::QUESTS_SEEN, &[("who", &self.role(by)), ("saw", saw)])],
            State::NotTried { why, .. } | State::Stuck { why } => vec![stands, self.why(one.quest, why)],
            State::Left { why } => vec![self.say.fill(word::QUESTS_LEFT_OUT, &[("why", why)])],
            State::ToBeTried { did } => vec![did.clone(), stands],
            _ => [Some(stands), self.again(item)].into_iter().flatten().collect(),
        };
        let last = one.turn(job, n).and_then(|turn| self.says_now(one, turn, SAID));
        ([Some(words.join("\n")), self.rounds(item)].into_iter().flatten().collect::<Vec<_>>().join("\n"), last)
    }

    /// What was off with it last, where it is not known to be over.
    fn off_now(&self, of: &Of, lines: &mut Lines) {
        let Some(nudge) = of.one.off.filter(|nudge| of.item.is_some_and(|(job, n, _)| (job.name.as_str(), n) == (nudge.job.as_str(), nudge.item))) else { return };
        self.nudged(of, nudge, lines);
    }

    /// What was off, and beside what it was told what the person had said before: whether the two agree only they can say.
    fn nudged(&self, of: &Of, nudge: &Nudge, lines: &mut Lines) {
        lines.add([("heading", Some(self.say(word::QUESTS_WHAT_WAS_OFF))), ("aside", Some(self.say.fill(word::QUESTS_BY_THE_APP, &[("time", &time(&nudge.at))]))), ("words", Some(self.off(nudge)))]);
        let since = self.since(of.quest(), of.item, Some(&nudge.at));
        lines.add([("heading", Some(self.say(word::QUESTS_WHAT_WAS_DONE))), ("aside", Some(self.say(if nudge.by == quest::By::SuperAgent { word::QUESTS_BY_THE_LEAD } else { word::QUESTS_BY_THE_CODE }))), ("words", Some(begins(&self.did(nudge)))), ("quiet", (!since.is_empty()).then(|| self.say(word::QUESTS_SIDE_BY_SIDE_SAID)))]);
        lines.said(&self.say(word::QUESTS_YOU_HAD_SAID), Some(since.iter().map(|words| quoted(words)).collect::<Vec<_>>().join("\n")));
    }

    fn what_next(&self, one: &Loop, job: &Job, n: usize, item: &Item) -> Option<String> {
        let (maker, tester) = (self.role(&item.role), self.role(item.tried_by.as_deref().unwrap_or("tester")));
        let who = [("who", maker.as_str()), ("tester", tester.as_str())];
        let is_trying = one.turn(job, n).is_some_and(|turn| turn.is_trying);
        Some(match &item.state {
            State::Done { .. } | State::NotTried { .. } | State::Left { .. } => return None,
            State::Stuck { .. } => self.say(word::QUESTS_NEXT_STUCK),
            _ if one.quest.stopped.is_some() => self.say(word::QUESTS_NEXT_STOPPED),
            State::ToBeTried { .. } => self.say.fill(word::QUESTS_NEXT_TRY, &who),
            _ if is_trying => self.say.fill(word::QUESTS_NEXT_TRY, &who),
            _ if item.rounds.is_some() => self.say.fill(word::QUESTS_NEXT_MEASURE, &who),
            _ if item.why_again().is_some() => self.say.fill(word::QUESTS_NEXT_AGAIN, &who),
            _ => self.say.fill(word::QUESTS_NEXT_MAKE, &who),
        })
    }

    /// The model by the name the person gave it; the app's own has none where it is no file of theirs.
    pub(super) fn model(&self, turn: &Turn) -> Option<String> {
        match turn.model.as_str() {
            "" => None,
            which::THE_APPS => Some(self.say(word::QUESTS_THE_APPS)),
            name => Some(name.to_string()),
        }
    }

    /// Why this model is asked: what the code says of it in the app's language, a reason that somebody wrote as it is.
    fn why_asked(&self, turn: &Turn) -> String {
        match turn.why.as_str() {
            which::ONE_MODEL => self.say(word::QUESTS_WHY_ONE_MODEL),
            which::PINNED | which::PINNED_TO_IT => self.say(word::QUESTS_WHY_PINNED),
            why => why.to_string(),
        }
    }

    fn instead(&self, turn: &Turn) -> Option<String> {
        turn.instead.as_ref().map(|instead| self.say.fill(word::QUESTS_INSTEAD, &[("model", &turn.model), ("why", instead)]))
    }

    /// The ways into the details, each with how much is there.
    fn behind(&self, of: &Of, lines: &mut Lines) {
        let read: Vec<Steps> = of.turns.iter().filter_map(|(_, turn)| steps::of(self.files, turn).ok()).collect();
        let calls: usize = read.iter().flat_map(|steps| &steps.each).map(|step| step.calls.len()).sum();
        let mut files: Vec<String> = read.iter().flat_map(Steps::changes).map(|(file, _)| file).collect();
        files.sort_unstable();
        files.dedup();
        let wrong = of.turns.iter().filter(|(_, turn)| matches!(How::read(&turn.came), Some((How::Wrong, _)))).count();
        let door = |count: usize, one: Word, many: Word| (count > 0).then(|| self.count(count, one, many));
        lines.add([
            ("heading", (calls + files.len() + wrong > 0).then(|| self.say(word::QUESTS_BEHIND))),
            ("door-steps", door(calls, word::QUESTS_CALLS_ONE, word::QUESTS_CALLS_MANY)),
            ("door-files", door(files.len(), word::QUESTS_FILES_ONE, word::QUESTS_FILES_MANY)),
            ("door-judged", door(wrong, word::QUESTS_FOUND_ONE, word::QUESTS_FOUND_MANY)),
        ]);
    }

    /// The person's words: all of them, or of a part the sentences it comes from.
    fn asked(&self, of: &Of) -> String {
        let its = of.item.filter(|_| of.part.is_some()).map(|(job, _, item)| item.from.iter().filter_map(|n| job.said.get(n.wrapping_sub(1))).filter(|sentence| sentence.at.is_none()).map(|sentence| sentence.words.as_str()).collect::<Vec<_>>().join(" "));
        its.filter(|words| !words.is_empty()).unwrap_or_else(|| of.quest().wants.clone())
    }

    /// What they said since that is about this, to the letter; `before`: only until then.
    fn since(&self, quest: &Quest, item: Option<(&Job, usize, &Item)>, before: Option<&str>) -> Vec<String> {
        let mut said: Vec<(&str, String)> = quest.later.iter().map(|later| (later.at.as_str(), later.words.clone())).collect();
        if let Some((job, n, _)) = item {
            let its = job.said.iter().filter(|sentence| sentence.about == Some(n) || sentence.to.contains(&n) || sentence.about.is_none() && sentence.to.is_empty());
            for sentence in its {
                let Some(at) = sentence.at.as_deref() else { continue };
                match said.iter_mut().find(|(known, _)| *known == at) {
                    // (What was said at once was divided into sentences.)
                    Some((_, words)) if !words.contains(&sentence.words) => *words = format!("{words} {}", sentence.words),
                    Some(_) => {}
                    None => said.push((at, sentence.words.clone())),
                }
            }
        }
        said.sort_by(|one, other| one.0.cmp(other.0));
        said.into_iter().filter(|(at, _)| before.is_none_or(|before| *at < before)).map(|(_, words)| words).collect()
    }

    // ── Its steps ────────────────────────────────────────────────────────

    fn none_yet(&self, of: &Of, lines: &mut Lines) {
        let words = match of.item {
            Some((job, n, item)) if !of.turns.is_empty() => self.say.fill(word::QUESTS_NOT_YET, &[("who", &self.makers(of.one, job, n, item).last().map(|(_, name)| name.clone()).unwrap_or_default())]),
            _ => self.say(word::QUESTS_NONE_YET),
        };
        lines.add([("words", Some(words))]);
    }

    fn steps_of(&self, of: &Of, turn: Option<(usize, &Turn)>, lines: &mut Lines) {
        let Some((number, turn)) = turn else { return self.none_yet(of, lines) };
        let Ok(mut steps) = steps::of(self.files, turn) else { return self.none_yet(of, lines) };
        // (What goes on is in no message yet.)
        let doing = of.one.does(turn).filter(|doing| doing.waits.is_none());
        steps.each.extend(doing.map(|doing| Step { at: doing.moment.since.clone(), now: Some(moments::does(&doing.moment, self.by.time, None, self.say)), ..Step::default() }));
        self.steps(number, &steps, lines);
        if steps.each.is_empty() {
            lines.add([("quiet", Some(self.say(word::QUESTS_NONE_YET)))]);
        }
    }

    /// Each step in one line, and the one that is open whole.
    fn steps(&self, number: usize, steps: &Steps, lines: &mut Lines) {
        let opened = self.by.opened;
        // (The last that is over, until another is picked.)
        let last = steps.each.iter().rposition(|step| step.now.is_none()).map_or(0, |at| at + 1);
        let open = opened.step.filter(|at| *at <= steps.each.len()).unwrap_or(last);
        let line = |at: usize, text: String, sign: &str, when: &str| {
            [("text", Some(text)), ("place", (at > 0).then(|| at.to_string())), ("sign", Some(sign.to_string())), ("at", Some(time(when))), ("open", (open == at).then(|| "yes".into())), ("page", Some("steps".to_string())), ("turn", Some(number.to_string())), ("step", Some(at.to_string()))]
        };
        if let Some((when, words)) = &steps.given {
            lines.add(line(0, self.say(word::QUESTS_WAS_GIVEN), "said", when));
            if open == 0 {
                self.text(words, LINES, "steps", Some(number), Some(0), lines);
            }
        }
        for (at, step) in steps.each.iter().enumerate().map(|(at, step)| (at + 1, step)) {
            for told in &step.told {
                lines.add([("quiet", Some(self.say.fill(word::QUESTS_WAS_TOLD, &[("what", &short(told, SAID))])))]);
            }
            let sign = match step {
                Step { now: Some(_), .. } => "now",
                Step { calls, .. } if !calls.is_empty() && calls.iter().all(Called::has_failed) => "failed",
                _ => "did",
            };
            lines.add(line(at, self.step_in_short(step), sign, &step.at));
            if open == at {
                self.step(number, at, step, lines);
            }
        }
    }

    /// `opened 3 files`, `wrote big_clock.html`, `ran python3 dice.py`.
    fn step_in_short(&self, step: &Step) -> String {
        let fill = |word: Word, what: &str| self.say.fill(word, &[("what", &short(what, 90))]);
        if let Some(now) = &step.now {
            return now.clone();
        }
        if let Some(reply) = &step.reply {
            return fill(word::QUESTS_HANDED_IN, reply);
        }
        let of = |call: &Called| {
            let first = first_part(&call.input);
            match call.name.as_str() {
                _ if call.has_failed() => format!("{}: {}", call.name, short(call.result.trim_start_matches("error: "), 90)),
                "files.write" => fill(word::QUESTS_DID_WRITE, &first),
                "files.edit" => fill(word::QUESTS_DID_CHANGE, &first),
                "terminal.run" => fill(word::QUESTS_DID_RUN, &call.input),
                name if name.ends_with(".open") => fill(word::QUESTS_DID_OPEN, &first),
                name if first.is_empty() => name.to_string(),
                name => format!("{name} {}", short(&first, 60)),
            }
        };
        match &step.calls[..] {
            [] => short(&step.said, 90),
            [one] => of(one),
            many if many.iter().all(|call| call.name.ends_with(".open") && !call.has_failed()) => self.say.fill(word::QUESTS_DID_OPEN_MANY, &[("count", &many.len().to_string())]),
            [first, rest @ ..] => self.say.fill(word::QUESTS_AND_MORE, &[("what", &of(first)), ("count", &rest.len().to_string())]),
        }
    }

    fn step(&self, number: usize, at: usize, step: &Step, lines: &mut Lines) {
        lines.said(&self.say(word::QUESTS_IT_SAID), Some(step.said.clone()).filter(|said| !said.is_empty()).map(|said| quoted(&said)));
        let whole = self.by.opened.whole;
        for (n, call) in step.calls.iter().enumerate() {
            let did = format!("{}({})", call.name, engine::format::block::brief(&call.input).replace("<<<", "").replace(">>>", ""));
            lines.add([("heading", (n == 0).then(|| self.say(word::QUESTS_IT_DID))), ("code", Some(did))]);
            let (got, _) = cut(&call.result, LINES, whole);
            lines.add([("heading", (n == 0).then(|| self.say(word::QUESTS_IT_GOT))), ("code", Some(got))]);
        }
        let most = step.calls.iter().map(|call| call.result.lines().count()).max().unwrap_or(0);
        if most > LINES && !whole {
            lines.add(self.all_lines(most, "steps", Some(number), Some(at)));
        }
        lines.said(&self.say(word::QUESTS_IT_HANDED_IN), step.reply.clone());
        let changed: Vec<String> = step.calls.iter().filter_map(steps::change).map(|(file, _)| file).collect();
        lines.add([("heading", (!changed.is_empty()).then(|| self.say(word::QUESTS_IT_CHANGED))), ("words", Some(changed.join(", "))), ("door-files", (!changed.is_empty()).then(|| self.say(word::QUESTS_SEE_LINES)))]);
    }

    /// The button that shows the rest of what is cut.
    fn all_lines(&self, count: usize, page: &str, turn: Option<usize>, step: Option<usize>) -> [(&'static str, Option<String>); 5] {
        let number = |number: Option<usize>| number.map(|number| number.to_string());
        [("see", Some(self.say.fill(word::QUESTS_ALL_LINES, &[("count", &count.to_string())]))), ("see-page", Some(page.to_string())), ("see-turn", number(turn)), ("see-step", number(step)), ("see-whole", Some("yes".into()))]
    }

    /// A text as it is, cut where it is long.
    fn text(&self, words: &str, most: usize, page: &str, turn: Option<usize>, step: Option<usize>, lines: &mut Lines) {
        let (text, count) = cut(words, most, self.by.opened.whole);
        lines.add([("code", Some(text))]);
        if let Some(count) = count {
            lines.add(self.all_lines(count, page, turn, step));
        }
    }

    // ── What it wrote ────────────────────────────────────────────────────

    fn files_of(&self, of: &Of, turn: Option<(usize, &Turn)>, lines: &mut Lines) {
        let Some((number, turn)) = turn else { return self.none_yet(of, lines) };
        let changes = steps::of(self.files, turn).unwrap_or_default().changes();
        lines.add([("words", changes.is_empty().then(|| self.say(word::QUESTS_NO_FILES)))]);
        self.changes(word::QUESTS_WHAT_IT_WROTE, &changes, number, lines);
    }

    fn changes(&self, heading: Word, changes: &[(String, Change)], number: usize, lines: &mut Lines) {
        lines.add([("heading", (!changes.is_empty()).then(|| self.say(heading)))]);
        for (file, change) in changes {
            match change {
                Change::Written(text) => {
                    lines.add([("words", Some(file.clone())), ("quiet", Some(self.say.fill(word::QUESTS_LINES, &[("count", &text.lines().count().to_string())])))]);
                    self.text(text, FILE_LINES, "files", Some(number), None, lines);
                }
                Change::Edited { before, after } => self.edited(file, before, after, number, lines),
            }
        }
    }

    fn edited(&self, file: &str, before: &str, after: &str, number: usize, lines: &mut Lines) {
        let diff = Diff::between(before, after).ok();
        let how = diff.as_ref().map(|diff| self.say.fill(word::QUESTS_FILE_CHANGED, &[("added", &diff.added.to_string()), ("removed", &diff.removed.to_string())]));
        lines.add([("words", Some(file.to_string())), ("quiet", how)]);
        let Some(diff) = diff.filter(|diff| !diff.lines.is_empty()) else { return };
        let (text, count) = cut(&diff.text(usize::MAX), FILE_LINES, self.by.opened.whole);
        lines.add([("changed", Some(text))]);
        if let Some(count) = count {
            lines.add(self.all_lines(count, "files", Some(number), None));
        }
    }

    // ── How it was judged ────────────────────────────────────────────────

    fn judged(&self, of: &Of, its_try: &[(usize, &Turn)], is_last: bool, lines: &mut Lines) {
        let Some((job, n, item)) = of.item else { return self.judged_all(of, lines) };
        let tester = self.role(item.tried_by.as_deref().unwrap_or("tester"));
        // The one of this try; of the last, which may not have been tried yet, the one before.
        let here = self.judged_in(of, its_try);
        let was_tried = here.is_some();
        let judged = here.or_else(|| self.judged_last(of));
        match &judged {
            None => {
                lines.add([("words", Some(self.say(word::QUESTS_NOBODY_YET)))]);
                lines.said(&self.say(word::QUESTS_WHO_WILL), Some(self.say.fill(word::QUESTS_WILL_TRY, &[("who", &begins(&tester))])));
                lines.said(&self.say(word::QUESTS_WHEN_DONE), Some(item.done_when.clone()));
            }
            Some(judged) => self.judgement(of, item, judged, lines),
        }
        if is_last && let Some(told) = self.told_now(item) {
            lines.add([("heading", Some(self.say.fill(word::QUESTS_TOLD_NOW, &[("who", &self.role(&item.role))]))), ("words", Some(told))]);
        }
        if judged.is_some_and(|judged| judged.found == How::Wrong) {
            self.changed_since(of, its_try, was_tried, lines);
        }
        let nudges: Vec<&Nudge> = of.quest().nudges.iter().filter(|nudge| (nudge.job.as_str(), nudge.item) == (job.name.as_str(), n)).collect();
        if nudges.is_empty() {
            lines.said(&self.say(word::QUESTS_WHAT_WAS_OFF), Some(self.say(word::QUESTS_NOTHING_OFF)));
        }
        for nudge in nudges {
            self.nudged(of, nudge, lines);
            let helped = match nudge.helped {
                Some(true) => word::QUESTS_IT_HELPED,
                Some(false) => word::QUESTS_IT_DID_NOT,
                None => word::QUESTS_NOT_KNOWN_YET,
            };
            lines.said(&self.say(word::QUESTS_DID_IT_HELP), Some(self.say(helped)));
        }
    }

    /// How it was found in this try, by the last who said so.
    fn judged_in(&self, of: &Of, its_try: &[(usize, &Turn)]) -> Option<Judged> {
        let mut judged = its_try.iter().rev().find_map(|(n, turn)| Judged::by(self.files, *n, turn))?;
        // (Of the last the record itself has what was seen, and by what.)
        let is_last = !of.turns.iter().any(|(n, turn)| Some(*n) > judged.turn && turn.is_trying && turn.ended.is_some());
        if is_last && let Some((_, _, Item { state: State::Done { saw, showed, .. }, .. })) = of.item && judged.found == How::Right {
            (judged.saw, judged.showed) = (saw.clone(), showed.clone());
        }
        judged.number = of.tries().iter().position(|each| each.iter().any(|(n, _)| Some(*n) == judged.turn)).map_or(1, |at| at + 1);
        Some(judged)
    }

    /// How it was found last: by whoever tried it, or by what its own tool answered.
    fn judged_last(&self, of: &Of) -> Option<Judged> {
        let by_the_record = || match of.item {
            Some((_, _, Item { state: State::Done { by, saw, showed, .. }, .. })) => Some(Judged { number: 1, turn: None, at: String::new(), by: by.clone(), found: How::Right, saw: saw.clone(), showed: showed.clone() }),
            _ => None,
        };
        of.tries().iter().rev().find_map(|each| self.judged_in(of, each)).or_else(by_the_record)
    }

    fn judgement(&self, of: &Of, item: &Item, judged: &Judged, lines: &mut Lines) {
        let tester = begins(&self.role(&judged.by));
        let found = match judged.found {
            How::Right => word::QUESTS_FOUND_RIGHT,
            How::Wrong => word::QUESTS_FOUND_WRONG,
            _ => word::QUESTS_FOUND_UNTRIED,
        };
        let at = Some(time(&judged.at)).filter(|at| !at.is_empty());
        lines.add([("heading", Some(self.say.fill(found, &[("who", &tester), ("number", &judged.number.to_string())]))), ("aside", at), ("words", Some(judged.saw.as_str()).filter(|saw| !saw.is_empty()).map(quoted))]);
        if !judged.showed.is_empty() {
            let steps = judged.turn.map(|turn| turn.to_string());
            lines.add([("heading", Some(self.say(word::QUESTS_PROOF))), ("see", steps.as_ref().map(|_| self.say(word::QUESTS_IN_ITS_STEPS))), ("see-page", Some("steps".into())), ("see-turn", steps)]);
            self.text(&judged.showed.join("\n"), LINES, "judged", judged.turn, None, lines);
        }
        lines.said(&self.say(word::QUESTS_AGAINST), Some(item.done_when.clone()));
        let maker = of.tries().get(judged.number - 1).and_then(|each| each.iter().rev().find(|(_, turn)| !turn.is_trying).map(|(_, turn)| *turn));
        let did = maker.and_then(|turn| steps::of(self.files, turn).ok()?.reply().map(str::to_string)).or_else(|| match &item.state {
            State::Done { did, .. } | State::ToBeTried { did } => Some(did.clone()),
            _ => None,
        });
        lines.said(&self.say.fill(word::QUESTS_MAKER_SAID, &[("who", &self.role(&item.role))]), did.filter(|did| !did.is_empty()).map(|did| quoted(&did)));
    }

    /// What whoever makes it again is told, where that is not over.
    fn told_now(&self, item: &Item) -> Option<String> {
        if matches!(item.state, State::Done { .. } | State::Left { .. }) {
            return None;
        }
        item.why_again()?;
        let is_the_testers = item.found.is_some() && matches!(item.why_again(), Some(chat::job::Why::Found(_)));
        if is_the_testers { Some(self.say(word::QUESTS_TO_THE_LETTER)) } else { self.again(item) }
    }

    /// The lines that are other since it was found wrong, as far as they are known.
    fn changed_since(&self, of: &Of, its_try: &[(usize, &Turn)], was_tried: bool, lines: &mut Lines) {
        let maker = if was_tried { of.turns.iter().skip_while(|(n, _)| its_try.last().is_some_and(|(last, _)| n <= last)).find(|(_, turn)| !turn.is_trying) } else { its_try.iter().find(|(_, turn)| !turn.is_trying) };
        let Some((number, turn)) = maker else { return };
        let changes = steps::of(self.files, turn).unwrap_or_default().changes();
        self.changes(word::QUESTS_CHANGED_SINCE, &changes, *number, lines);
    }

    /// Of a whole task: each part with how it was seen.
    fn judged_all(&self, of: &Of, lines: &mut Lines) {
        for (job, n, item) in self.listed(of.one) {
            let words = match &item.state {
                State::Done { by, saw, .. } => self.say.fill(word::QUESTS_SEEN, &[("who", &self.role(by)), ("saw", saw)]),
                _ => format!("{}.", begins(&self.stands(of.one, job, n, item))),
            };
            lines.add([("text", Some(called(item))), ("sign", Some(if matches!(item.state, State::Done { .. }) { "good" } else { "next" }.into())), ("quest", Some(of.quest().name.clone())), ("item", Some(quest::name_of(&job.name, n))), ("page", Some("judged".into())), ("words", Some(words))]);
        }
        if let Some(whole) = &of.one.whole {
            for job in &whole.jobs {
                lines.add([("quiet", job.not_held.as_ref().map(|why| self.say.fill(word::QUESTS_NOT_HELD, &[("why", why)])))]);
            }
        }
        if lines.0.is_empty() {
            lines.add([("words", Some(self.say(word::QUESTS_NOBODY_YET)))]);
        }
    }

    // ── Who does it, with what ───────────────────────────────────────────

    fn about(&self, of: &Of, turn: Option<(usize, &Turn)>, lines: &mut Lines) {
        let mut fact = |name: Word, is: Option<String>, more: Option<String>| lines.add([("fact", is.as_ref().map(|_| self.say(name))), ("is", is), ("is-more", more)]);
        if let Some((_, turn)) = turn {
            let whom = of.item.map(|(job, n, _)| self.say.fill(word::QUESTS_FOR_ITEM, &[("who", &self.role(&turn.role)), ("item", &quest::name_of(&job.name, n))])).unwrap_or_else(|| self.role(&turn.role));
            fact(word::QUESTS_FACT_WHO, Some(whom), None);
            fact(word::QUESTS_FACT_MODEL, self.model(turn), Some(self.instead(turn).unwrap_or_else(|| self.why_asked(turn))));
            let is_a_part = of.item.is_some_and(|(_, _, item)| item.part.is_some());
            fact(word::QUESTS_FACT_PLACE, Some(self.say(if is_a_part { word::QUESTS_IN_A_COPY } else { word::QUESTS_IN_THE_FOLDER })), None);
            fact(word::QUESTS_FACT_FOLDER, Some(of.quest().folder()), None);
            let asked = self.say.fill(word::QUESTS_ASKED_TIMES, &[("calls", &turn.calls.to_string())]);
            fact(word::QUESTS_FACT_ASKED, (turn.calls > 0).then_some(asked), Some(self.say.fill(word::QUESTS_LETTERS_SENT, &[("letters", &self.number(turn.sent as usize))])));
        }
        if let Some(whole) = of.one.whole.as_ref().filter(|_| of.item.is_none()) {
            lines.add([("words", Some(self.counted(whole)))]);
        }
        lines.add([("heading", Some(self.say(word::QUESTS_WENT)))]);
        for (at, sign, what, how) in self.went(of.one) {
            lines.add([("event", Some(what)), ("sign", Some(sign.to_string())), ("at", Some(time(&at))), ("quiet", Some(how))]);
        }
    }

    // ── The super agent itself ───────────────────────────────────────────

    pub(super) fn lead(&self, quests: Vec<&Quest>) -> Open {
        let opened = self.by.opened;
        let mut turns: Vec<(&Quest, &Turn)> = quests.iter().flat_map(|quest| quest.turns.iter().filter(|turn| turn.item == 0).map(move |turn| (*quest, turn))).collect();
        turns.sort_by(|one, other| one.1.began.cmp(&other.1.began));
        let picked = opened.turn.filter(|n| (1..=turns.len()).contains(n)).unwrap_or(turns.len());
        let is_short = opened.side == Side::Short;
        let pages = ["steps", "about"];
        let page = self.page(&pages, false);
        let mut lines = Lines::default();
        let turn = turns.get(picked.wrapping_sub(1)).copied();
        match (is_short, page, turn) {
            (true, ..) => self.lead_short(&turns, &mut lines),
            (_, _, None) => lines.add([("words", Some(self.say(word::QUESTS_NONE_YET)))]),
            (_, "about", Some((_, turn))) => {
                let mut fact = |name: Word, is: Option<String>, more: Option<String>| lines.add([("fact", is.as_ref().map(|_| self.say(name))), ("is", is), ("is-more", more)]);
                fact(word::QUESTS_FACT_CAN, Some(self.say(word::QUESTS_LEAD_CAN)), None);
                fact(word::QUESTS_FACT_MODEL, self.model(turn), Some(self.why_asked(turn)));
                fact(word::QUESTS_FACT_ASKED, Some(self.count(turns.len(), word::QUESTS_LOOKS_ONE, word::QUESTS_LOOKS_MANY)), Some(self.say.fill(word::QUESTS_LETTERS_SENT, &[("letters", &self.number(turns.iter().map(|(_, turn)| turn.sent as usize).sum()))])));
            }
            _ => {
                for (n, (quest, each)) in turns.iter().enumerate().map(|(at, turn)| (at + 1, turn)) {
                    let is_open = n == picked;
                    let sign = if each.ended.is_none() { "now" } else { "did" };
                    lines.add([("text", Some(title(quest))), ("sign", Some(sign.into())), ("at", Some(time(&each.began))), ("open", is_open.then(|| "yes".into())), ("page", Some("steps".into())), ("turn", Some(n.to_string()))]);
                    if is_open {
                        for (at, step) in steps::of(self.files, each).unwrap_or_default().each.iter().enumerate() {
                            self.step(n, at + 1, step, &mut lines);
                        }
                    }
                }
            }
        }
        for line in &mut lines.0 {
            line.values.push(("quest".into(), LEAD.into()));
        }
        let name = begins(self.say.say(word::QUESTS_LEAD));
        let values = [("quest", Some(LEAD.to_string())), ("name", Some(name.clone())), ("close", Some(self.say(word::QUESTS_CLOSE))), ("map", Some(self.say(word::QUESTS_THE_MAP))), ("trail", Some(format!("next: {name}")))];
        Open {
            opened: vec![Record { id: "the-super-agent".into(), values: some(values) }],
            sides: self.sides(LEAD, None),
            tabs: if is_short { Vec::new() } else { self.tabs(LEAD, None, page, &pages) },
            lines: lines.0,
            ..Open::default()
        }
    }

    fn lead_short(&self, turns: &[(&Quest, &Turn)], lines: &mut Lines) {
        let at_work = turns.iter().rfind(|(quest, turn)| turn.ended.is_none() && quest.stopped.is_none());
        let now = at_work.map_or_else(|| self.say(word::QUESTS_LEAD_RESTS), |(quest, _)| self.say.fill(word::QUESTS_LEAD_LOOKS, &[("task", &title(quest))]));
        lines.said(&self.say(word::QUESTS_NOW), Some(now));
        let did: Vec<(usize, &(&Quest, &Turn))> = turns.iter().enumerate().filter(|(_, (_, turn))| turn.ended.is_some()).collect();
        if !did.is_empty() {
            lines.add([("heading", Some(self.say(word::QUESTS_WHAT_IT_DID)))]);
        }
        for (n, (quest, turn)) in did[did.len().saturating_sub(LAST_DID)..].iter().map(|(at, turn)| (at + 1, turn)) {
            lines.add([("text", Some(format!("{}: {}", title(quest), self.how(&turn.came)))), ("sign", Some("did".into())), ("at", Some(time(turn.ended.as_deref().unwrap_or_default()))), ("side", Some("details".into())), ("page", Some("steps".into())), ("turn", Some(n.to_string()))]);
        }
        lines.said(&self.say(word::QUESTS_WHAT_IT_CAN), Some(self.say(word::QUESTS_LEAD_CAN)));
        if !turns.is_empty() {
            lines.add([("heading", Some(self.say(word::QUESTS_BEHIND))), ("door-steps", Some(self.count(turns.len(), word::QUESTS_LOOKS_ONE, word::QUESTS_LOOKS_MANY)))]);
        }
    }
}

/// What a call is about first: its file, or its command.
pub(super) fn first_part(input: &str) -> String {
    let words = engine::format::block::parts(input, 2).ok().and_then(|parts| parts.into_iter().next()).map_or_else(|| input.to_string(), |part| part.text);
    words.trim().trim_start_matches("path:").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_is_cut_and_says_how_long_it_is() {
        assert_eq!(cut("a\nb\nc", 2, false), ("a\nb".to_string(), Some(3)));
        assert_eq!(cut("a\nb\nc", 2, true), ("a\nb\nc".to_string(), None));
    }
}
