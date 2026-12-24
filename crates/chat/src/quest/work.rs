//! work.rs: goes on with a quest until nothing of it can go on. It takes the next item of the job, lets
//! one who has the role do it, lets another try it, and looks after each step for a sign (`watch.rs`).
//!
//! ```text
//!   next item ─► its role, a model (`which.rs`), a chat and a task of its own ─► the engine runs
//!       ▲                                                          before each prompt: a sign?
//!       │                                    none: on it goes ◄────────────┤
//!       │                    the super agent, or the sign's first answer ◄─┘
//!       │       a nudge: said in that chat, and it goes on  │  anything else: this turn ends
//!       └──────────────── handed in, tried, split, handed over, stuck ──────┘
//! ```
//!
//! What the person says meanwhile is in the letter of every item from then on (`job/heard.rs`). Whoever works is
//! told before the next step, and nothing is found right by one who was not. The super agent then sees to
//! what is done already.
//!
//! Several items may be at work at once, by turns on this one thread: when, and where, is in `parts.rs`. A question of
//! one holds up that one alone.
//!
//! Many steps end nothing: they are only looked at. What ends a circle is that the same answer to the same
//! sign is not given for ever: the third time, the item is stuck, and the work goes on with what does not
//! need it.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::pin::Pin;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

use engine::inference::Asked;
use engine::inference::line::{Rank, Stand};
use engine::message::seconds_since;
use engine::{Called, EngineSpec, Error, Inference, Message, ReactEngine, Role as Said, Stop, Store, Toolbox};

use super::asks::{self, Question};
use super::cycle::{Watching, watching};
use super::shape;
use super::depth::Record;
use super::how::How;
use super::moment::{Does as Doing, Moments};
use super::watch::{self, First, Seen, Sign};
use super::{By, End, Nudge, Quest, Turn, change, now, quest};
use super::parts::{AtOnce, OWN, key};
use crate::desk::{GIT, by, copy_of, done_by};
use crate::job::rounds::{self, MEASURE, MEASURE_IN, Rounds};
use crate::job::{self, Hand, Item, Job, Next, State};
use crate::roles::{SUMMARY, SUPER_AGENT, for_items, roles, worker};
use crate::which::{Chosen, Pick};
use crate::{Choices, Desk, engine_with, inference_in};

/// Waits a little before a model that gave no answer is asked again. A page has its own clock.
pub type Pause = Arc<dyn Fn() -> Asked<'static, ()>>;
/// The model behind a choice, for one who stands so in its server's line.
pub type Asking = Arc<dyn Fn(&Chosen, Stand) -> Arc<dyn Inference>>;

/// What the work has at hand.
#[derive(Clone)]
pub struct Hands {
    pub files: Arc<dyn Store>,
    pub toolbox: Toolbox,
    /// The models as the app has them now: another that the person picks is asked from the next turn on.
    pub choices: Arc<Mutex<Choices>>,
    pub asking: Asking,
    pub pause: Pause,
    /// Waits a little before it is looked at again whether another item may begin beside those at work.
    pub looks: Pause,
    /// The super agent reads what the person said: once for all who are at work.
    pub hears: Rc<Cell<bool>>,
    pub stop: Stop,
    /// What each quest does now, for the page.
    pub moments: Moments,
    /// Where the code asks for what it does itself in a machine: copies, and running a measure (`rounds.rs`).
    pub desk: Desk,
    /// Who is woken by a sign. None: each sign's first answer is taken, and no model is asked.
    pub lead: Option<Arc<dyn Lead>>,
}

/// Who the person hands a quest to (`lead.rs`).
pub trait Lead {
    /// Reads what the person wants: answers it, asks them, or starts its job. Without this there is none.
    fn begin<'a>(&'a self, _quest: &'a str) -> Asked<'a, Result<(), Error>> {
        Box::pin(async { Ok(()) })
    }

    /// The person said more while the job goes on, and whoever works has it already: sees to what is done, to what
    /// is new, and to what they want no more. Says what came of it.
    fn hears<'a>(&'a self, _job: &'a Job) -> Asked<'a, Result<String, Error>> {
        Box::pin(async { Err(Error::Stopped("nobody reads it".to_string())) })
    }

    /// Nothing of the job is left to do: holds what was seen against what the person said, once.
    fn look_back<'a>(&'a self, _job: &'a Job) -> Asked<'a, Result<(), Error>> {
        Box::pin(async { Ok(()) })
    }

    /// Decides what is done about a sign. It has the fact and the lines around it, not the whole run.
    fn decide<'a>(&'a self, off: &'a Off) -> Asked<'a, Result<Does, Error>>;
}

/// Something is off, for whoever decides.
#[derive(Debug, Clone, PartialEq)]
pub struct Off {
    pub quest: String,
    pub job: String,
    pub item: usize,
    pub what: String,
    pub is_trying: bool,
    pub sign: Sign,
    pub fact: String,
    /// The last few things called, each with what it gave.
    pub around: Vec<String>,
    /// How often this sign was answered on this item, and what is done if nobody decides.
    pub times: usize,
    pub first: Does,
    /// The models that may be picked, with what is known of each.
    pub models: String,
}

/// What is done about a sign.
#[derive(Debug, Clone, PartialEq)]
pub enum Does {
    Nudge(String),
    Split { parts: Vec<Item>, why: String },
    Role { role: String, why: String },
    Model(Pick),
    /// Someone new in the same role, told what there is so far.
    NewMember,
    /// The same is asked again, a little later.
    Again,
    /// The item is stuck.
    Stop { why: String },
    AskPerson { why: String },
    /// The person sent the item back or stopped it meanwhile: whoever had it lets go.
    LetGo,
}

/// Why the work on a quest came to a rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rest {
    /// Every item is closed or stuck, and it was told what came of it.
    Ended,
    /// What is left waits for the person.
    NeedsYou,
    /// The person stopped it.
    Stopped,
    /// Another quest works in the same folder: this one goes on once that rests.
    InUse,
    /// It has no job yet, or none that goes on.
    Nothing,
}

/// Who says of an item that it cannot be tried, where nobody can.
const NOBODY: &str = "nobody";
/// What a tester's reply begins with.
const VERDICTS: [&str; 3] = ["right", "wrong", "cannot be tried"];
/// Said to whoever works, with the person's words under it.
const SAID_NOW: &str = "The person says this now, of all of the work. What of it concerns your item holds from here on, also against what was said before:";
/// Said with it to who has handed in, or found something right, before they knew.
const TO_WHO_MADE: &str = "Change what it changes in your item, if anything, and reply again.";
const TO_WHO_TRIES: &str = "Look again with that in mind, and begin your reply with right:, wrong: or cannot be tried:.";

impl Hands {
    /// With the models as the app has them, and nobody woken by a sign.
    pub fn new(files: Arc<dyn Store>, toolbox: Toolbox, choices: Choices, pause: Pause) -> Hands {
        Hands { files, toolbox, choices: Arc::new(Mutex::new(choices)), asking: Arc::new(|chosen, stand| inference_in(&chosen.settings, stand)), pause, looks: Arc::new(|| Box::pin(std::future::pending())), hears: Rc::default(), stop: Stop::default(), moments: Moments::default(), desk: Desk::closed(), lead: None }
    }

    /// The numbers and sentences the work is watched by, as they are now.
    pub(super) fn watching(&self) -> Watching {
        watching(&self.files)
    }

    pub(super) fn choices(&self) -> Choices {
        self.choices.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Goes on with this quest until nothing of it can. One at a time: a second call for the same quest is
    /// refused while the first works, since both would write in one folder.
    pub async fn go(&self, name: &str) -> Result<Rest, Error> {
        let _only = Only::one(&self.files, name)?;
        if quest(&self.files, name)?.stopped.is_some() {
            return Ok(Rest::Stopped);
        }
        loop {
            // (Else they said more as it was told what came of it: it goes on with that.)
            if let Some(rest) = self.go_once(name).await? {
                return Ok(rest);
            }
        }
    }

    /// Goes on with the job there is, else begins one, to its end. None when the person said more just then.
    async fn go_once(&self, name: &str) -> Result<Option<Rest>, Error> {
        let job = match self.open_job(name)? {
            Some(job) => job,
            None => match self.begin(name).await? {
                Ok(job) => job,
                Err(rest) => return Ok(Some(rest)),
            },
        };
        // Another quest may go on with the same files.
        let Ok(_alone) = Only::one(&self.files, &quest(&self.files, name)?.folder()) else { return Ok(Some(Rest::InUse)) };
        // Nobody else works here: whoever was at work when the app was closed is gone. (And the quest is not
        // stopped: a job that still says so was let go on before its stop had taken effect.)
        let mut job = job::change(&self.files, &job.name, Job::go_on)?;
        self.throw_away_copies(name).await;
        loop {
            job = self.do_all(name, job).await?;
            if self.is_stopped(&job)? || job.is_stopped {
                return Ok(Some(Rest::Stopped));
            }
            if self.is_asked(name)? {
                return Ok(Some(Rest::NeedsYou));
            }
            // What was made side by side and joined is looked at together, where no item does that.
            let mut is_more = false;
            job = job::change(&self.files, &job.name, |job| Ok(is_more = job.is_tried_together()))?;
            if is_more {
                continue;
            }
            job = self.look_back(job).await?;
            if self.is_stopped(&job)? {
                return Ok(Some(Rest::Stopped));
            }
            if job.ready().is_empty() && job.unread().is_empty() {
                break;
            }
        }
        self.tell(name, &job).await
    }

    /// Does all of the job that can be done, as much at once as helps, until nothing is left that can: the job then.
    async fn do_all(&self, name: &str, mut job: Job) -> Result<Job, Error> {
        let came = {
            let mut going = AtOnce::default();
            loop {
                if going.is_empty() {
                    job = self.hear(job).await?;
                }
                // (Once it is stopped nothing begins, and those at work end by themselves.)
                let waits = if self.is_stopped(&job)? { None } else { self.begin_what_can(&quest(&self.files, name)?, &job, &mut going, |next| self.step(name, &job, next))? };
                self.moments.goes_in_turn(name, waits);
                if going.is_empty() {
                    break Ok(());
                }
                let looks = async { if waits.is_some() { (self.looks)().await } else { std::future::pending().await } };
                // (Once one of them was stopped the job takes nothing more: that is no fault of the others.)
                if let Some(Err(problem)) = going.one_is_over(looks).await
                    && !matches!(problem, Error::ByPerson)
                    && !self.stop.is_set()
                {
                    going.joins_are_over().await;
                    break Err(problem);
                }
                job = job::job(&self.files, &job.name)?;
            }
        };
        if came.is_err() {
            self.let_go_of_turns(name)?;
        }
        came.map(|()| job)
    }

    /// One step of the job, by whoever does it. All it asks of the app is asked for its item.
    fn step(&self, name: &str, job: &Job, next: Next) -> Pin<Box<dyn Future<Output = Result<(), Error>> + '_>> {
        let (name, job) = (name.to_string(), job.clone());
        Box::pin(done_by((job.name.clone(), next.item()), async move {
            match next {
                Next::Do(_) | Next::Try(_) => self.turn(&name, &job, next).await,
                Next::Measure(n) => self.measure(&job, n).await,
                Next::TakeIn(n) => self.take_in(&job, n).await,
                Next::Copy(n) => self.copy_for(&job, n).await,
                Next::Compare(n) => self.compare(&job, n).await,
                Next::Join(n) => self.join(&job, n).await,
            }
        }))
    }

    /// The job after the super agent read what the person said since. While it waits for an answer about it, it is not
    /// asked again. Where it gives no answer nothing is lost: what is done already is tried again with the words.
    async fn hear(&self, job: Job) -> Result<Job, Error> {
        let unread = job.unread();
        let asked = || Ok::<_, Error>(quest(&self.files, &job.quest)?.questions.iter().any(|question| question.is_open() && question.is_of_all()));
        if unread.is_empty() || asked()? || self.hears.replace(true) {
            return Ok(job);
        }
        let _hears = Hears(self.hears.clone());
        let answers = answers_since(&quest(&self.files, &job.quest)?, &job);
        let came = match &self.lead {
            Some(lead) => self.twice(async || lead.hears(&job).await).await,
            None => Err(Error::Stopped("nobody reads it".to_string())),
        };
        if self.stop.is_set() || matches!(came, Err(Error::ByPerson)) || asked()? {
            return job::job(&self.files, &job.name);
        }
        job::change(&self.files, &job.name, |job| {
            if came.is_err() {
                job.doubt_all();
            }
            job.were_read(&unread, &came.unwrap_or_default());
            // What they answered is said to all who are not done, as any words of theirs.
            for answer in &answers {
                let first = job.said.len() + 1;
                job.hear(answer, &now())?;
                job.were_read(&(first..=job.said.len()).collect::<Vec<_>>(), job::ANSWERED);
            }
            Ok(())
        })
    }

    /// Whether the person stopped it: then its job is kept so.
    fn is_stopped(&self, job: &Job) -> Result<bool, Error> {
        if self.stop.is_set() {
            job::change(&self.files, &job.name, Job::stop)?;
        }
        Ok(self.stop.is_set())
    }

    /// Asks a model for this; one that gave no answer is asked once more, a little later.
    async fn twice<T>(&self, mut ask: impl AsyncFnMut() -> Result<T, Error>) -> Result<T, Error> {
        match ask().await {
            Err(Error::Model(_) | Error::Unread(_)) => match self.stop.or_stopped((self.pause)()).await {
                Some(()) => ask().await,
                None => Err(Error::ByPerson),
            },
            came => came,
        }
    }

    fn open_job(&self, name: &str) -> Result<Option<Job>, Error> {
        Ok(super::jobs(&self.files, name)?.into_iter().find(|job| job.summary.is_none()))
    }

    fn is_asked(&self, name: &str) -> Result<bool, Error> {
        Ok(quest(&self.files, name)?.questions.iter().any(Question::is_open))
    }

    /// A quest without a job goes to the super agent first: the job it starts, or why there is none.
    async fn begin(&self, name: &str) -> Result<Result<Job, Rest>, Error> {
        let has_ended = || quest(&self.files, name).map(|quest| quest.ended.is_some());
        let Some(lead) = self.lead.as_ref().filter(|_| has_ended().is_ok_and(|ended| !ended)) else { return Ok(Err(Rest::Nothing)) };
        if self.is_asked(name)? {
            return Ok(Err(Rest::NeedsYou));
        }
        let unread = quest(&self.files, name)?.unread();
        match self.twice(async || lead.begin(name).await).await {
            Err(Error::ByPerson) => return Ok(Err(Rest::Stopped)),
            came => came?,
        }
        Ok(match self.open_job(name)? {
            Some(job) => Ok(job),
            None if self.is_asked(name)? => Err(Rest::NeedsYou),
            None if has_ended()? => Err(Rest::Ended),
            // It answered, and they had said more by then.
            None if quest(&self.files, name)?.unread() > unread => return Box::pin(self.begin(name)).await,
            None => Err(Rest::Nothing),
        })
    }

    /// The job after the super agent held it against the person's words. Once for each job, and not where
    /// one item was all of it and showed itself: that would cost more than it finds. A look that was stopped,
    /// or cut off as the app was closed, was none: it is made when the work goes on.
    async fn look_back(&self, job: Job) -> Result<Job, Error> {
        let showed_itself = matches!(&job.items[..], [Item { state: State::Done { by, .. }, .. }] if by == job::ITSELF);
        let Some(lead) = self.lead.as_ref().filter(|_| !job.looked_back && !showed_itself && job.items.iter().any(|item| matches!(item.state, State::Done { .. }))) else { return Ok(job) };
        let came = self.twice(async || lead.look_back(&job).await).await;
        if self.stop.is_set() || matches!(came, Err(Error::ByPerson)) {
            return job::job(&self.files, &job.name);
        }
        // (Without an answer, what the testers said stands, and the person is told that nobody held it.)
        job::change(&self.files, &job.name, |job| {
            // (What they said meanwhile was not held against it: it is looked at once more, when that is done.)
            (job.looked_back, job.not_held) = (job.unread().is_empty(), came.err().map(|problem| problem.to_string()));
            Ok(())
        })
    }

    // ── One turn ─────────────────────────────────────────────────────────

    async fn turn(&self, name: &str, job: &Job, next: Next) -> Result<(), Error> {
        let (n, is_trying) = (next.item(), matches!(next, Next::Try(_)));
        let item = &job.items[n - 1];
        let role = match is_trying {
            false => item.role.clone(),
            true => match job.tester(item, &roles(&self.files, &self.toolbox)) {
                Some(tester) => tester,
                None => {
                    job::change(&self.files, &job.name, |job| job.cannot_be_tried(n, NOBODY, "nobody here can look at it: that needs a terminal, a page or the screen"))?;
                    return Ok(());
                }
            },
        };
        let folder = match (item.rounds.is_some(), item.is_apart(), is_trying) {
            (false, false, _) => None,
            (true, _, false) => Some(self.round_in(job, n).await?),
            (false, true, false) => Some(format!("{}/{OWN}", key(&job.name, n))),
            (.., true) => Some(self.try_in(job, n).await?),
        };
        // From here on it has all that was said until now, and its letter is written from the same record.
        let job = &job::change(&self.files, &job.name, |job| {
            job.is_told(n);
            if is_trying { Ok(()) } else { job.begin(n) }
        })?;
        let item = &job.items[n - 1];
        let (is, without) = job.works_as(&role, if is_trying { &[] } else { &item.without });
        let is = is.to_string();
        let picked = if is_trying { &item.tries_with } else { &item.model };
        let before = quest(&self.files, name)?.turns_on(&job.name, n).count();
        let at = At { quest: name.to_string(), job: job.name.clone(), item: n, is_trying, role: role.clone(), is, chat: format!("{}.{n}.{}", job.name, before + 1), copy: folder };
        let task = self.task(name, job, n, is_trying)?;
        // One whose role is gone, or cannot work here, holds what needs it, and nothing else.
        let worked = match worker(&self.files, &at.chat, &at.is, &without) {
            Ok(mut spec) if is_trying => {
                // What was made in the sandbox is there and nowhere else.
                spec.place = worker(&self.files, &at.chat, job.role_beneath(&item.role), &[]).ok().and_then(|made| made.place).or(spec.place);
                self.work(&at, spec, picked.as_ref(), task, Vec::new()).await
            }
            Ok(spec) => self.work(&at, spec, picked.as_ref(), task, Vec::new()).await,
            Err(problem) => Ok(Came::Off(Does::Stop { why: problem.to_string() })),
        };
        let came = match worked {
            Ok(came) => came,
            Err(problem @ Error::Machine(_)) => Came::Off(Does::AskPerson { why: problem.to_string() }),
            Err(problem) => Came::Off(Does::Stop { why: problem.to_string() }),
        };
        self.settle(&at, came)?;
        if is_trying && at.copy.is_some() { self.is_tried(job, n).await } else { Ok(()) }
    }

    /// Runs the engine of who works, to what comes of it.
    async fn work(&self, at: &At, spec: EngineSpec, picked: Option<&Pick>, task: String, more: Vec<engine::tool::Part>) -> Result<Came, Error> {
        self.turned(at, spec, picked, more, async |engine| self.run(at, engine, task).await, Came::words).await
    }

    /// Runs one engine for this quest, whoever's it is. Its turn is kept, however it ends: `words` says what
    /// came of it.
    pub(super) async fn turned<T>(&self, at: &At, mut spec: EngineSpec, picked: Option<&Pick>, more: Vec<engine::tool::Part>, run: impl AsyncFnOnce(ReactEngine) -> Result<T, Error>, words: impl Fn(&T) -> String) -> Result<T, Error> {
        let chosen = self.choices().choose(spec.model.as_deref(), picked);
        let reasoning = spec.reasoning.clone().unwrap_or(chosen.settings.reasoning.clone());
        let chosen = Chosen { settings: crate::Settings { reasoning, ..chosen.settings }, ..chosen };
        let folder = quest(&self.files, &at.quest)?.folder();
        spec.folder = Some(at.copy.as_ref().map_or(folder.clone(), |copy| copy_of(&folder, copy)));
        let turn = Turn { job: at.job.clone(), item: at.item, is_trying: at.is_trying, role: at.role.clone(), model: chosen.name.clone(), why: chosen.why.clone(), instead: chosen.instead.clone(), chat: at.chat.clone(), began: now(), ..Turn::default() };
        change(&self.files, &at.quest, |quest| Ok(quest.turns.push(turn)))?;
        let mut toolbox = self.toolbox.clone();
        toolbox.parts.extend(more);
        let counted = Rc::new(RefCell::new((0u32, 0u64)));
        let counts = counted.clone();
        // (The super agent decides in the middle of an item's turn: that is then what goes on there.)
        let works = Arc::new(self.moments.of(&at.quest, &by().map_or(String::new(), |(job, n)| key(&job, n)), &at.chat));
        let (waits, sees) = (works.clone(), works.clone());
        let rank = if at.role == SUPER_AGENT { Rank::SuperAgent } else { Rank::Item };
        let stand = Stand { rank, tells: Some(Arc::new(move |is_waiting| waits.does(if is_waiting { Doing::WaitsForModel } else { Doing::IsAnswered }))), ..Stand::default() };
        let came = match engine_with(spec, (self.asking)(&chosen, stand), &self.files, &toolbox) {
            Ok(engine) => {
                let mut engine = engine.watching(move |what, text| {
                    match what {
                        "call" => sees.does(Doing::Runs(text.to_string())),
                        "the model's words" | "summed up" => sees.does(Doing::GetsReady),
                        "tool" => {
                            sees.gave(text);
                            sees.does(Doing::GetsReady);
                        }
                        _ => {}
                    }
                    if what == "prompt" || what == "summing up" {
                        let mut counts = counts.borrow_mut();
                        counts.0 += 1;
                        counts.1 += text.chars().count() as u64;
                    }
                });
                engine.stop = self.stop.clone();
                run(engine).await
            }
            Err(problem) => Err(problem),
        };
        let words = match &came {
            Ok(came) => words(came),
            Err(problem) => problem.to_string(),
        };
        let (calls, sent) = *counted.borrow();
        change(&self.files, &at.quest, |quest| {
            if let Some(turn) = quest.turns.iter_mut().find(|turn| turn.chat == at.chat) {
                (turn.seconds, turn.ended) = (seconds_since(&turn.began).unwrap_or(0), Some(now()));
                (turn.calls, turn.sent, turn.came) = (calls, sent, words);
            }
            Ok(())
        })?;
        came
    }

    async fn run(&self, at: &At, mut engine: ReactEngine, task: String) -> Result<Came, Error> {
        let watched = Rc::new(Watched { hands: self.clone(), at: at.clone(), since: RefCell::default(), ends: RefCell::default(), told: Cell::default() });
        let looks = watched.clone();
        engine.before = Some(Box::new(move || {
            let looks = looks.clone();
            Box::pin(async move { looks.look().await })
        }));
        let mut say = task;
        loop {
            let reply = engine.run(&say).await;
            if let Some(does) = watched.ends.borrow_mut().take() {
                return Ok(Came::Off(does));
            }
            if let (Ok(_), Some(news)) = (&reply, watched.news()?) {
                say = format!("{news}\n{}", if at.is_trying { TO_WHO_TRIES } else { TO_WHO_MADE });
                continue;
            }
            let messages = self.files.messages(&at.chat)?;
            let calls = watch::calls(&messages);
            // What was seen before they were told more shows nothing of that.
            let seen = watch::calls(&messages[watched.told.get().min(messages.len())..]);
            let long = self.watching().long;
            let off = match reply {
                Err(Error::ByPerson) => return Ok(Came::Stopped),
                // (Who writes the summary works on no item: without it the code's own words stand.)
                Err(problem) if at.item == 0 => return Err(problem),
                Err(problem @ (Error::Model(_) | Error::Unread(_))) => Seen { sign: Sign::NoAnswer, fact: problem.to_string(), what: problem.to_string() },
                Err(problem) => return Err(problem),
                Ok(words) if !at.is_trying => return Ok(Came::HandedIn(words, calls)),
                Ok(words) => match verdict(&words) {
                    None => Seen { sign: Sign::NoAnswer, fact: format!("Its reply says neither right:, wrong: nor cannot be tried:, but: {}", watch::short(&words, long)), what: watch::short(&words, long) },
                    Some((Verdict::Right, said)) if !watch::showed(&seen) => Seen { sign: Sign::OnlySaid, fact: format!("It says that it is right, and no tool showed it: {}", watch::short(&said, long)), what: watch::short(&said, long) },
                    Some((verdict, said)) => return Ok(Came::Tried(verdict, said, calls)),
                },
            };
            let sign = off.sign;
            say = match watched.decide(off).await? {
                Does::Nudge(words) => words,
                Does::Again => {
                    if self.stop.or_stopped((self.pause)()).await.is_none() {
                        return Ok(Came::Stopped);
                    }
                    match (sign, at.is_trying) {
                        (Sign::NoAnswer, true) => "Go on where you were. Your reply begins with right:, wrong: or cannot be tried:.".to_string(),
                        _ => "Go on where you were.".to_string(),
                    }
                }
                other => return Ok(Came::Off(other)),
            };
        }
    }

    // ── What comes of a turn ─────────────────────────────────────────────

    fn settle(&self, at: &At, came: Came) -> Result<(), Error> {
        let n = at.item;
        let is_handed_in = matches!(came, Came::HandedIn(..) | Came::Tried(..));
        let by = at.role.as_str();
        // What the person sent back or stopped meanwhile is no longer with who had it: nothing comes of its turn.
        let rule = |rule: &dyn Fn(&mut Job) -> Result<(), String>| job::change(&self.files, &at.job, |job| if job.is_with(n, at.is_trying) { rule(job) } else { Ok(()) }).map(|_| ());
        // Nor is it found right, or let be, by one who did not know all that was said: somebody looks once more.
        let ends = |end: &dyn Fn(&mut Job) -> Result<(), String>| rule(&|job| if job.not_yet(n).is_some() { Ok(()) } else { end(job) });
        match came {
            Came::Stopped => job::change(&self.files, &at.job, Job::stop).map(|_| ())?,
            Came::HandedIn(words, calls) => {
                // (A reply without a word says nothing of what was done: it is tried all the same.)
                let words = if words.trim().is_empty() { "It said nothing of it.".to_string() } else { words };
                rule(&|job| if job.showed_itself(n, by, &words, &calls, self.watching().short_wish)? { Ok(()) } else { job.did(n, by, &words) })?;
            }
            Came::Tried(Verdict::Right, said, calls) => ends(&|job| job.right(n, by, &said, &calls))?,
            Came::Tried(Verdict::Wrong, said, _) => rule(&|job| job.wrong(n, by, &said, self.watching().back))?,
            Came::Tried(Verdict::CannotBeTried, said, _) => ends(&|job| job.cannot_be_tried(n, by, &said))?,
            Came::Off(does) => self.follow(at, does)?,
        }
        if is_handed_in {
            // What was done about a sign helped when the item was handed in without it coming again.
            change(&self.files, &at.quest, |quest| Ok(open_nudges(quest, at).for_each(|nudge| nudge.helped = Some(true))))?;
        }
        Ok(())
    }

    /// Does what was decided, where the turn ended by it.
    fn follow(&self, at: &At, does: Does) -> Result<(), Error> {
        let (n, by) = (at.item, at.role.as_str());
        if !job::job(&self.files, &at.job)?.is_with(n, at.is_trying) {
            return Ok(());
        }
        let rule = |rule: &dyn Fn(&mut Job) -> Result<(), String>| job::change(&self.files, &at.job, rule).map(|_| ());
        let so_far = |why: &str| self.so_far(at).map(|so_far| format!("{why} {so_far}"));
        let give_up = |why: &str| rule(&|job| if at.is_trying { job.cannot_be_tried(n, by, why) } else { job.gave_up(n, by, why) });
        match does {
            Does::Nudge(_) | Does::Again | Does::LetGo => Ok(()),
            Does::Split { parts, why } => rule(&|job| job.split(n, parts.clone(), &why)),
            Does::Role { role, why } => {
                let told = so_far(&format!("Another began this and could not go on: {why}"))?;
                rule(&|job| job.hand_over(n, Hand { role: Some(role.clone()), model: None }, &told))
            }
            Does::Model(pick) => {
                let told = so_far("Another model began this and could not go on.")?;
                rule(&|job| job.hand_over(n, Hand { role: None, model: Some(pick.clone()) }, &told))
            }
            Does::NewMember => {
                let told = so_far("Another began this, and you go on with it.")?;
                rule(&|job| job.hand_over(n, Hand::default(), &told))
            }
            // (A round that came to nothing takes nothing from those before it.)
            Does::Stop { why } if !at.is_trying => rule(&|job| if job.items[n - 1].rounds.is_some() { job.gave_up_round(n, by, &why, &now()) } else { job.gave_up(n, by, &why) }),
            Does::Stop { why } => give_up(&why),
            // (One that was found right once is worth no question.)
            Does::AskPerson { why } if at.is_trying && !job::job(&self.files, &at.job)?.items[n - 1].doubts.is_empty() => give_up(&why),
            Does::AskPerson { why } => {
                let what = job::job(&self.files, &at.job)?.items[n - 1].what.clone();
                // One that was made stays so: it is not stuck, and only waits for somebody to try it.
                let question = if at.is_trying { Question::untried } else { Question::stuck };
                if !at.is_trying {
                    give_up(&why)?;
                }
                asks::put(&self.files, &at.quest, question(&at.job, n, &what, &why)).map(|_| ())
            }
        }
    }

    /// What there is of an item, for who goes on with it: what was changed, and what was last seen.
    fn so_far(&self, at: &At) -> Result<String, Error> {
        let calls = watch::calls(&self.files.messages(&at.chat)?);
        let changed: BTreeSet<String> = calls.iter().filter(|call| !call.has_failed()).filter_map(watch::what_it_changes).collect();
        let changed = if changed.is_empty() { "Nothing was changed yet.".to_string() } else { format!("Changed so far: {}.", changed.into_iter().collect::<Vec<_>>().join(", ")) };
        let last = calls.last().map(|last| format!(" The last thing seen: {}", watch::short(&last.brief(), self.watching().long)));
        Ok(changed + &last.unwrap_or_default())
    }

    // ── Who, and with what task ──────────────────────────────────────────

    /// All that one who does or tries an item is told, in the person's own words where there are any.
    fn task(&self, name: &str, job: &Job, n: usize, is_trying: bool) -> Result<String, Error> {
        let quest = quest(&self.files, name)?;
        let item = &job.items[n - 1];
        let list = |title: &str, lines: Vec<String>| if lines.is_empty() { String::new() } else { format!("\n\n{title}\n{}", lines.iter().map(|line| format!("- {line}")).collect::<Vec<_>>().join("\n")) };
        let is_round = item.rounds.is_some() && !is_trying;
        let mut task = format!("{}: {}", match (is_trying, item.is_question) {
            _ if is_round => "Make one round of this, which is one change and no more",
            (false, false) => "Do this one thing",
            (false, true) => "Find the answer to this by looking, change nothing, and reply with the whole answer",
            (true, false) => "Try this, which another made",
            (true, true) => "Another answered this. Look for yourself whether the answer is so",
        }, item.what);
        task += &list("The person said:", job.made_for(n).map(|from| job.said[from - 1].words.clone()).collect());
        task += &if is_round {
            format!("\n\nYour round is done when one change is made, and all that worked before still works. Then hand it in.\n\nAfter the last of all rounds this is to hold: {}", item.done_when)
        } else {
            format!("\n\nIt is done when: {}", item.done_when)
        };
        task += &list("They said since. What of it concerns this one thing holds, also against what stands above:", job.said_since(n).into_iter().map(str::to_string).collect());
        let role = if is_trying { job.tester(item, &roles(&self.files, &self.toolbox)) } else { Some(item.role.clone()) };
        task += &list("For this:", role.and_then(|role| Some(job::sub_agent(&job.who, &role)?.told.clone())).filter(|told| !told.is_empty()).into_iter().collect());
        task += &list("What must not happen:", quest.never.clone());
        task += &list("It is about these, and nothing else is to be changed:", item.files.clone());
        task += &list("What came of the work before this, and is in the folder:", quest.ends.iter().map(|end| end.nutshell.clone()).filter(|nutshell| !nutshell.is_empty()).collect());
        task += &list("What was done before, and is there:", item.needs.iter().map(|needs| result(job, *needs)).collect());
        if let State::ToBeTried { did } = &item.state {
            // (Of rounds, all of them: which of these files the best has is in its folder.)
            let made: Vec<&Turn> = quest.turns_on(&job.name, n).filter(|turn| !turn.is_trying).collect();
            let from = if item.rounds.is_some() { 0 } else { made.len().saturating_sub(1) };
            let mut calls = Vec::new();
            for turn in &made[from..] {
                calls.extend(watch::calls(&self.files.messages(&turn.chat)?));
            }
            task += &format!("\n\nWho made it says:\n{did}");
            task += &list("What they changed:", calls.iter().filter(|call| !call.has_failed()).filter_map(|call| if call.name.starts_with("theme.apply") { Some("the app's theme".to_string()) } else { watch::what_it_changes(call) }).collect::<BTreeSet<String>>().into_iter().collect());
            let is_git_s = |file: &String| file.split('/').any(|name| name == GIT);
            let left: Vec<&str> = item.part.iter().flat_map(|part| &part.left).filter(|file| !is_git_s(file)).map(String::as_str).collect();
            if !left.is_empty() {
                task += &format!("\n\nThese are in this copy and do not come into the folder, for they are made anew where they are needed: {}. It is right only if what was asked for is there without them, or is said how to make it again.", left.join(", "));
            }
            task += if watch::showed(&calls) { "" } else { "\n(No tool showed any of that: it is only said.)" };
            task += &list("How the rounds went, each measured by the code:", item.rounds.iter().flat_map(Rounds::told).collect());
        } else {
            task += &list("How it went so far, each round measured by the code:", item.rounds.iter().flat_map(Rounds::told).collect());
            task += &item.rounds.as_ref().map(|rounds| format!("\n\nThis is round {}. What is to get {}: {}{}. You are in a copy of {}, made for this round alone. The code measures it with `{MEASURE}` once you have handed it in. You do not run that, and change nothing in {MEASURE_IN}/.", rounds.each.len(), if rounds.is_more_better { "higher" } else { "lower" }, rounds.number, rounds.wanted.map_or(String::new(), |wanted| format!("; {} is wanted", rounds::shown(wanted))), if rounds.best() == 0 { "what was there before".to_string() } else { format!("round {}, the best so far", rounds.best()) })).unwrap_or_default();
            task += &format!("{}\n\n{}", super::parts::told(job, n), shape::told(&self.files, item));
            task += &list("Told by who tried it, or began it, before you:", item.told.clone());
        }
        task += &list("This was not seen when it was tried before. Look at it first:", if is_trying { item.doubts.clone() } else { Vec::new() });
        Ok(task)
    }

    // ── What came of it ──────────────────────────────────────────────────

    /// Tells what came of a job, and ends it and the quest. One small item that went well needs no model
    /// for that: its own words are taken.
    /// None when the person said more meanwhile.
    async fn tell(&self, name: &str, job: &Job) -> Result<Option<Rest>, Error> {
        let record = Record::read(&self.files, name)?;
        let numbers = record.numbers();
        let is_small = (numbers.items, numbers.done) == (1, 1);
        let written = if is_small { String::new() } else { self.summary(name, job, &record).await };
        if self.is_stopped(job)? {
            return Ok(Some(Rest::Stopped));
        }
        let told = Record::read(&self.files, name)?.told(&written);
        let job = job::change(&self.files, &job.name, |job| if job.unread().is_empty() && job.ready().is_empty() { job.end(&told.nutshell) } else { Ok(()) })?;
        if job.summary.is_none() {
            return Ok(None);
        }
        let nutshell = told.nutshell.clone();
        if super::end_with(&self.files, name, told, 0)? {
            self.throw_away_copies(name).await;
            return Ok(Some(Rest::Ended));
        }
        // It was said after the job had ended, and is work of its own.
        change(&self.files, name, |quest| Ok(quest.ends.push(End { at: now(), nutshell })))?;
        Ok(None)
    }

    /// What the role `summary` writes; nothing where it could not, and then the code's own words stand.
    async fn summary(&self, name: &str, job: &Job, record: &Record) -> String {
        let at = At { quest: name.to_string(), job: job.name.clone(), item: 0, is_trying: false, role: SUMMARY.to_string(), is: SUMMARY.to_string(), chat: format!("{}.0.{}", job.name, record.quest.turns_on(&job.name, 0).filter(|turn| turn.role == SUMMARY).count() + 1), copy: None };
        let Ok(spec) = worker(&self.files, &at.chat, &at.role, &[]) else { return String::new() };
        let tool = super::tool::artifact(Some((self.files.clone(), name.to_string()))).into();
        let task = format!("Write what came of this.\n\n{}", record.list());
        match self.work(&at, spec, None, task, vec![tool]).await {
            Ok(Came::HandedIn(words, _)) => words,
            _ => String::new(),
        }
    }
}

/// What an item came to, for who builds on it.
fn result(job: &Job, n: usize) -> String {
    let item = &job.items[n - 1];
    match &item.state {
        State::Done { saw, .. } => format!("{}: {saw}", item.what),
        State::NotTried { why, .. } => format!("{}: made, and nobody tried it: {why}", item.what),
        State::Left { why } => format!("{}: left out, as they wanted: {why}", item.what),
        State::Split { into, .. } => into.iter().map(|part| result(job, *part)).collect::<Vec<_>>().join("\n- "),
        _ => format!("{}: not done", item.what),
    }
}

/// What the person answered since the oldest of the words that are unread now: each question with its answer.
pub(super) fn answers_since(quest: &Quest, job: &Job) -> Vec<String> {
    let since = job.unread().first().and_then(|n| job.said[n - 1].at.clone()).unwrap_or_default();
    quest.questions.iter().filter(|question| question.is_of_all() && question.at >= since).filter_map(|question| Some(format!("{} {}", question.what, question.answer()?))).collect()
}

/// The nudges of who does or tries this item of which it is not known whether they helped.
fn open_nudges<'a>(quest: &'a mut Quest, at: &'a At) -> impl Iterator<Item = &'a mut Nudge> {
    quest.nudges.iter_mut().filter(|nudge| (&nudge.job, nudge.item, nudge.is_trying) == (&at.job, at.item, at.is_trying) && nudge.helped.is_none())
}

/// Who works, and on what.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct At {
    pub quest: String,
    pub job: String,
    /// 0: not one item, but all of it.
    pub item: usize,
    pub is_trying: bool,
    pub role: String,
    /// The role beneath, where that one is a sub-agent.
    pub is: String,
    pub chat: String,
    /// The copy of the quest's folder it works in; none: the folder itself.
    pub copy: Option<String>,
}

/// What who tried it found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Right,
    Wrong,
    CannotBeTried,
}

/// How a turn ended.
enum Came {
    HandedIn(String, Vec<Called>),
    Tried(Verdict, String, Vec<Called>),
    /// By a sign: this is to be done.
    Off(Does),
    Stopped,
}

impl Came {
    fn words(&self) -> String {
        match self {
            Came::HandedIn(..) => How::HandedIn,
            Came::Tried(Verdict::Right, ..) => How::Right,
            Came::Tried(Verdict::Wrong, ..) => How::Wrong,
            Came::Tried(Verdict::CannotBeTried, ..) => How::CannotBeTried,
            Came::Stopped => How::Stopped,
            Came::Off(does) => return does.words(),
        }
        .with("")
    }
}

impl Does {
    /// What was done, as the record says it.
    pub(super) fn words(&self) -> String {
        match self {
            Does::Nudge(words) => How::Told.with(words),
            Does::Split { why, .. } => How::Split.with(why),
            Does::Role { role, why } => How::Role.goes_on(role, why),
            Does::Model(Pick { model, why }) => How::Model.goes_on(model, why),
            Does::NewMember => How::NewMember.with(""),
            Does::Again => How::Again.with(""),
            Does::Stop { why } => How::GivenUp.with(why),
            Does::AskPerson { why } => How::Asked.with(why),
            Does::LetGo => How::TakenBack.with(""),
        }
    }
}

/// What a tester says first, and what it says of it.
fn verdict(reply: &str) -> Option<(Verdict, String)> {
    let plain = reply.trim_start_matches(|letter: char| !letter.is_alphabetic());
    let begins = |word: &str| plain.get(..word.len()).filter(|start| start.eq_ignore_ascii_case(word)).map(|_| &plain[word.len()..]);
    let (at, rest) = VERDICTS.iter().enumerate().find_map(|(at, word)| Some((at, begins(word)?.trim_start_matches(['*', '_']).strip_prefix(':')?)))?;
    let said = rest.trim_start_matches(['*', '_']).trim();
    Some(([Verdict::Right, Verdict::Wrong, Verdict::CannotBeTried][at], if said.is_empty() { reply.trim().to_string() } else { said.to_string() }))
}

// ── The observer at work ─────────────────────────────────────────────────

/// One turn, as it is looked at.
struct Watched {
    hands: Hands,
    at: At,
    /// How many messages there were when each sign was last answered.
    since: RefCell<BTreeMap<Sign, usize>>,
    /// The turn ends, by this.
    ends: RefCell<Option<Does>>,
    /// How many messages there were when it was told what the person said meanwhile.
    told: Cell<usize>,
}

impl Watched {
    /// Before each prompt. Without a sign this only reads what is kept.
    async fn look(&self) -> Result<(), Error> {
        // (Who writes the summary works on no item.)
        if self.at.item == 0 {
            return Ok(());
        }
        let files = &self.hands.files;
        if let Some(news) = self.news()? {
            files.append(&self.at.chat, &[Message::now(Said::Engine, news)])?;
            self.hands.hear(job::job(files, &self.at.job)?).await?;
        }
        if !job::job(files, &self.at.job)?.is_with(self.at.item, self.at.is_trying) {
            *self.ends.borrow_mut() = Some(Does::LetGo);
            return Err(Error::Stopped(Does::LetGo.words()));
        }
        let messages = files.messages(&self.at.chat)?;
        let item = job::job(&self.hands.files, &self.at.job)?.items.swap_remove(self.at.item - 1);
        let since = self.since.borrow().clone();
        let Some(seen) = watch::see(&messages, &item, &since, &self.hands.watching()) else { return Ok(()) };
        let sign = seen.sign;
        match self.decide(seen).await? {
            Does::Nudge(words) => {
                self.hands.files.append(&self.at.chat, &[Message::now(Said::Engine, words)])?;
                self.since.borrow_mut().insert(sign, messages.len() + 1);
                Ok(())
            }
            other => {
                let words = other.words();
                *self.ends.borrow_mut() = Some(other);
                Err(Error::Stopped(words))
            }
        }
    }

    /// What the person said since whoever works here was told last, as they are told it: from now on they know it.
    fn news(&self) -> Result<Option<String>, Error> {
        let (files, n) = (&self.hands.files, self.at.item);
        if n == 0 || job::job(files, &self.at.job)?.news(n).is_empty() {
            return Ok(None);
        }
        let mut news = String::new();
        job::change(files, &self.at.job, |job| {
            news = job.news(n).iter().map(|words| format!("\n- {words}")).collect();
            Ok(job.is_told(n))
        })?;
        self.told.set(files.messages(&self.at.chat)?.len());
        Ok(Some(format!("{SAID_NOW}{news}")))
    }

    /// What is done about a sign: as the super agent says, or as the sign's own first answer. It is kept,
    /// with the fact, before it is done.
    async fn decide(&self, seen: Seen) -> Result<Does, Error> {
        let (at, Seen { sign, fact, what }) = (&self.at, seen);
        let quest = quest(&self.hands.files, &at.quest)?;
        // An answer of the person's begins the item anew, and so does each round, and with it what is tried first.
        let item = &job::job(&self.hands.files, &at.job)?.items[at.item - 1];
        let round = item.rounds.as_ref().map_or(0, |rounds| rounds.each.len()) + quest.questions.iter().filter(|question| question.about == Some((at.job.clone(), at.item)) && !question.is_open()).count();
        let is_same = |nudge: &&Nudge| (nudge.sign, nudge.is_trying, nudge.round) == (sign, at.is_trying, round);
        let times = quest.nudges_on(&at.job, at.item).filter(is_same).count();
        let first = self.first(&quest, sign, times, &fact);
        let (does, by) = match self.lead(&quest, sign, times, &fact, &first).await? {
            Some(does) => (does, By::SuperAgent),
            None => (first, By::Code),
        };
        let nudge = Nudge { job: at.job.clone(), item: at.item, is_trying: at.is_trying, chat: at.chat.clone(), sign, fact, what, did: does.words(), by, helped: None, round, at: now() };
        change(&self.hands.files, &at.quest, |quest| {
            // It came again: what was done about it before did not help.
            open_nudges(quest, at).filter(|nudge| nudge.sign == sign).for_each(|nudge| nudge.helped = Some(false));
            quest.nudges.push(nudge);
            Ok(())
        })?;
        Ok(does)
    }

    /// Whether who works here changed anything.
    fn has_changed(&self) -> Result<bool, Error> {
        let calls = watch::calls(&self.hands.files.messages(&self.at.chat)?);
        Ok(calls.iter().any(|call| !call.has_failed() && watch::what_it_changes(call).is_some()))
    }

    fn first(&self, quest: &Quest, sign: Sign, times: usize, fact: &str) -> Does {
        // Where there is no other model, the next way is taken.
        let by = self.hands.watching();
        let ways = (times..).map(|times| watch::first(&by, sign, times));
        ways.filter_map(|way| {
            Some(match way {
                First::Nudge(words) => Does::Nudge(format!("{fact} {words}")),
                First::NewMember => Does::NewMember,
                First::Again => Does::Again,
                First::AnotherModel => Does::Model(Pick { model: self.another(quest)?, why: fact.to_string() }),
                First::GiveUp => Does::Stop { why: fact.to_string() },
                First::Person => Does::AskPerson { why: fact.to_string() },
            })
        })
        .next()
        .expect("every sign's ways end in one that is always there")
    }

    /// The first model that may be picked and has not worked on this item in this role yet. None for a
    /// role that the person pinned to one: a pick does not go before that.
    fn another(&self, quest: &Quest) -> Option<String> {
        let is_pinned = worker(&self.hands.files, &self.at.chat, &self.at.is, &[]).is_ok_and(|spec| spec.model.is_some());
        let used = |name: &&str| quest.turns_on(&self.at.job, self.at.item).any(|turn| turn.is_trying == self.at.is_trying && turn.model == **name);
        self.hands.choices().to_pick().into_iter().filter(|_| !is_pinned).find(|name| !used(name)).map(str::to_string)
    }

    /// What the super agent decides; nothing without one, where it gave no answer, or one that cannot be
    /// done. Then the first answer is taken.
    async fn lead(&self, quest: &Quest, sign: Sign, times: usize, fact: &str, first: &Does) -> Result<Option<Does>, Error> {
        let Some(lead) = &self.hands.lead else { return Ok(None) };
        let (at, files) = (&self.at, &self.hands.files);
        let job = job::job(files, &at.job)?;
        let calls = watch::calls(&files.messages(&at.chat)?);
        let by = self.hands.watching();
        let around = calls[calls.len().saturating_sub(by.around)..].iter().map(|call| watch::short(&call.brief(), by.long)).collect();
        let what = job.items[at.item - 1].what.clone();
        let models = self.hands.choices().told(&super::tallies(files));
        let off = Off { quest: at.quest.clone(), job: at.job.clone(), item: at.item, what, is_trying: at.is_trying, sign, fact: fact.to_string(), around, times, first: first.clone(), models };
        let Ok(does) = lead.decide(&off).await else { return Ok(None) };
        Ok(self.can_be_done(quest, &job, sign, first, &does).then_some(does))
    }

    /// Whether this can be done now. Once a sign's ways are at their end, only what changes who or what
    /// works on it can: else the two could go round each other for ever.
    fn can_be_done(&self, quest: &Quest, job: &Job, sign: Sign, first: &Does, does: &Does) -> bool {
        let at = &self.at;
        let is_at_its_end = matches!(first, Does::Stop { .. } | Does::AskPerson { .. });
        let there = || for_items(&self.hands.files, &self.hands.toolbox);
        match does {
            Does::Nudge(words) => !is_at_its_end && !words.trim().is_empty(),
            Does::Again | Does::NewMember => !is_at_its_end,
            Does::Model(pick) => {
                let is_new = !quest.turns_on(&at.job, at.item).any(|turn| turn.is_trying == at.is_trying && turn.model == pick.model);
                is_new && self.hands.choices().to_pick().contains(&pick.model.as_str())
            }
            Does::Role { role, .. } => {
                let is_new = !quest.turns_on(&at.job, at.item).any(|turn| turn.role == *role);
                // (What was taken from the first is not the next one's either.)
                let item = &job.items[at.item - 1];
                !at.is_trying && is_new && there().iter().any(|known| known.name == *role && known.can_work_without(&item.without).is_ok())
            }
            // (A part that goes in circles as its whole did is not made smaller by that, or each circle would
            // make two more. One that is only large may be, when something was done.)
            Does::Split { .. } if is_part(job, at.item) && !(sign == Sign::NothingMoves && self.has_changed().unwrap_or(false)) => false,
            Does::Split { parts, why } => !at.is_trying && job::can_be_done(parts, &job.who, &there()).is_ok() && job.clone().split(at.item, parts.clone(), why).is_ok(),
            Does::Stop { why } | Does::AskPerson { why } => !why.trim().is_empty(),
            // The person's alone.
            Does::LetGo => false,
        }
    }
}

/// Whether this item is a part of one that was split.
fn is_part(job: &Job, n: usize) -> bool {
    job.items.iter().any(|item| item.parts().contains(&n))
}

/// While this is kept, the super agent reads what the person said.
struct Hears(Rc<Cell<bool>>);

impl Drop for Hears {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

// ── One at a time ────────────────────────────────────────────────────────

/// The quests that are worked on now, each by its store and name.
static AT_WORK: Mutex<BTreeSet<(usize, String)>> = Mutex::new(BTreeSet::new());

struct Only((usize, String));

impl Only {
    fn one(files: &Arc<dyn Store>, name: &str) -> Result<Only, Error> {
        let key = (Arc::as_ptr(files).cast::<()>() as usize, name.to_string());
        let is_first = AT_WORK.lock().unwrap_or_else(PoisonError::into_inner).insert(key.clone());
        if is_first { Ok(Only(key)) } else { Err(Error::file(name, "somebody works on this quest already")) }
    }
}

impl Drop for Only {
    fn drop(&mut self) {
        AT_WORK.lock().unwrap_or_else(PoisonError::into_inner).remove(&self.0);
    }
}

#[cfg(test)]
pub(super) mod tests;
