//! sample.rs: quests to look at, one of each way they stand: for `dry --check`, which draws the page
//! with them, and for the pictures of it. They are made by the chat's own functions, so a sample is a
//! quest as it can really be.

use std::collections::BTreeMap;
use std::sync::Arc;

use chat::Wish;
use chat::job::rounds;
use chat::job::parts::Join;
use chat::job::{self, InTurn, Item, Job, SubAgent};
use chat::quest::asks::{self, Answered, Question};
use chat::quest::depth::Told;
use chat::quest::how::How;
use chat::quest::moment::{Does, Moment};
use chat::quest::parts::key;
use chat::quest::watch::Sign;
use chat::quest::{self, Nudge, Quest, Turn};
use chat::roles::Role;
use chat::{Machine, Work};
use dry_core::ui::LANGUAGES;
use engine::{Called, Markdown, Memory, Message, Role as Said, Store as Files};

use super::now::{Doing, Goes, Now};
use super::shown::{By, Depth, Opened, Place, Shown};

/// The time the samples count back from, read once: `--check` draws one sample many times and says
/// what moved, and a second that passed in between would be a digit of another width.
static NOW: std::sync::LazyLock<chrono::DateTime<chrono::Local>> = std::sync::LazyLock::new(chrono::Local::now);

/// Each way the page can stand, with what it is called.
pub const EVERY: [(&str, Sample); 21] = [
    ("empty", PLAIN),
    ("one", Sample { loops: 1, done: true, ..PLAIN }),
    ("three", Sample { loops: 3, ..PLAIN }),
    ("five", Sample { loops: 5, done: true, ..PLAIN }),
    ("thirty", Sample { loops: 30, needs: true, ..PLAIN }),
    ("needs-you", Sample { loops: 2, needs: true, done: true, ..PLAIN }),
    ("elsewhere", Sample { loops: 2, needs: true, is_elsewhere: true, ..PLAIN }),
    ("opened", Sample { loops: 3, needs: true, opens: Some((WARM_NAME, Depth::Nutshell)), ..PLAIN }),
    ("team-opened", Sample { loops: 3, opens: Some((TRACKER_NAME, Depth::Nutshell)), ..PLAIN }),
    ("guided", Sample { loops: 3, is_guided: true, opens: Some((TRACKER_NAME, Depth::Nutshell)), ..PLAIN }),
    ("sent-back", Sample { done: true, is_guided: true, opens: Some((TEA_NAME, Depth::Nutshell)), ..PLAIN }),
    ("rounds", Sample { loops: 2, rounds: Some(Rounds::Goes), ..PLAIN }),
    ("rounds-opened", Sample { loops: 2, rounds: Some(Rounds::Goes), opens: Some((SHOP_NAME, Depth::Nutshell)), ..PLAIN }),
    ("rounds-seen", Sample { loops: 1, rounds: Some(Rounds::Seen), opens: Some((SHOP_NAME, Depth::Nutshell)), ..PLAIN }),
    ("parts", Sample { loops: 2, parts: Some(Parts::AtOnce), ..PLAIN }),
    ("parts-opened", Sample { loops: 2, parts: Some(Parts::AtOnce), opens: Some((SITE_NAME, Depth::Nutshell)), ..PLAIN }),
    ("parts-in-turn", Sample { loops: 1, parts: Some(Parts::InTurn), opens: Some((SITE_NAME, Depth::Nutshell)), ..PLAIN }),
    ("done", Sample { done: true, ..PLAIN }),
    ("nutshell", Sample { done: true, opens: Some((TEA_NAME, Depth::Nutshell)), ..PLAIN }),
    ("dive", Sample { done: true, opens: Some((TEA_NAME, Depth::Dive)), ..PLAIN }),
    ("deep-dive", Sample { done: true, opens: Some((TEA_NAME, Depth::DeepDive)), ..PLAIN }),
];

const PLAIN: Sample = Sample { loops: 0, needs: false, done: false, is_elsewhere: false, is_guided: false, rounds: None, parts: None, opens: None };

/// How the parts of one that is made side by side go on.
#[derive(Clone, Copy, PartialEq)]
enum Parts {
    AtOnce,
    /// The model answers one at a time.
    InTurn,
}

/// How far the one is whose number is to get better.
#[derive(Clone, Copy, PartialEq)]
enum Rounds {
    Goes,
    /// The best was tried and is taken in.
    Seen,
}

#[derive(Clone, Copy)]
pub struct Sample {
    /// How many go on, beside those that need the person.
    pub loops: usize,
    needs: bool,
    done: bool,
    /// Another window works on them.
    is_elsewhere: bool,
    /// The person said more to one that goes on, and sent a part of one that was done back.
    is_guided: bool,
    /// One goes round by round.
    rounds: Option<Rounds>,
    /// One is made by several at once.
    parts: Option<Parts>,
    opens: Option<(&'static str, Depth)>,
}

const TRACKER_NAME: &str = "make-me-a-habit-tracker";
const WARM_NAME: &str = "make-the-dark-look";
const SHOP_NAME: &str = "make-the-shop-s-page";
const SITE_NAME: &str = "make-a-small-site-for";
const TEA_NAME: &str = "make-a-web-page-that-is";
const WARM: &str = "Make the dark look warmer. Its greys should lean to brown.";
const RECIPES: &str = "Put my recipes on one page, with what each needs.";
const OTHERS: [(&str, &str); 6] = [
    ("Sort the photos of the trip by day.", "Photos by day"),
    ("Tell me which of my files are there twice.", "Files that are there twice"),
    ("Make a page with the opening hours of the library.", "Library hours"),
    ("Write a small game with a ball and two walls.", "Ball game"),
    ("Turn my notes on the garden into a list of what to plant when.", "What to plant when"),
    ("Look why the page of the shop opens so slowly.", "Why the shop is slow"),
];
const TRACKER: &str = "Make me a habit tracker. It keeps my habits after I close it. I want to see the last seven days of each at a glance.";
const READING: &str = "Make a page called Reading, where I keep my books: the title, the author, and whether I have read it.";
const MAIL: &str = "Send Anna the meeting's new time, and put it in my calendar.";
const TIMER: &str = "Make a timer for the oven that rings.";
const SHOP: &str = "Make the shop's page answer in half a second. It takes too long with all orders in it.";
const SITE: &str = "Make a small site for Anna's bakery: a front page, the week's breads, and a form to order. An order must reach Anna as a file.";
const DARK: &str = "Make the app dark.";
const TEA: &str = "Make a web page that is a timer for tea. I can choose 3, 4 or 5 minutes. When the time is over the page turns green.";

impl Sample {
    /// The page with this sample, as a window that does the work has it, or one that does not.
    pub fn shown(self) -> Shown {
        self.shown_at(0)
    }

    /// The same a few steps later: each does something else at that moment, and another call was the last.
    pub fn shown_at(self, step: usize) -> Shown {
        let files: Arc<dyn Files> = Arc::new(Markdown::new(Arc::new(Memory::default())));
        self.fill(&files).expect("the sample is one the chat's own functions take");
        let place = if self.is_elsewhere { Place::Elsewhere } else { Place::Here };
        let by = By { opened: &self.opened(), place, now: &self.now(&files, step), rests: &|_| None, held: None, say: &LANGUAGES[0] };
        Shown::of(&files, &by, &mut Vec::new())
    }

    pub fn opened(self) -> Opened {
        Opened { quest: self.opens.map(|(name, _)| name.to_string()), depth: self.opens.map(|(_, depth)| depth).unwrap_or_default(), all: false }
    }

    /// What goes on at this moment: one is answered, and the others wait for the model.
    pub fn now(self, files: &Arc<dyn Files>, step: usize) -> Now {
        let mut going: Vec<Quest> = quest::quests(files).unwrap_or_default().iter().filter_map(|name| quest::quest(files, name).ok()).collect();
        going.sort_by(|one, other| one.began.cmp(&other.began));
        let turns = going.iter().flat_map(|quest| quest.turns.iter().filter(|turn| turn.ended.is_none()).map(move |turn| (quest, turn)));
        let mut quests: BTreeMap<String, Goes> = BTreeMap::new();
        for (at, (quest, turn)) in turns.enumerate() {
            let does = match (at + step) % 3 {
                0 => Does::IsAnswered,
                2 if step > 0 => Does::Runs("terminal.run".into()),
                _ => Does::WaitsForModel,
            };
            let last = Some(format!("preview.look(/) → the page shows seven marks beside each habit{}", " and more".repeat(step)));
            let moment = Moment { chat: turn.chat.clone(), does, since: turn.began.clone(), last };
            let goes = quests.entry(quest.name.clone()).or_default();
            goes.in_turn = (self.parts == Some(Parts::InTurn) && quest.name == SITE_NAME).then_some(InTurn::Model);
            goes.at.insert(key(&turn.job, turn.item), Doing { moment, waits: None });
        }
        Now::of_a_sample(quests, self.is_elsewhere)
    }

    pub fn fill(self, files: &Arc<dyn Files>) -> Result<(), engine::Error> {
        if self.done {
            dark(files)?;
            tea(files)?;
        }
        if let Some(rounds) = self.rounds {
            shop(files, rounds)?;
        }
        if let Some(parts) = self.parts {
            site(files, parts)?;
        }
        if self.loops > 0 {
            tracker(files)?;
        }
        if self.is_guided {
            guided(files)?;
        }
        if self.loops > 1 {
            warm(files)?;
        }
        if self.loops > 2 {
            recipes(files)?;
        }
        for n in 3..self.loops {
            let (wants, called) = OTHERS[n % OTHERS.len()];
            other(files, wants, called, n)?;
        }
        if self.needs {
            timer(files)?;
            reading(files)?;
            mail(files)?;
        }
        // In the order they were given, whatever second it is.
        let order = [SHOP, SITE, TRACKER, WARM, RECIPES, TIMER, READING, MAIL];
        for name in quest::quests(files)? {
            quest::change(files, &name, |quest| {
                let at = order.iter().position(|wants| *wants == quest.wants).unwrap_or(2);
                Ok(quest.began = ago(34 - 3 * at as i64))
            })?;
        }
        Ok(())
    }
}

/// So many minutes ago, as a record has it.
fn ago(minutes: i64) -> String {
    (*NOW - chrono::Duration::minutes(minutes)).format("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

fn called(files: &Arc<dyn Files>, name: &str, called: &str) -> Result<(), engine::Error> {
    quest::change(files, name, |quest| Ok(quest.called = Some(called.to_string())))
}

pub fn roles() -> Vec<Role> {
    ["builder", "designer", "tester"].map(|name| Role { name: name.into(), description: String::new(), calls: Vec::new(), missing: None }).into()
}

/// Who works on an item now, or did.
fn turn(files: &Arc<dyn Files>, name: &str, job: &str, item: usize, role: &str, is_trying: bool, came: Option<&str>, calls: &[Called]) -> Result<(), engine::Error> {
    let n = quest::quest(files, name)?.turns.len() + 1;
    let chat = if job.is_empty() { format!("{name}.{n}") } else { format!("{job}.{item}.{n}") };
    files.append(&chat, &calls.iter().map(|call| Message::now(Said::Tool, call.write())).collect::<Vec<_>>())?;
    let ended = came.map(|_| ago(1));
    let turn = Turn { job: job.into(), item, is_trying, role: role.into(), model: "local".into(), why: "the app's one model".into(), chat, began: ago(if came.is_some() { 5 } else { 2 }), ended, came: came.unwrap_or_default().into(), calls: 7, sent: 41_200, seconds: 96, ..Turn::default() };
    quest::change(files, name, |quest| Ok(quest.turns.push(turn)))
}

/// Four of six items are done, and the fifth is tried.
fn tracker(files: &Arc<dyn Files>) -> Result<(), engine::Error> {
    let name = quest::give(files, TRACKER, &["an account".to_string()])?.name;
    called(files, &name, "Habit tracker")?;
    let item = |what: &str, from: usize, needs: &[usize], when: &str| Item::new(what, &[from], "builder", needs, when);
    let items = vec![
        item("Where the habits are kept", 2, &[], "one that was added is there after a new start"),
        item("Adding and ticking a habit", 1, &[1], "a habit is added and ticked"),
        item("The last seven days at a glance", 3, &[2], "seven marks stand beside each habit"),
        item("How it looks", 1, &[2], "it is read at a glance on a phone too"),
        item("The page as a whole", 1, &[3, 4], "all of it is used once, from the first habit to the seventh day"),
        item("How it is started", 1, &[5], "one command starts it"),
    ];
    let job = job::start(files, &name, TRACKER, items, &[], &roles())?.name;
    turn(files, &name, "", 0, "super-agent", false, Some(&How::Decided.with("")), &[])?;
    for n in 1..=4 {
        right(files, &job, n, "Made.", "It was used, and it held.", &Called::new("terminal.run", "npm test", Ok("12 passed\n[exit 0]".into())))?;
        turn(files, &name, &job, n, "builder", false, Some(&How::HandedIn.with("")), &[])?;
        turn(files, &name, &job, n, "tester", true, Some(&How::Right.with("")), &[])?;
    }
    is_tried(files, &name, &job, 5, "builder")
}

/// This item is made, and somebody tries it.
fn is_tried(files: &Arc<dyn Files>, name: &str, job: &str, n: usize, by: &str) -> Result<(), engine::Error> {
    job::change(files, job, |job| {
        job.begin(n)?;
        job.did(n, by, "It is made.")
    })?;
    turn(files, name, job, n, "tester", true, None, &[])
}

/// One is tried by somebody made for it; all have what was said meanwhile; and one that was done is sent back.
fn guided(files: &Arc<dyn Files>) -> Result<(), engine::Error> {
    if let Some(job) = quest::jobs(files, TRACKER_NAME).unwrap_or_default().pop() {
        job::change(files, &job.name, |job| {
            job.who = vec![SubAgent { name: "week tester".into(), is: "tester".into(), told: "A week begins on Monday here, and a day has begun at midnight.".into(), without: vec!["screen".into()] }];
            job.items[4].tried_by = Some("week tester".into());
            job.hear("Let the week begin on Monday, please.", &ago(2))?;
            job.doubt(3, "whether the seven marks begin with Monday")?;
            job.put_to(3);
            job.were_read(&[4], "1.3 is tried again: whether the seven marks begin with Monday");
            job.hear("And no reminders.", &ago(0))
        })?;
        quest::change(files, TRACKER_NAME, |quest| {
            quest.turns.iter_mut().filter(|turn| turn.ended.is_none()).for_each(|turn| turn.role = "week tester".into());
            Ok(())
        })?;
    }
    if quest::quest(files, TEA_NAME).is_ok() {
        quest::send_back(files, TEA_NAME, "1.2", "The green hurts the eyes. A soft one.")?;
        let job = format!("{TEA_NAME}-2");
        job::change(files, &job, |job| job.begin(1))?;
        turn(files, TEA_NAME, &job, 1, "builder", false, None, &[])?;
    }
    Ok(())
}

/// One item, which is tried.
fn warm(files: &Arc<dyn Files>) -> Result<(), engine::Error> {
    let name = quest::give(files, WARM, &[])?.name;
    called(files, &name, "Warmer dark look")?;
    let job = job::start(files, &name, WARM, vec![Item::new("Warmer greys", &[1, 2], "designer", &[], "every grey of the dark look leans to brown")], &[], &roles())?.name;
    turn(files, &name, &job, 1, "designer", false, Some(&How::HandedIn.with("")), &[])?;
    is_tried(files, &name, &job, 1, "designer")
}

/// Something was off, and it was told so.
fn recipes(files: &Arc<dyn Files>) -> Result<(), engine::Error> {
    let name = quest::give(files, RECIPES, &[])?.name;
    called(files, &name, "Recipes on one page")?;
    let items = vec![Item::new("The page", &[1], "builder", &[], "every recipe is on it"), Item::new("What each needs", &[1], "builder", &[1], "each recipe has its list")];
    let job = job::start(files, &name, RECIPES, items, &[], &roles())?.name;
    job::change(files, &job, |job| job.begin(1))?;
    turn(files, &name, &job, 1, "builder", false, None, &[])?;
    let nudge = Nudge { job: job.clone(), item: 1, is_trying: false, chat: String::new(), sign: Sign::SameResult, fact: "npm run build gave the same 3 times, and nothing was changed in between.".into(), what: "terminal.run(npm run build) → [exit 1]".into(), did: How::Told.with("Look at what the page reads before you build it again."), by: quest::By::Code, helped: None, round: 0, at: ago(4) };
    quest::change(files, &name, |quest| Ok(quest.nudges.push(nudge)))
}

/// Measured, four rounds, and the fifth is made; or all seen and good.
fn shop(files: &Arc<dyn Files>, how_far: Rounds) -> Result<(), engine::Error> {
    let name = quest::give(files, SHOP, &[])?.name;
    called(files, &name, "A faster shop page")?;
    let mut item = Item::new("The page answers in half a second", &[1, 2], "builder", &[], "the page with 1000 orders is there in 500 ms, and shows the same as before");
    item.rounds = Some(rounds::Rounds { wanted: Some(500.), ..rounds::Rounds::of("ms for 1000 orders") });
    let job = job::start(files, &name, SHOP, rounds::with_measures(vec![item], 1).map_err(engine::Error::Machine)?, &[], &roles())?.name;
    let ran = Called::new("terminal.run", "sh measure/run.sh", Ok("1480\n[exit 0]".into()));
    right(files, &job, 1, "It asks for the page with 1000 orders and prints how long that took.", "It gave 1480, and 1475 the second time.", &ran)?;
    turn(files, &name, &job, 1, "tester", true, Some(&How::Right.with("")), &[ran])?;
    let last = if how_far == Rounds::Seen { 470. } else { 1010. };
    let each = [(1480., ""), (980., "The orders are read once, not once for each line."), (1010., "The pictures are asked for later."), (690., "The sums are kept beside the orders."), (last, "Only the orders that are seen are drawn.")];
    job::change(files, &job, |job| job.measure_is(2, [("measure/run.sh".to_string(), "python3 measure/ask.py".to_string())].into()))?;
    for (round, (number, did)) in each.into_iter().enumerate() {
        if round > 0 {
            job::change(files, &job, |job| {
                job.round_is_there(2, 2, 3)?;
                job.begin(2)?;
                job.did(2, "builder", did)
            })?;
            turn(files, &name, &job, 2, "builder", false, Some(&How::HandedIn.with("")), &[])?;
        }
        job::change(files, &job, |job| job.measured(2, Ok(vec![number - 6., number, number, number, number + 9.]), &ago(6 - round as i64), 2))?;
    }
    if how_far == Rounds::Seen {
        let showed = Called::new("terminal.run", "npm test", Ok("31 passed\n[exit 0]".into()));
        job::change(files, &job, |job| {
            job.right(2, "tester", "The page shows what it showed before, and all tests pass.", &[showed])?;
            job.takes_in(2, chat::job::rounds::Taking { round: job.items[1].to_take_in().expect("its best is right"), ..Default::default() })?;
            job.is_taken_in(2, None)
        })?;
        return turn(files, &name, &job, 2, "tester", true, Some(&How::Right.with("")), &[]);
    }
    job::change(files, &job, |job| {
        job.round_is_there(2, 2, 3)?;
        job.begin(2)
    })?;
    turn(files, &name, &job, 2, "builder", false, None, &[])
}

/// Three pages, of which none needs another: one is in the folder, and two are in copies of their own; or one of these
/// waits until the other is done.
fn site(files: &Arc<dyn Files>, parts: Parts) -> Result<(), engine::Error> {
    let name = quest::give(files, SITE, &["prices with cents".to_string()])?.name;
    called(files, &name, "Site for Anna's bakery")?;
    let item = |what: &str, needs: &[usize], when: &str| Item::new(what, &[1], "builder", needs, when);
    let items = vec![
        item("What all pages share", &[], "one style file, used by three pages"),
        item("The front page", &[1], "name, hours and address can be read on a phone"),
        item("The week's breads", &[1], "seven days, each with its breads and prices"),
        Item { from: vec![1, 2], ..item("The order form", &[1], "an order sent from the page lies in orders/ as a file") },
        item("The whole site", &[2, 3, 4], "from the front page one can order a bread, and Anna has the file"),
    ];
    let job = job::start(files, &name, SITE, items, &[], &roles())?.name;
    let showed = Called::new("preview.look", "/", Ok("Mon to Sat, 7 to 13".into()));
    right(files, &job, 1, "Made.", "Three pages, one style file.", &showed)?;
    turn(files, &name, &job, 1, "tester", true, Some(&How::Right.with("")), &[])?;
    let has_a_copy = |n: usize| job::change(files, &job, |job| {
        job.has_a_copy(n, "sandbox")?;
        job.copy_is_there(n)
    });
    has_a_copy(2)?;
    right(files, &job, 2, "Made.", "All three are there at 375 wide.", &showed)?;
    turn(files, &name, &job, 2, "tester", true, Some(&How::Right.with("")), &[])?;
    job::change(files, &job, |job| {
        job.joins(2, Join { files: vec!["index.html".into()], is_beside: false, at: ago(1) })?;
        job.was_joined(2, None)
    })?;
    if parts == Parts::AtOnce {
        has_a_copy(4)?;
        is_tried(files, &name, &job, 4, "builder")?;
    }
    has_a_copy(3)?;
    job::change(files, &job, |job| job.begin(3))?;
    turn(files, &name, &job, 3, "builder", false, None, &[])
}

/// One of many: made, or not begun yet.
fn other(files: &Arc<dyn Files>, wants: &str, short: &str, n: usize) -> Result<(), engine::Error> {
    let name = quest::give(files, wants, &[])?.name;
    called(files, &name, short)?;
    let job = job::start(files, &name, wants, vec![Item::new(short, &[1], "builder", &[], "it is there")], &[], &roles())?.name;
    if n % 3 == 0 {
        return Ok(());
    }
    job::change(files, &job, |job| job.begin(1))?;
    turn(files, &name, &job, 1, "builder", false, None, &[])
}

/// It asks whether a command may be run.
fn timer(files: &Arc<dyn Files>) -> Result<(), engine::Error> {
    let name = quest::give(files, TIMER, &[])?.name;
    called(files, &name, "Timer for the oven")?;
    let job = job::start(files, &name, TIMER, vec![Item::new("The timer", &[1], "builder", &[], "it rings at the end")], &[], &roles())?.name;
    job::change(files, &job, |job| job.begin(1))?;
    turn(files, &name, &job, 1, "builder", false, None, &[])?;
    let wish = Wish::Work(Machine::Computer, Work::Run { folder: format!("quests/{name}"), command: "npm install vite".into(), by: String::new() });
    let thing = asks::thing(&wish).expect("a command is asked about");
    let question = asks::of_work(files, &name, Some((job, 1)), thing)?;
    quest::change(files, &name, |quest| Ok(quest.questions.push(question)))
}

fn right(files: &Arc<dyn Files>, job: &str, n: usize, did: &str, saw: &str, showed: &Called) -> Result<Job, engine::Error> {
    job::change(files, job, |job| {
        job.begin(n)?;
        job.did(n, "builder", did)?;
        job.right(n, "tester", saw, std::slice::from_ref(showed))
    })?;
    job::job(files, job)
}

/// It waits for what only the person knows.
fn reading(files: &Arc<dyn Files>) -> Result<(), engine::Error> {
    let name = quest::give(files, READING, &[])?.name;
    turn(files, &name, "", 0, "super-agent", false, Some(&How::Decided.with("")), &[])?;
    let answers = vec![("On a page of this app".to_string(), "it stands beside your projects, and the app keeps the books".to_string()), ("As a page of its own".to_string(), "you can put it on the web later".to_string())];
    let question = Question::asked("Where should your books be?", "You said a page, and this app has pages of its own.", answers);
    quest::change(files, &name, |quest| Ok(quest.questions.push(question)))
}

/// It could not go on.
fn mail(files: &Arc<dyn Files>) -> Result<(), engine::Error> {
    let name = quest::give(files, MAIL, &[])?.name;
    quest::stop(files, &name, "the model's server at http://127.0.0.1:8873/v1 did not answer")
}

/// One that showed itself, asked and answered in a minute.
fn dark(files: &Arc<dyn Files>) -> Result<(), engine::Error> {
    let name = quest::give(files, DARK, &[])?.name;
    let told = Told { nutshell: "The app is dark now, in the same theme.".into(), ..Told::default() };
    quest::change(files, &name, |quest| {
        (quest.told, quest.ended) = (Some(told), Some(ago(1200)));
        Ok(())
    })
}

fn tea(files: &Arc<dyn Files>) -> Result<(), engine::Error> {
    let name = quest::give(files, TEA, &[])?.name;
    let items = vec![Item::new("The timer", &[1, 2], "builder", &[], "each of the three times can be chosen and runs down"), Item::new("Green at the end", &[3], "builder", &[1], "the page is green once the time is over")];
    let job = job::start(files, &name, TEA, items, &[], &roles())?.name;
    let led = Called::new("job.start", "The timer; Green at the end", Ok("started, with 2 items".into()));
    turn(files, &name, "", 0, "super-agent", false, Some(&How::Decided.with("")), &[led])?;
    let wrote = Called::new("files.write", "index.html, <<<\n<main id=\"timer\">\n  <h1>4:00</h1>\n</main>\n>>>", Ok("wrote index.html".into()));
    let pressed = Called::new("preview.press", "4 minutes", Ok("The page shows 4:00, then 3:59.".into()));
    right(files, &job, 1, "index.html has the three buttons and the time that is left.", "Pressed 4 minutes: it showed 4:00, then 3:59.", &pressed)?;
    turn(files, &name, &job, 1, "builder", false, Some(&How::HandedIn.with("")), &[wrote])?;
    turn(files, &name, &job, 1, "tester", true, Some(&How::Right.with("")), std::slice::from_ref(&pressed))?;
    let green = Called::new("preview.open", "a copy with 3 seconds in it", Ok("The page is green, and says: Tea is ready.".into()));
    right(files, &job, 2, "The page turns green when the time is over.", "A copy with 3 seconds in it turned green.", &green)?;
    turn(files, &name, &job, 2, "tester", true, Some(&How::Right.with("")), &[green])?;
    let told = Told {
        nutshell: "Your tea timer is there: choose 3, 4 or 5 minutes, and it counts down in large figures [1.1]. When the time is over the page turns green [1.2].".into(),
        made: "One page, index.html, with three buttons and the time that is left [1.1]. It turns green at the end [1.2].".into(),
        proved: "Somebody else pressed 4 minutes and saw 4:00, then 3:59 [1.1]. A copy with 3 seconds in it turned green [1.2].".into(),
        chosen: "It starts as soon as you press a time, with no button for it [1.1].".into(),
        open: "It makes no sound at the end: you did not ask for one [1.2].".into(),
        ..Told::default()
    };
    let question = Question { answered: Some(Answered { with: Some(0), at: ago(50) }), ..Question::asked("May the page be one file?", "It can then be opened with a press.", vec![("Yes".into(), "one file".into()), ("No".into(), "a folder".into())]) };
    job::change(files, &job, |job| job.end(&told.nutshell))?;
    quest::change(files, &name, |quest| {
        quest.questions.push(question);
        (quest.told, quest.ended) = (Some(told), Some(ago(40)));
        Ok(())
    })
}
