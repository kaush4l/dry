//! run.rs: goes on with a mission until it rests. It looks at the record, lets those work who have something to do,
//! and waits until something happens: a turn is over, or the record is another. Each turn is one engine, from what
//! wakes it to its reply; then its program is ended, and it goes on in the same session when it is woken.
//!
//! ```text
//!        ┌──────────── something happened ◄──────────────────────────────────────────┐
//!        ▼                                                                           │
//!   the record ─► who has something to do? ─► a turn ─► before each model call:      │
//!        │                                     │         its letters are given       │
//!        │ nobody, and nothing awaited         │         its calls are counted ─► "say how it stands"
//!        ▼                                     ▼                                     │
//!   told once: begin what is next        its reply ─► it waits for its own? it rests ┤
//!   still so: it waits for the person                 the proof ─► joined ─► its maker is called back, once
//! ```
//!
//! Nothing here goes by a clock, but for one thing: whether somebody at work has been silent for too long.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::future::{Future, poll_fn};
use std::pin::{Pin, pin};
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::Poll;
use std::time::Duration;

use engine::cycle::fill;
use engine::inference::Asked;
use engine::inference::line::{Rank, Stand};
use engine::inference::took::Took;
use engine::message::{seconds_now, seconds_since};
use engine::tool::means;
use engine::{Error, Inference, Message, ReactEngine, Role, Stop, Store, Toolbox};

use super::cycle::{Managing, managing};
use super::instead::{Failed, named};
use super::join::{Main, Not, Step, own};
use super::letters::{About, is_nobodys};
use super::list::{Mark, one_line};
use super::shown::{Verdict, shown};
use super::tools::{AT_ONCE, Behind, estimate, folders, gives_status, keeps_status, tells};
use super::{Agent, LEADS, Mission, Stands, State, Status, after, change, happened, mission, news, paper};
use crate::desk::copy_of;
use crate::folder::Home;
use crate::quest::moment::{Does, Moments};
use crate::quest::trace::Keeps;
use crate::quest::watch::{calls, what_it_changes};
use crate::roles::{calls_of, worker};
use crate::which::{Chosen, Pick};
use crate::{Choices, Desk, engine_with, inference_in};

/// Waits so long. A page has its own clock, and a test one it moves itself.
pub type Clock = Arc<dyn Fn(Duration) -> Asked<'static, ()> + Send + Sync>;

/// Makes the model that a turn asks.
pub type Asking = Arc<dyn Fn(&Chosen, Stand) -> Arc<dyn Inference> + Send + Sync>;

/// How often it is looked whether somebody is silent.
const LOOK: Duration = Duration::from_secs(20);
/// How long a model that gave no answer is left alone, and how often it is asked again.
const PAUSE: Duration = Duration::from_secs(5);
const AGAIN: u32 = 3;
/// The run that the person started to see what was made: a mission that rests leaves it alone.
pub const APP: &str = "app";

/// What a mission has at hand.
#[derive(Clone)]
pub struct Hands {
    pub files: Arc<dyn Store>,
    pub desk: Desk,
    /// The app's toolbox. What a mission brings of its own is put to it here.
    pub toolbox: Toolbox,
    pub choices: Arc<Mutex<Choices>>,
    pub asking: Asking,
    pub clock: Clock,
    pub moments: Moments,
    /// The app ends: whoever works lets go, and the record stays as it is.
    pub stop: Stop,
}

/// Why nobody works on it any more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rest {
    /// What is left waits for the person.
    Waits,
    Stopped,
    /// The app ends.
    LetGo,
}

/// The names of those that go on in this program: two that worked on one would each begin its agents.
static GOING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

struct Only(String);

impl Only {
    fn one(name: &str) -> Result<Only, Error> {
        let is_new = GOING.lock().unwrap_or_else(PoisonError::into_inner).insert(name.to_string());
        is_new.then(|| Only(name.to_string())).ok_or_else(|| Error::Stopped(format!("{name} is worked on already")))
    }
}

impl Drop for Only {
    fn drop(&mut self) {
        GOING.lock().unwrap_or_else(PoisonError::into_inner).remove(&self.0);
    }
}

/// Whether somebody in this program works on it.
pub fn is_going(name: &str) -> bool {
    GOING.lock().unwrap_or_else(PoisonError::into_inner).contains(name)
}

/// All that an agent of a mission may call at most, for `begin`: what the shipped and the person's own files of the
/// three roles have at that moment.
pub fn may_call(files: &Arc<dyn Store>, toolbox: &Toolbox) -> Vec<String> {
    [LEADS, "lead", "worker"].into_iter().flat_map(|role| calls_of(files, toolbox, role)).collect::<BTreeSet<String>>().into_iter().collect()
}

type Turning = Pin<Box<dyn Future<Output = Result<(), Error>>>>;

/// One who works now.
struct Turn {
    name: String,
    stop: Stop,
    goes: Turning,
}

/// Which of the folder's joins goes on: one at a time.
#[derive(Clone, Default)]
struct Turnstile(Rc<Cell<bool>>);

struct Through(Turnstile);

impl Turnstile {
    async fn through(&self) -> Through {
        while self.0.replace(true) {
            after(news()).await;
        }
        Through(self.clone())
    }
}

impl Drop for Through {
    fn drop(&mut self) {
        self.0.0.set(false);
        happened();
    }
}

/// What came of a worker's copy.
enum Joined {
    /// It is in the folder: the proof, the files, and what else is to be told.
    In(Verdict, Vec<String>, String),
    /// These lines were changed by others too: the worker makes one of both.
    Back(Vec<String>),
    /// Why nothing of it is there.
    Not(String),
    /// It was stopped before it was over, and is out again.
    Stopped,
}

/// What comes after a reply.
enum Then {
    /// It goes on at once, with these words.
    Again(String),
    Over,
}

impl Hands {
    pub fn new(files: Arc<dyn Store>, desk: Desk, toolbox: Toolbox, choices: Choices, clock: Clock) -> Hands {
        Hands { files, desk, toolbox, choices: Arc::new(Mutex::new(choices)), asking: Arc::new(|chosen, stand| inference_in(&chosen.settings, stand)), clock, moments: Moments::default(), stop: Stop::default() }
    }

    /// Goes on with this one until nobody has anything to do.
    pub async fn go(&self, name: &str) -> Result<Rest, Error> {
        let _only = Only::one(name)?;
        let one = One { hands: self.clone(), name: name.to_string(), joins: Turnstile::default(), toolbox: self.with_ours(), found: Rc::default() };
        one.goes_on_after_an_end()?;
        let begins = mission(&self.files, name)?;
        if begins.used().0 == 0 {
            // (Without it their work goes on as well: only the page Files knows less then. Cut off, it is made anew the
            // next time.)
            let main = one.main(&begins)?;
            let _ = one.unless_ended(main.keeps_how_it_was(name)).await;
            if begins.may.folder && !one.has_ended() {
                let _ = main.is_kept().await; // where there is no git its steps are not kept: said with each
            }
        }
        let mut turns: Vec<Turn> = Vec::new();
        loop {
            let seen = news();
            let record = mission(&self.files, name)?;
            let is_let_go = self.stop.is_set();
            if is_let_go || record.is_stopped() {
                turns.iter().for_each(|turn| turn.stop.now());
                if turns.is_empty() {
                    return one.has_stopped(is_let_go).await;
                }
            } else {
                one.lets_go(&record, &turns);
                one.wakes()?;
                let record = mission(&self.files, name)?;
                one.begins(&record, &mut turns);
                if turns.is_empty() && !record.crew.iter().any(|agent| agent.stands == Stands::AtWork) {
                    match record.state {
                        State::AtWork => {}
                        _ => return one.rests().await,
                    }
                    // (A lead waits for one that is over, or the super agent's turn was cut off.)
                    one.nobody_is_left()?;
                    continue;
                }
            }
            if let Some(Err(problem)) = one.something(&mut turns, seen).await {
                super::stop(&self.files, name, &problem.to_string())?;
            }
        }
    }

    fn with_ours(&self) -> Toolbox {
        let choices = self.choices.clone();
        let behind = Behind { files: self.files.clone(), toolbox: self.toolbox.clone(), choices: Arc::new(move || choices.lock().unwrap_or_else(PoisonError::into_inner).clone()) };
        let mut toolbox = self.toolbox.clone();
        toolbox.made.retain(|made| !super::tools::GROUPS.contains(&made.name.as_str()));
        toolbox.made.extend(super::tools::made(&self.desk, Some(behind)));
        toolbox
    }
}

/// One mission, while it goes on.
#[derive(Clone)]
struct One {
    hands: Hands,
    name: String,
    joins: Turnstile,
    toolbox: Toolbox,
    /// Whose copy was seen to be there since this program works on it.
    found: Rc<RefCell<BTreeSet<String>>>,
}

impl One {
    fn files(&self) -> &Arc<dyn Store> {
        &self.hands.files
    }

    fn record(&self) -> Result<Mission, Error> {
        mission(self.files(), &self.name)
    }

    fn change<T>(&self, rule: impl FnOnce(&mut Mission) -> Result<T, String>) -> Result<T, Error> {
        change(self.files(), &self.name, rule)
    }

    /// It was stopped, or the app ends. A turn hears of it by its `Stop`, and that a moment later: what was refused
    /// because of it may come back before.
    fn has_ended(&self) -> bool {
        self.hands.stop.is_set() || self.record().is_ok_and(|record| record.is_stopped())
    }

    /// What `work` gives, or nothing once the mission is stopped or the app ends: then it is let go of.
    async fn unless_ended<T>(&self, work: impl Future<Output = T>) -> Option<T> {
        let mut work = pin!(work);
        loop {
            let seen = news();
            if self.has_ended() {
                return None;
            }
            let mut changed = pin!(after(seen));
            let mut let_go = pin!(self.hands.stop.or_stopped(Box::pin(std::future::pending::<()>())));
            let came = poll_fn(|cx| match work.as_mut().poll(cx) {
                Poll::Ready(came) => Poll::Ready(Some(came)),
                Poll::Pending if changed.as_mut().poll(cx).is_ready() || let_go.as_mut().poll(cx).is_ready() => Poll::Ready(None),
                Poll::Pending => Poll::Pending,
            });
            if let Some(came) = came.await {
                return Some(came);
            }
        }
    }

    fn managing(&self) -> Managing {
        managing(self.files())
    }

    /// The folder all is joined in.
    fn main(&self, record: &Mission) -> Result<Main, Error> {
        let spec = engine::EngineSpec { folder: Some(record.folder.clone()), ..worker(self.files(), &format!("{}.code", self.name), LEADS, &[])? };
        Ok(Main { home: Home::of(&self.hands.desk, &spec), by: format!("{}.code", self.name), files: self.files().clone(), stop: Stop::default() })
    }

    // ── Who works ────────────────────────────────────────────────────────

    /// Nobody works when it begins: whoever is said to was cut off as the app was ended.
    fn goes_on_after_an_end(&self) -> Result<(), Error> {
        let by = self.managing();
        self.change(|mission| {
            // (Whoever wanted to run it is gone, and asks again when it still does.)
            mission.asked.iter_mut().filter(|question| question.is_open() && question.command.is_some()).for_each(|question| question.answer = Some(super::NO_LONGER.into()));
            for agent in mission.crew.iter_mut().filter(|agent| agent.stands == Stands::AtWork) {
                if agent.of_goal > 0 && (agent.first.is_empty() || agent.first == AT_ONCE) {
                    agent.first = fill(&by.cut, &[("{goal}", agent.at())]);
                }
            }
            Ok(())
        })
    }

    /// Those who work and are not to any more: they were ended, or are to hear something at once.
    fn lets_go(&self, record: &Mission, turns: &[Turn]) {
        for turn in turns {
            let is_wanted = record.agent(&turn.name).is_ok_and(|agent| agent.stands != Stands::Stopped && agent.first != AT_ONCE);
            if !is_wanted {
                turn.stop.now();
            }
        }
    }

    /// Whoever rests and has something to hear has something to do.
    fn wakes(&self) -> Result<(), Error> {
        self.change(|mission| {
            let has_letter: BTreeSet<String> = mission.crew.iter().filter(|agent| mission.has_to_hear(&agent.name)).map(|agent| agent.name.clone()).collect();
            for agent in mission.crew.iter_mut().filter(|agent| agent.stands == Stands::Rests && has_letter.contains(&agent.name)) {
                agent.stands = Stands::AtWork;
                if agent.name == LEADS {
                    mission.state = State::AtWork;
                }
            }
            Ok(())
        })
    }

    /// As many as may work at once, those further up first: they decide what the others do.
    fn begins(&self, record: &Mission, turns: &mut Vec<Turn>) {
        let most = self.managing().at_once;
        let depth = |agent: &Agent| std::iter::successors(Some(agent.name.as_str()), |name| record.agent(name).ok().map(|agent| agent.parent.as_str()).filter(|parent| !parent.is_empty())).count();
        let mut waiting: Vec<&Agent> = record.crew.iter().filter(|agent| agent.stands == Stands::AtWork && !turns.iter().any(|turn| turn.name == agent.name)).collect();
        waiting.sort_by_key(|agent| depth(agent));
        for agent in waiting.into_iter().take(most.saturating_sub(turns.len())) {
            let (one, name, stop) = (self.clone(), agent.name.clone(), Stop::default());
            let stops = stop.clone();
            turns.push(Turn { name: name.clone(), stop, goes: Box::pin(async move { one.turn(&name, &stops).await }) });
        }
    }

    /// Waits until a turn is over (what came of it), the record is another, the app ends, or somebody was silent too long.
    async fn something(&self, turns: &mut Vec<Turn>, seen: u64) -> Option<Result<(), Error>> {
        let mut changed = pin!(after(seen));
        let mut let_go = pin!(self.hands.stop.or_stopped(Box::pin(std::future::pending::<()>())));
        let is_ending = self.hands.stop.is_set();
        let mut looks = pin!((self.hands.clock)(LOOK));
        let came = poll_fn(|cx| {
            for at in 0..turns.len() {
                if let Poll::Ready(came) = turns[at].goes.as_mut().poll(cx) {
                    return Poll::Ready(Some((at, came)));
                }
            }
            if changed.as_mut().poll(cx).is_ready() || !is_ending && let_go.as_mut().poll(cx).is_ready() || looks.as_mut().poll(cx).is_ready() {
                return Poll::Ready(None);
            }
            Poll::Pending
        })
        .await;
        match came {
            Some((at, came)) => {
                drop(turns.remove(at));
                Some(came)
            }
            None => {
                self.looks_for_silence(turns).err().map(Err)
            }
        }
    }

    /// One whose model says nothing at all is asked anew; the second time its maker is told. A command that runs, and a
    /// plan that is used up, are no silence.
    fn looks_for_silence(&self, turns: &[Turn]) -> Result<(), Error> {
        let by = self.managing();
        for turn in turns.iter().filter(|turn| !turn.stop.is_set()) {
            let Some(moment) = self.hands.moments.at(&self.name, &turn.name) else { continue };
            if let Does::WaitsForPlan(until) = moment.does {
                // (With nobody to go on in its place it waits: that costs nothing. So does one whose own are at work: its
                // end would be theirs.)
                let is_used_up = until.is_none_or(|until| seconds_now() < until);
                if is_used_up && self.has_another(&turn.name)? {
                    self.gave_no_answer(&turn.name, "its plan is used up", Failed { until, ..Failed::default() })?;
                    turn.stop.now();
                }
                continue;
            }
            let since = moment.heard.as_ref().unwrap_or(&moment.since);
            let is_silent = matches!(moment.does, Does::IsAnswered | Does::Thinks | Does::Writes) && seconds_since(since).unwrap_or(0) >= by.silent * 60;
            if !is_silent {
                continue;
            }
            // (Its server lets itself be reached and then says nothing: the second time that is no answer either.)
            let was_silent = self.record()?.agent(&turn.name).is_ok_and(|agent| agent.silent > 0);
            if was_silent && self.has_another(&turn.name)? {
                self.gave_no_answer(&turn.name, &format!("it said nothing for {} minutes, twice", by.silent), Failed::default())?;
                turn.stop.now();
                continue;
            }
            self.change(|mission| {
                let agent = mission.agent_mut(&turn.name)?;
                agent.silent += 1;
                if agent.silent < 2 || agent.name == LEADS {
                    agent.first = fill(&by.quiet, &[("{minutes}", &by.silent.to_string())]);
                    return Ok(());
                }
                self.over(mission, &turn.name, About::Stuck, "stuck: does not answer", None)
            })?;
            turn.stop.now();
        }
        Ok(())
    }

    /// Nobody works and nobody waits for a letter, but the mission is said to go on: the super agent is told once.
    fn nobody_is_left(&self) -> Result<(), Error> {
        let by = self.managing();
        self.change(|mission| {
            // (A lead whose workers are all over and were given: it was cut off between the two.)
            let left: Vec<String> = mission.crew.iter().filter(|agent| agent.stands == Stands::Rests && agent.name != LEADS && !mission.awaits(&agent.name)).map(|agent| agent.name.clone()).collect();
            for name in &left {
                let agent = mission.agent_mut(name)?;
                (agent.stands, agent.first) = (Stands::AtWork, "All you made have called back. Go on, or reply.".into());
            }
            if left.is_empty() && !is_told(mission) {
                let leads = mission.agent_mut(LEADS)?;
                (leads.stands, leads.first) = (Stands::AtWork, by.nobody.clone());
            }
            Ok(())
        })
    }

    // ── The end ──────────────────────────────────────────────────────────

    /// Everybody has let go: now what they started ends too, and only then it is said to have stopped.
    async fn has_stopped(&self, is_let_go: bool) -> Result<Rest, Error> {
        let record = self.record()?;
        let main = self.main(&record)?;
        // (Where its machine is gone, so is what ran there.)
        let left = main.ends_runs(&folders(&record, &main.home.folder())).await;
        if is_let_go {
            return Ok(Rest::LetGo);
        }
        if let Err(why) = left {
            super::stop(self.files(), &self.name, &format!("not all that ran has ended: {why}"))?;
        }
        self.change(|mission| Ok(mission.is_ending = false))?;
        Ok(Rest::Stopped)
    }

    /// What its agents started ends. What the person started to see it goes on.
    async fn rests(&self) -> Result<Rest, Error> {
        let record = self.record()?;
        let main = self.main(&record)?;
        let copies = folders(&record, &main.home.folder());
        let _ = main.ends_runs(&copies[1..]).await; // a copy that is gone runs nothing
        let _ = main.ends_runs_but(APP).await; // the next rest, or a stop, ends it
        Ok(Rest::Waits)
    }

    // ── One turn ─────────────────────────────────────────────────────────

    async fn turn(&self, name: &str, stop: &Stop) -> Result<(), Error> {
        let record = self.record()?;
        let agent = record.agent(name).map_err(|why| Error::file(&self.name, why))?.clone();
        let main = Main { stop: stop.clone(), ..self.main(&record)? };
        let came = match self.engine(&record, &agent, &main, stop).await {
            Ok((engine, inference, keeps)) => {
                let came = self.runs(name, engine, &main, stop).await;
                self.sleeps(&record.chat(name), &inference);
                keeps.is_over(None);
                came
            }
            Err(Error::ByPerson) => Ok(()),
            Err(problem) => self.change(|mission| self.cannot(mission, name, &problem.to_string())),
        };
        let is_over = self.record()?.agent(name).is_ok_and(|agent| agent.stands.is_over());
        if is_over && agent.is_apart {
            let _ = main.ends_runs(&[copy_of(&main.home.folder(), &own(name))]).await; // its machine is gone: so is what ran there
        }
        came
    }

    /// The engine of this one: its role with no more than the mission's rights, in its own folder.
    async fn engine(&self, record: &Mission, agent: &Agent, main: &Main, stop: &Stop) -> Result<(ReactEngine, Arc<dyn Inference>, Keeps), Error> {
        let (chat, files) = (record.chat(&agent.name), self.files());
        // (The file may have more by now than when the person said yes.)
        let gone: Vec<String> = calls_of(files, &self.toolbox, &agent.role).into_iter().filter(|call| !record.calls.iter().any(|known| means(known, call))).collect();
        let mut spec = worker(files, &chat, &agent.role, &gone)?;
        if agent.is_apart && !(agent.has_copy && (self.found.borrow().contains(&agent.name) || main.has_copy(&agent.name).await)) {
            // (Not in the middle of another's being taken in.)
            let _alone = self.joins.through().await;
            // (Until it is whole it is none: of a half one all that is missing would count as taken away by the worker.)
            self.change(|mission| {
                let agent = mission.agent_mut(&agent.name)?;
                if std::mem::take(&mut agent.has_copy) {
                    agent.first = format!("{}\nThe copy of the folder you worked in is gone. This is a new one, as the folder is now: look what of your work is in it.", agent.first).trim().to_string();
                }
                Ok(())
            })?;
            stop.or_stopped(Box::pin(main.copies(&agent.name))).await.ok_or(Error::ByPerson)?.map_err(Error::Machine)?;
            self.change(|mission| Ok(mission.agent_mut(&agent.name)?.has_copy = true))?;
        }
        self.found.borrow_mut().insert(agent.name.clone());
        spec.folder = Some(if agent.is_apart { copy_of(&record.folder, &own(&agent.name)) } else { record.folder.clone() });
        let chosen = self.asks(&agent.name, &chat, spec.model.as_deref())?;
        let reasoning = spec.reasoning.clone().unwrap_or(chosen.settings.reasoning.clone());
        let chosen = Chosen { settings: crate::Settings { reasoning, ..chosen.settings }, ..chosen };
        let keeps = Keeps::going_on(files, &chat, self.hands.choices.lock().unwrap_or_else(PoisonError::into_inner).keys());
        let works = Arc::new(self.hands.moments.of(&self.name, &agent.name, &chat));
        let (sees, trace, tells) = (works.clone(), keeps.clone(), keeps.clone());
        let stand = works.stand(if agent.name == LEADS { Rank::SuperAgent } else { Rank::Item }, move |is_waiting| tells.waits(is_waiting));
        let inference = (self.hands.asking)(&chosen, stand);
        let (counts, whose) = (self.clone(), agent.name.clone());
        let mut engine = engine_with(spec, inference.clone(), files, &self.toolbox)?.watching(move |what, text| {
            trace.sees(what, text);
            sees.sees(what, text);
            if what == "took" {
                took(counts.files(), &counts.name, &whose, text);
            }
        });
        (engine.stop, engine.keeps_goal) = (stop.clone(), true);
        engine.quotes = Some(is_nobodys);
        let (before, whose) = (self.clone(), agent.name.clone());
        engine.before = Some(Box::new(move || {
            let came = before.before_a_call(&whose);
            Box::pin(async move { came })
        }));
        Ok((engine, inference, keeps))
    }

    fn choices(&self) -> Choices {
        self.hands.choices.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// The model it has where none stands in for that, and those it may have.
    fn own(&self, record: &Mission, agent: &Agent, pin: Option<&str>) -> Result<(Choices, Chosen), Error> {
        let choices = self.choices();
        if agent.model.is_empty() {
            let own = choices.choose(pin, None);
            return Ok((choices, own));
        }
        let maker = record.agent(&agent.parent).map_err(|why| Error::file(&self.name, why))?;
        let may_use = worker(self.files(), &maker.name, &maker.role, &[])?.may_use;
        let choices = choices.within(&may_use);
        let own = choices.choose(None, Some(&Pick { model: agent.model.clone(), why: format!("picked by {}", maker.name) }));
        Ok((choices, own))
    }

    /// The model it asks from now on: its maker's pick, where the maker's file lets it use that one; else its role's own;
    /// else the app's. Where that one gave no answer just now, it is the one that stands in for it. By the record as it
    /// is now: it may have been given another since this turn began.
    fn asks(&self, name: &str, chat: &str, pin: Option<&str>) -> Result<Chosen, Error> {
        let (by, files) = (self.managing(), self.files());
        self.change(|mission| {
            mission.failed.retain(|failed| failed.is_left_alone(by.again_after));
            mission.agent_mut(name)?.knows_who_worked(files, &self.choices())?;
            let agent = mission.agent(name)?;
            let (choices, own) = self.own(mission, agent, pin).map_err(|problem| problem.to_string())?;
            let chosen = match mission.asks_now(agent, &choices, own.clone(), &by.stand_ins, by.again_after) {
                Some(chosen) => chosen,
                None if agent.may_go_to(&own, &own, &choices, &by.stand_ins) => own,
                None => return Err(format!("what {name} did was done on this computer, and its model, {}, is not on it", own.name)),
            };
            // One that keeps what it was told in a session knows nothing of what another did since: it begins a new
            // one, with the whole prompt. (First this: were the app ended between the two, it would only stand there twice.)
            if !agent.asks.is_empty() && agent.asks != chosen.name {
                files.append(chat, &[Message::now(Role::Session, "")]).map_err(|problem| problem.to_string())?;
            }
            let is_with_failed = mission.is_left_alone(name, &chosen.name, by.again_after);
            let agent = mission.agent_mut(name)?;
            (agent.asks, agent.is_with_failed) = (chosen.name.clone(), is_with_failed);
            agent.was_here |= chosen.settings.stays_here();
            if !agent.had.contains(&chosen.name) {
                agent.had.push(chosen.name.clone());
            }
            Ok(chosen)
        })
    }

    /// The models that its maker may give it now, but for the one it has and those that failed. What one on
    /// this computer did goes to no other.
    fn others(&self, mission: &Mission, name: &str) -> Result<Vec<String>, String> {
        let (agent, again_after) = (mission.agent(name)?, self.managing().again_after);
        let maker = mission.agent(&agent.parent)?;
        let may_use = worker(self.files(), &maker.name, &maker.role, &[]).map_err(|problem| problem.to_string())?.may_use;
        let choices = self.choices().within(&may_use);
        let may_go_on = |model: &&str| *model != agent.asks && !mission.is_left_alone(name, model, again_after) && (!agent.was_here || choices.is_here(model));
        Ok(choices.to_pick().into_iter().filter(may_go_on).map(str::to_string).collect())
    }

    /// The same as the record alone has it: with what its role's file names.
    fn own_now(&self, mission: &Mission, agent: &Agent) -> Result<(Choices, Chosen), String> {
        let pin = worker(self.files(), &agent.name, &agent.role, &[]).map_err(|problem| problem.to_string())?.model;
        self.own(mission, agent, pin.as_deref()).map_err(|problem| problem.to_string())
    }

    /// The model that stands in for this one's as the record has it now; none where each of them failed.
    fn stand_in(&self, mission: &Mission, name: &str) -> Result<Option<Chosen>, String> {
        let (agent, by) = (mission.agent(name)?, self.managing());
        let (choices, own) = self.own_now(mission, agent)?;
        Ok(mission.asks_now(agent, &choices, own, &by.stand_ins, by.again_after))
    }

    /// Its maker gave it another meanwhile, which it asks from its next turn on.
    fn has_been_given(&self, mission: &Mission, name: &str) -> Result<bool, String> {
        let agent = mission.agent(name)?;
        let (by, (choices, own)) = (self.managing(), self.own_now(mission, agent)?);
        Ok(!agent.model.is_empty() && own.name != agent.asks && !mission.is_left_alone(name, &own.name, by.again_after) && agent.may_go_to(&own, &own, &choices, &by.stand_ins))
    }

    /// Whether another model could go on for this one, were its own to give no answer.
    fn has_another(&self, name: &str) -> Result<bool, Error> {
        let mut mission = self.record()?;
        let failed = Failed { model: mission.agent(name).map_err(|why| Error::file(&self.name, why))?.asks.clone(), at: super::now(), ..Failed::default() };
        mission.has_failed(failed);
        let has = || Ok(self.has_been_given(&mission, name)? || self.stand_in(&mission, name)?.is_some() || name != LEADS && !mission.awaits(name) && !self.others(&mission, name)?.is_empty());
        has().map_err(|why: String| Error::file(&self.name, why))
    }

    /// Its model was asked again and again, and gives no answer: another goes on, or its maker is told.
    fn gave_no_answer(&self, name: &str, why: &str, failed: Failed) -> Result<(), Error> {
        let by = self.managing();
        self.change(|mission| {
            let agent = mission.agent(name)?;
            // (Stopped, ended or told something else meanwhile: that counts.)
            if mission.is_stopped() || agent.stands.is_over() || agent.first == AT_ONCE {
                return Ok(());
            }
            let was = agent.asks.clone();
            mission.has_failed(Failed { model: was.clone(), why: why.into(), at: super::now(), ..failed });
            mission.agent_mut(name)?.silent = 0;
            if self.has_been_given(mission, name)? {
                return Ok(());
            }
            let next = self.stand_in(mission, name)?;
            if name != LEADS && next.is_none() {
                return self.needs_another(mission, name, &was, why);
            }
            let Some(next) = next else {
                // (What failed for others alone, or was never one of its own, says nothing of why it stops.)
                let own = self.own_now(mission, mission.agent(name)?)?.1.name;
                let is_its = |failed: &&Failed| failed.counts_for(name) && (failed.model == was || named(&by.stand_ins).contains(&failed.model.as_str()) || failed.model == own);
                let each: Vec<String> = mission.failed.iter().filter(is_its).map(|failed| format!("{}: {}", failed.model, failed.why)).collect();
                mission.stops(&if each.len() > 1 { format!("no model gives an answer. {}", each.join("; ")) } else { why.to_string() });
                return Ok(());
            };
            mission.paper.has_seen(&one_line(&format!("{was} gave no answer to {name} ({why}): {} goes on in its place", next.name)));
            mission.agent_mut(name)?.first = fill(&by.instead, &[("{was}", &was), ("{why}", why), ("{now}", &next.name)]);
            Ok(())
        })
    }

    /// Its maker is told, and which models it could go on with. It is not counted as one that came back in vain, but
    /// where that model had given no answer before its turn began: who makes others for it over and over is stopped.
    fn needs_another(&self, mission: &mut Mission, name: &str, was: &str, why: &str) -> Result<(), String> {
        let parent = mission.agent(name)?.parent.clone();
        let (others, in_vain) = (self.others(mission, name)?, mission.agent(&parent)?.in_vain);
        if others.is_empty() {
            return self.cannot(mission, name, why);
        }
        let another = fill(&self.managing().another, &[("{was}", was), ("{name}", name), ("{models}", &others.join(", "))]);
        let ended: Vec<String> = mission.made_by(name).filter(|child| !child.stands.is_over()).map(|child| child.name.clone()).collect();
        // (A prompt that was refused is known of nobody else, so each new one would begin as if nothing had failed.)
        let is_counted = mission.agent(name)?.is_with_failed || mission.failed.iter().any(|failed| failed.model == was && failed.only_for == name);
        if !is_counted {
            mission.agent_mut(&parent)?.in_vain = 0;
        }
        self.over(mission, name, About::Stuck, &format!("It could not go on: {why}\n{another}"), None)?;
        if !ended.is_empty() {
            tells(mission, name, &format!("Those you had made ended with your last turn: {}. Say to each that is still of use to go on.", ended.join(", ")));
        }
        if !is_counted {
            mission.agent_mut(&parent)?.in_vain = in_vain;
        }
        Ok(())
    }

    /// Before each model call: it is counted, its letters come into its chat, and it is asked how it stands when it is
    /// time. Nothing of that waits for anybody.
    fn before_a_call(&self, name: &str) -> Result<(), Error> {
        let (by, record) = (self.managing(), self.record()?);
        let agent = record.agent(name).map_err(|why| Error::file(&self.name, why))?;
        if agent.stands != Stands::AtWork || record.is_stopped() {
            return Err(Error::ByPerson);
        }
        let chat = record.chat(name);
        let there = self.files().messages(&chat)?;
        let mut messages = self.change(|mission| Ok(mission.gives(name, &there)))?;
        let asks = self.change(|mission| {
            let agent = mission.agent_mut(name)?;
            (agent.calls, agent.of_goal, agent.since) = (agent.calls + 1, agent.of_goal + 1, agent.since + 1);
            if agent.parent.is_empty() {
                return Ok(false);
            }
            let over = agent.since.checked_sub(agent.every.unwrap_or(by.status_every) + agent.was_asked * by.status_within + 1);
            let Some(_) = over else { return Ok(false) };
            if agent.was_asked < 2 {
                agent.was_asked += 1;
                return Ok(true);
            }
            let now = there.iter().rev().find(|message| message.role == Role::Tool).map(|message| crate::quest::watch::short(&message.words, 200));
            gives_status(mission, name, Status { now: now.unwrap_or_default(), is_by_code: true, ..Status::default() }, &there).map(|()| false)
        })?;
        if asks {
            messages.push(Message::now(Role::Engine, by.status.clone()));
        }
        self.files().append(&chat, &messages)?;
        // (Given once they stand in its chat, and not before.)
        let there = [there, messages].concat();
        self.change(|mission| Ok(mission.gives(name, &there))).map(|_| ())
    }

    /// Its program ends with its turn, and its session stays: the next turn goes on in it by its name.
    fn sleeps(&self, chat: &str, inference: &Arc<dyn Inference>) {
        let messages = self.files().messages(chat).unwrap_or_default();
        if let Some((key, _)) = messages.iter().rfind(|message| message.role == Role::Session).and_then(|message| message.words.split_once(' ')) {
            inference.ends(key);
        }
    }

    async fn runs(&self, name: &str, mut engine: ReactEngine, main: &Main, stop: &Stop) -> Result<(), Error> {
        let mut failures = 0;
        loop {
            let (record, first) = self.change(|mission| {
                let agent = mission.agent_mut(name)?;
                // (It was asked how it stands, and its turn ended without a word on that: cut off, sent back, or woken at
                // once. The count stands, so its first call now asks it again.)
                agent.was_asked = 0;
                let first = std::mem::take(&mut agent.first);
                Ok((mission.clone(), if first == AT_ONCE { String::new() } else { first }))
            })?;
            let agent = record.agent(name).map_err(|why| Error::file(&self.name, why))?;
            let came = match agent.of_goal {
                0 => engine.run(&self.task(&record, agent, &first)).await,
                _ => engine.goes_on(&first).await,
            };
            let then = match came {
                Ok(words) => match self.after_a_reply(name, &words, main, stop).await? {
                    Then::Over if self.record()?.agent(name).is_ok_and(|agent| agent.stands.is_over()) => {
                        engine.clear_goal()?;
                        return Ok(());
                    }
                    then => then,
                },
                Err(Error::ByPerson) => return Ok(()),
                Err(Error::Model(why) | Error::Refused(why)) if failures < AGAIN => {
                    failures += 1;
                    if stop.or_stopped((self.hands.clock)(PAUSE * failures)).await.is_none() {
                        return Ok(());
                    }
                    Then::Again(format!("Your last call got no answer ({why}), and is made again."))
                }
                Err(Error::Model(why)) => return self.gave_no_answer(name, &why, Failed::default()),
                Err(Error::Refused(why)) => return self.gave_no_answer(name, &why, Failed { only_for: name.into(), ..Failed::default() }),
                Err(problem) => return self.change(|mission| self.cannot(mission, name, &problem.to_string())),
            };
            match then {
                Then::Over => return Ok(()),
                Then::Again(words) => self.change(|mission| Ok(mission.agent_mut(name)?.first = words))?,
            }
        }
    }

    /// What one is told that begins: the super agent the mission, any other the goal its maker gave it.
    fn task(&self, record: &Mission, agent: &Agent, first: &str) -> String {
        if agent.name == LEADS {
            return format!("{}\n\nThe mission as it stands, which mission.read shows at any time:\n{}\n\n{first}", record.paper.mission, record.paper.write()).trim().to_string();
        }
        let by = self.managing();
        let when = agent.item.and_then(|n| record.list_of(&agent.parent).iter().find(|item| item.n == n)).map(|item| item.when.clone()).filter(|when| !when.is_empty());
        let task = fill(&by.text, &[("{lead}", &agent.parent), ("{goal}", &agent.goal), ("{when}", when.as_deref().unwrap_or("you saw it with a tool of yours")), ("{mission}", &record.paper.mission)]);
        let apart = if agent.is_apart { format!("\n{}", by.apart) } else { String::new() };
        format!("{task}{apart}\n\n{first}").trim().to_string()
    }

    // ── After a reply ────────────────────────────────────────────────────

    async fn after_a_reply(&self, name: &str, words: &str, main: &Main, stop: &Stop) -> Result<Then, Error> {
        let by = self.managing();
        if name == LEADS {
            return self.change(|mission| Ok(ends_a_turn(mission, words, &by.nobody)));
        }
        let record = self.record()?;
        let agent = record.agent(name).map_err(|why| Error::file(&self.name, why))?.clone();
        let begins = |word: &str| words.trim_start_matches(['*', '#', ' ', '`']).to_lowercase().starts_with(word);
        // (What came while it wrote its reply, it has not heard yet.)
        if record.awaits(name) || record.has_to_hear(name) {
            let there = self.files().messages(&record.chat(name))?;
            let needs_its_maker = begins("stuck:") || begins("ask:");
            return self.change(|mission| {
                // (One that waits makes no call for a while: how it stands is what it says now. What it is stuck at it says
                // to its maker also where nobody asked: that wakes it.)
                if (needs_its_maker || mission.agent(name)?.was_asked > 0) && !mission.has_to_hear(name) {
                    let waits: Vec<&str> = mission.made_by(name).filter(|child| !child.stands.is_over()).map(|child| child.name.as_str()).collect();
                    let words = words.trim().to_string();
                    let (done, stuck) = if needs_its_maker { (String::new(), words) } else { (words, String::new()) };
                    let status = Status { done, stuck, now: format!("waits for {}", waits.join(", ")), is_last_word: true, ..Status::default() };
                    gives_status(mission, name, status, &there)?;
                }
                let agent = mission.agent_mut(name)?;
                (agent.stands, agent.came) = (Stands::Rests, words.to_string());
                Ok(Then::Over)
            });
        }
        if begins("stuck:") || begins("ask:") {
            let about = if begins("ask:") { About::Asks } else { About::Stuck };
            return self.change(|mission| self.over(mission, name, about, words, None)).map(|()| Then::Over);
        }
        let open: Vec<String> = agent.pad.iter().filter(|item| matches!(item.mark, Mark::Open | Mark::AtWork)).map(|item| format!("{}. {}", item.n, item.what)).collect();
        if !open.is_empty() && agent.back < by.back {
            return self.goes_back(name, &fill(&by.undone, &[("{open}", &open.join("; "))]));
        }
        let when = agent.item.and_then(|n| record.list_of(&agent.parent).iter().find(|item| item.n == n)).map(|item| item.when.clone()).unwrap_or_default();
        let made = calls(&self.files().messages(&record.chat(name))?);
        let here = if agent.is_apart { self.home_of(&record, &agent)? } else { main.home.clone() };
        let chat = record.chat(name);
        let Some(verdict) = stop.or_stopped(Box::pin(shown(&when, &here, &chat, &made, words))).await else { return Ok(Then::Over) };
        // (What was refused since it was ended, or the mission was stopped, has not failed.)
        if stop.is_set() || self.has_ended() {
            return Ok(Then::Over);
        }
        if let Verdict::Fails(why) = &verdict {
            if agent.back < by.back {
                return self.goes_back(name, &fill(&by.fails, &[("{why}", why)]));
            }
            return self.change(|mission| self.over(mission, name, About::Stuck, &format!("its proof fails: {why}\nIt says: {words}"), Some(&verdict))).map(|()| Then::Over);
        }
        let _alone = self.joins.through().await;
        // (What was ended while it waited for its turn does not come into the folder.)
        if stop.is_set() {
            return Ok(Then::Over);
        }
        let named = agent.item.and_then(|n| record.list_of(&agent.parent).iter().find(|item| item.n == n)).map_or(agent.goal.clone(), |item| item.title().to_string());
        match self.joined(&record, &agent, main, &when, &made, words, verdict, &one_line(&named), stop).await {
            Joined::Back(_) | Joined::Not(_) if stop.is_set() || self.has_ended() => {}
            Joined::In(verdict, changed, note) => {
                self.change(|mission| {
                    let agent = mission.agent_mut(name)?;
                    (agent.changed, agent.has_copy) = (changed.clone(), false);
                    self.over(mission, name, About::Done, &format!("{words}{}{note}", if changed.is_empty() { String::new() } else { format!("\nChanged: {}", changed.join(", ")) }), Some(&verdict))
                })?;
                if agent.is_apart {
                    // (Only once it is written that it is in: one that is left takes only room, and the next of its name its place.)
                    let _ = main.throws_away(name).await;
                }
            }
            Joined::Back(files) if agent.back < by.back => return self.goes_back(name, &fill(&by.both, &[("{files}", &files.join(", "))])),
            Joined::Back(files) => {
                let why = format!("Not taken in: {} was changed in the folder and in its copy, and it did not make one of both.\n{}", files.join(", "), main.both(name, &files).await);
                self.change(|mission| self.over(mission, name, About::Stuck, &format!("{why}\nIt says: {words}"), Some(&Verdict::Fails(one_line(&why)))))?;
            }
            Joined::Not(why) => self.change(|mission| self.over(mission, name, About::Stuck, &format!("{why}\nIt says: {words}"), Some(&Verdict::Fails(one_line(&why)))))?,
            Joined::Stopped => {}
        }
        Ok(Then::Over)
    }

    fn goes_back(&self, name: &str, words: &str) -> Result<Then, Error> {
        self.change(|mission| Ok(mission.agent_mut(name)?.back += 1))?;
        Ok(Then::Again(words.to_string()))
    }

    fn home_of(&self, record: &Mission, agent: &Agent) -> Result<Home, Error> {
        let spec = worker(self.files(), &record.chat(&agent.name), &agent.role, &[])?;
        Ok(Home::of(&self.hands.desk, &engine::EngineSpec { folder: Some(copy_of(&record.folder, &own(&agent.name))), ..spec }))
    }

    /// What others who work in the folder itself wrote there and may be in the middle of.
    fn of_others(&self, record: &Mission, name: &str) -> Vec<String> {
        let written = |name: &str| -> BTreeSet<String> {
            let messages = self.files().messages(&record.chat(name)).unwrap_or_default();
            calls(&messages).iter().filter(|call| !call.has_failed()).filter_map(what_it_changes).map(|file| file.trim_start_matches("./").to_string()).collect()
        };
        let others = record.crew.iter().filter(|other| other.name != name && !other.is_apart && !other.stands.is_over());
        let mine = written(name);
        others.flat_map(|other| written(&other.name)).filter(|file| !mine.contains(file)).collect()
    }

    /// Takes a worker's copy into the folder and looks once more, there; then keeps what it changed as a step.
    #[allow(clippy::too_many_arguments)]
    async fn joined(&self, record: &Mission, agent: &Agent, main: &Main, when: &str, made: &[engine::Called], words: &str, verdict: Verdict, what: &str, stop: &Stop) -> Joined {
        let commits = async |step: Step<'_>| main.commits(what, step).await.err().map_or(String::new(), |why| format!("\n(It is not kept as a step of its own: {})", super::shown::end_of(&why)));
        if !agent.is_apart {
            let note = commits(Step::AllBut(&self.of_others(record, &agent.name))).await;
            return if !note.is_empty() && (stop.is_set() || self.has_ended()) { Joined::Stopped } else { Joined::In(verdict, Vec::new(), note) };
        }
        let changed = match main.takes_in(&agent.name).await {
            Ok(changed) => changed,
            Err(Not::Marked(files)) => return Joined::Back(files),
            Err(Not::Both(files)) => return Joined::Not(format!("Not taken in: {} was changed in the folder and in its copy.\n{}", files.join(", "), main.both(&agent.name, &files).await)),
            Err(Not::Failed(why)) => return Joined::Not(format!("Not taken in: {}", super::shown::end_of(&why))),
        };
        let chat = record.chat(&agent.name);
        let verdict = match stop.or_stopped(Box::pin(shown(when, &main.home, &chat, made, words))).await {
            // (It was not seen to hold there: it comes in again when this goes on.)
            None => {
                let _ = main.takes_out(&agent.name).await;
                return Joined::Stopped;
            }
            Some(Verdict::Fails(_)) if stop.is_set() || self.has_ended() => {
                let _ = main.takes_out(&agent.name).await;
                return Joined::Stopped;
            }
            Some(Verdict::Fails(why)) => {
                let out = main.takes_out(&agent.name).await.err().map_or(String::new(), |why| format!(" (and could not be taken out again: {})", super::shown::end_of(&why)));
                return Joined::Not(format!("It holds alone and not together with what others made, so it is not in the folder: {why}{out}"));
            }
            Some(verdict) => verdict,
        };
        let note = commits(Step::Of(&changed)).await;
        if !note.is_empty() && (stop.is_set() || self.has_ended()) {
            let _ = main.takes_out(&agent.name).await;
            return Joined::Stopped;
        }
        Joined::In(verdict, changed, note)
    }

    /// One is over: its item is ticked, or not, and its maker called back.
    fn over(&self, mission: &mut Mission, name: &str, about: About, words: &str, verdict: Option<&Verdict>) -> Result<(), String> {
        let (parent, item, took) = {
            let agent = mission.agent(name)?;
            if agent.stands.is_over() {
                return Ok(());
            }
            (agent.parent.clone(), agent.item, mission.with_all_under(name).iter().filter_map(|name| mission.agent(name).ok()).map(|agent| agent.of_goal).sum())
        };
        // Whoever it made works for nobody now.
        for child in mission.made_by(name).filter(|child| !child.stands.is_over()).map(|child| child.name.clone()).collect::<Vec<_>>() {
            super::tools::ends(mission, &child, "who made it is over");
        }
        let mut proof = String::new();
        if let Some(n) = item
            && let Some(items) = mission.list_of_mut(&parent)
        {
            let fails = Verdict::Fails(one_line(words));
            paper::ticks(items, n, verdict.unwrap_or(&fails), took);
            if let Some(item) = items.iter().find(|item| item.n == n) {
                let ready: Vec<String> = items.iter().filter(|other| other.needs.contains(&n) && other.is_ready(items)).map(|other| other.n.to_string()).collect();
                let can = if ready.is_empty() { String::new() } else { format!("\nCan be begun now: {}", ready.join(", ")) };
                proof = format!("\nItem {n}: {}. {}{can}", if item.mark == Mark::Made { &item.seen } else { &item.next }, estimate(item));
            }
        }
        self.counts(mission, name, about, verdict)?;
        // (Asked how it stands, it ended: its callback says it.)
        if mission.agent(name)?.was_asked > 0 {
            let words = words.trim().to_string();
            let (done, stuck) = if about == About::Done { (words, String::new()) } else { (String::new(), words) };
            let messages = self.files().messages(&mission.chat(name)).unwrap_or_default();
            keeps_status(mission, name, Status { done, stuck, is_last_word: true, ..Status::default() }, &messages)?;
        }
        if parent == LEADS && about == About::Done {
            let line = format!("{}: {}", item.map_or(name.to_string(), |n| n.to_string()), crate::quest::watch::short(&one_line(words), 200));
            mission.paper.has_seen(&line);
        }
        mission.calls_back(name, about, &format!("{words}{proof}"))
    }

    /// Whether anything is shown by its end: a proof, or a file that is another. Else its maker is told, once so many
    /// came back in vain; one that makes yet another is told why not (`tools.rs`).
    fn counts(&self, mission: &mut Mission, name: &str, about: About, verdict: Option<&Verdict>) -> Result<(), String> {
        let agent = mission.agent(name)?;
        let (parent, by) = (agent.parent.clone(), self.managing());
        let wrote = || {
            let messages = self.files().messages(&mission.chat(name)).unwrap_or_default();
            let of_now: Vec<Message> = messages.into_iter().filter(|message| message.at >= agent.began).collect();
            calls(&of_now).iter().any(|call| !call.has_failed() && what_it_changes(call).is_some())
        };
        let under = || mission.with_all_under(name).iter().any(|name| mission.agent(name).is_ok_and(|agent| !agent.changed.is_empty()));
        let is_shown = about == About::Done && (matches!(verdict, Some(Verdict::Shown(_))) || under() || wrote());
        let maker = mission.agent_mut(&parent)?;
        maker.in_vain = if is_shown { 0 } else { maker.in_vain + 1 };
        let count = maker.in_vain;
        if count == by.same as u32 {
            tells(mission, &parent, &fill(&by.in_vain, &[("{count}", &count.to_string())]));
        }
        Ok(())
    }

    /// It cannot go on, and that is no fault of its work.
    fn cannot(&self, mission: &mut Mission, name: &str, why: &str) -> Result<(), String> {
        if name == LEADS {
            mission.stops(why);
            return Ok(());
        }
        let parent = mission.agent(name)?.parent.clone();
        self.over(mission, name, About::Stuck, &format!("It could not go on: {why}"), None)?;
        if parent == LEADS {
            tells(mission, LEADS, "Look with health.look before you make another: the same may happen to that one.");
        }
        Ok(())
    }
}

/// What one call took, as its model's program says it.
pub(super) fn took(files: &Arc<dyn Store>, mission: &str, name: &str, text: &str) {
    let Ok(took) = serde_json::from_str::<Took>(text) else { return };
    let is_used_up = took.plan.iter().any(|limit| limit.is_beyond);
    // (What a call took is of no use to a mission that was forgotten meanwhile.)
    let _ = change(files, mission, |mission| {
        if is_used_up && !mission.may.beyond {
            mission.stops("the plan is used up, and going on is paid for apart");
        }
        let used = &mut mission.agent_mut(name)?.used;
        used.read += took.read.unwrap_or(0);
        used.cached += took.cached.unwrap_or(0);
        used.wrote += took.wrote.unwrap_or(0);
        used.seconds += (took.all.unwrap_or(0) / 1000) as u32;
        Ok(())
    });
}

/// The super agent's turn is over. It rests while somebody works or something is awaited; else it is told once that
/// nobody does, and the second time, with nothing another in between, the mission waits for the person.
fn ends_a_turn(mission: &mut Mission, words: &str, nobody: &str) -> Then {
    let awaits = mission.awaits(LEADS) || mission.has_to_hear(LEADS);
    let is_waiting = matches!(mission.state, State::Waits(_));
    let is_silent = !awaits && !is_waiting && !is_told(mission);
    let Ok(leads) = mission.agent_mut(LEADS) else { return Then::Over };
    leads.came = words.to_string();
    if is_silent {
        return Then::Again(nobody.to_string());
    }
    leads.stands = Stands::Rests;
    Then::Over
}

/// Whether it was told already that nobody works, and nothing more is shown since: then the mission waits. (What it only
/// wrote about its way is no work.) Else it is kept that it is told now.
fn is_told(mission: &mut Mission) -> bool {
    let made = |items: &[super::list::Item]| items.iter().filter(|item| item.mark == Mark::Made).count();
    let steps: usize = mission.crew.iter().map(|agent| made(&agent.pad)).sum();
    let now = format!("{} ideas, {steps} steps, {} files", made(&mission.paper.ideas), mission.crew.iter().map(|agent| agent.changed.len()).sum::<usize>());
    if mission.told.as_ref() != Some(&now) {
        mission.told = Some(now);
        return false;
    }
    mission.state = State::Waits(if mission.open_questions().next().is_some() { "a question" } else { "nobody began anything" }.into());
    true
}
