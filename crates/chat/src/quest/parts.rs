//! parts.rs: several items of one quest at once: which may begin beside those at work, the copies they are made in,
//! and how what was found right comes into the folder. What is to be done next is decided in `job/parts.rs`.
//!
//! ```text
//!   quests/shop                         the folder: only the code writes in it while items have copies
//!   quests/shop.copies/shop-1.2/from    how the folder was when the copy was made
//!                               /own    what the item is made in
//!                               /try    what it is tried in, so that nothing a tester does is joined
//! ```
//!
//! | a second one begins | when |
//! |---|---|
//! | the server its model is on answers one more at once, or it is another server | at once |
//! | everyone at work runs a long command, or waits for a yes | then |
//! | else | in turn, and the page says why |
//!
//! Each step is done from the record and written down once it is whole, as in `rounds.rs`. The copies stay on the
//! machine the folder is in, so nothing made in the sandbox comes onto this computer.

use std::future::poll_fn;
use std::pin::Pin;
use std::task::Poll;

use engine::inference::line;
use engine::message::seconds_since;
use engine::tool::means;
use engine::Error;

use super::moment::Does as Doing;
use super::rounds::{Differs, Folders, NOT_ITS_OWN, lines};
use super::work::Hands;
use super::{Quest, change, jobs, now, shape};
use crate::desk::Work;
use crate::job::parts::{Join, LAID};
use crate::job::{self, InTurn, Item, Job, Next, State};
use crate::machine::Machine;
use crate::roles::{Role, for_items, worker};

pub(super) const FROM: &str = "from";
pub(super) const OWN: &str = "own";

/// Calls of a folder that change nothing in it.
const ONLY_LOOK: [&str; 5] = ["files.open", "files.close", "terminal.output", "preview.look", "canvas"];
/// All calls that have to do with the folder.
const OF_THE_FOLDER: [&str; 3] = ["files", "terminal", "preview"];

/// Where something is done, as far as it stands in the way of others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// In the folder itself, by a model that can write there.
    Folder,
    /// In the folder too, but it only looks, or has nothing to do with it.
    Looks,
    /// In a copy of its own.
    Own,
    /// The code copies the folder, or writes in it.
    Code,
    /// The code measures: nobody else is at work then.
    Alone,
}

impl Place {
    fn is_in_the_way_of(self, other: Place) -> bool {
        use Place::*;
        match (self, other) {
            (Alone, _) | (_, Alone) | (Folder, Folder) | (Folder, Own) | (Own, Folder) => true,
            (Folder, _) | (_, Folder) => true,
            (Code, Code) => true,
            _ => false,
        }
    }
}

/// One step that goes on.
struct Going<'a> {
    next: Next,
    place: Place,
    /// The server that whoever does it asks, or who goes on with it at once; none: no model does.
    server: Option<String>,
    work: Pin<Box<dyn Future<Output = Result<(), Error>> + 'a>>,
}

/// All that go on now, by turns on this one thread.
#[derive(Default)]
pub(super) struct AtOnce<'a>(Vec<Going<'a>>);

impl AtOnce<'_> {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Until one of them is over, or `looks` is: what came of it, or none.
    pub async fn one_is_over(&mut self, looks: impl Future<Output = ()>) -> Option<Result<(), Error>> {
        let mut looks = std::pin::pin!(looks);
        poll_fn(|cx| {
            for at in 0..self.0.len() {
                if let Poll::Ready(came) = self.0[at].work.as_mut().poll(cx) {
                    self.0.remove(at);
                    return Poll::Ready(Some(came));
                }
            }
            looks.as_mut().poll(cx).map(|()| None)
        })
        .await
    }
}

impl AtOnce<'_> {
    /// All others are let go of, and what is just taken into the folder is taken in whole.
    pub async fn joins_are_over(&mut self) {
        self.0.retain(|one| matches!(one.next, Next::Join(_) | Next::TakeIn(_)));
        while !self.is_empty() {
            self.one_is_over(std::future::pending()).await;
        }
    }
}

impl Hands {
    /// Begins each step that can be done now and is in nobody's way. Why the first of the others waits, where one does.
    pub(super) fn begin_what_can<'a>(&self, quest: &Quest, job: &Job, going: &mut AtOnce<'a>, step: impl Fn(Next) -> Pin<Box<dyn Future<Output = Result<(), Error>> + 'a>>) -> Result<Option<InTurn>, Error> {
        // Made, and it waits for the person whether it is tried again.
        let is_asked = |next: &Next| matches!(next, Next::Try(n) if quest.questions.iter().any(|question| question.is_open() && question.about.as_ref() == Some(&(job.name.clone(), *n))));
        let ready: Vec<Next> = job.ready().into_iter().filter(|next| !is_asked(next) && !going.0.iter().any(|one| one.next.item() == next.item())).collect();
        if ready.is_empty() {
            return Ok(None);
        }
        let there = for_items(&self.files, &self.toolbox);
        let by = Beside { hands: self, quest, job, there: &there };
        let mut waits = None;
        for next in ready {
            // (It is given its copy before it begins, where others may be at work beside it.)
            let next = if matches!(next, Next::Do(n) if by.wants_a_copy(n)) { Next::Copy(next.item()) } else { next };
            let place = by.place(next);
            if let Some(other) = going.0.iter().find(|one| one.place.is_in_the_way_of(place)) {
                let is = |known| [place, other.place].contains(&known);
                // (What the code does is over in a moment, and nothing to tell.)
                let why = if is(Place::Alone) { Some(InTurn::Measure) } else { is(Place::Folder).then(|| by.in_turn().unwrap_or(InTurn::Folder)) };
                waits = waits.or(why);
                // (What comes after it does not go before it: it would wait for ever.)
                break;
            }
            let server = by.server(next);
            if server.as_ref().is_some_and(|server| !by.helps(server, going)) {
                waits = waits.or(Some(InTurn::Model));
                continue;
            }
            going.0.push(Going { next, place, server, work: step(next) });
        }
        Ok(waits)
    }
}

/// What it is decided by whether one begins beside others.
struct Beside<'a> {
    hands: &'a Hands,
    quest: &'a Quest,
    job: &'a Job,
    there: &'a [Role],
}

impl Beside<'_> {
    /// What this item's maker can do to the folder: nothing, look, or write. A command may write.
    fn writes(&self, item: &Item) -> bool {
        let beneath = self.job.role_beneath(&item.role);
        let calls = self.there.iter().find(|role| role.name == beneath).map_or(&[][..], |role| &role.calls);
        let is_one_of = |names: &[&str], call: &str| names.iter().any(|name| means(name, call));
        let is_gone = |call: &str| item.without.iter().any(|gone| means(gone, call));
        calls.iter().any(|call| is_one_of(&OF_THE_FOLDER, call) && !is_one_of(&ONLY_LOOK, call) && !is_gone(call))
    }

    /// Why no copies are made here.
    fn in_turn(&self) -> Option<InTurn> {
        let machines = self.hands.desk.machines();
        let is_here = |item: &Item| worker(&self.hands.files, "one", self.job.role_beneath(&item.role), &[]).ok().and_then(|spec| machines.of(&spec).ok()) == Some(Machine::Computer);
        self.job.in_turn.or_else(|| (machines.asks && self.job.items.iter().any(is_here)).then_some(InTurn::Asks))
    }

    /// Whether this one, which is to begin, may have others at work beside it that write too.
    fn wants_a_copy(&self, n: usize) -> bool {
        let item = &self.job.items[n - 1];
        // (What was begun in the folder is finished there, and what goes round by round has copies of its own.)
        let may = item.part.is_none() && item.rounds.is_none() && self.writes(item) && self.quest.turns_on(&self.job.name, n).next().is_none();
        let is_beside = |(other, item): (usize, &Item)| item.is_not_done() && item.rounds.is_none() && self.job.are_apart(n, other) && self.writes(item);
        may && self.job.numbered().any(is_beside) && self.in_turn().is_none()
    }

    fn place(&self, next: Next) -> Place {
        let item = &self.job.items[next.item() - 1];
        match next {
            Next::Measure(_) | Next::TakeIn(_) => Place::Alone,
            _ if item.rounds.is_some() => Place::Alone,
            Next::Copy(_) | Next::Join(_) => Place::Code,
            Next::Compare(_) => Place::Own,
            Next::Do(_) | Next::Try(_) if item.is_apart() => Place::Own,
            Next::Do(_) | Next::Try(_) if self.writes(item) => Place::Folder,
            Next::Do(_) | Next::Try(_) => Place::Looks,
        }
    }

    /// The server that whoever does this will ask, or who goes on once the code has done it.
    fn server(&self, next: Next) -> Option<String> {
        let item = &self.job.items[next.item() - 1];
        let (role, picked) = match next {
            Next::Do(_) | Next::Copy(_) => (Some(item.role.clone()), &item.model),
            Next::Try(_) | Next::Compare(_) => (self.job.tester(item, self.there), &item.tries_with),
            _ => return None,
        };
        let spec = role.and_then(|role| worker(&self.hands.files, "one", self.job.role_beneath(&role), &[]).ok());
        Some(self.hands.choices().choose(spec.and_then(|spec| spec.model).as_deref(), picked.as_ref()).settings.place().to_string())
    }

    /// Whether one more who asks this server is done sooner by beginning now.
    fn helps(&self, server: &str, going: &AtOnce) -> bool {
        let at_work: Vec<&Going> = going.0.iter().filter(|one| one.server.is_some()).collect();
        let mine = at_work.iter().filter(|one| one.server.as_ref().is_some_and(|other| line::is_one_server(other, server))).count();
        at_work.is_empty() || line::has_room(server, mine) || at_work.iter().all(|one| self.waits_long(one.next.item()))
    }

    /// Who works on this one needs no model for some time: a long command runs, or the person is asked.
    fn waits_long(&self, n: usize) -> bool {
        let about = (self.job.name.clone(), n);
        let is_asked = self.quest.questions.iter().any(|question| question.is_open() && question.thing.is_some() && question.about.as_ref() == Some(&about));
        let long = shape::parts(&self.hands.files).long_command;
        let runs = self.hands.moments.at(&self.quest.name, &key(&self.job.name, n)).is_some_and(|now| matches!(now.does, Doing::Runs(_)) && seconds_since(&now.since).is_some_and(|seconds| seconds >= long));
        is_asked || runs
    }
}

/// An item as `Moments` names it.
pub fn key(job: &str, n: usize) -> String {
    format!("{job}.{n}")
}

// ── What the code does ───────────────────────────────────────────────────

impl Hands {
    /// The copy that an item is made in. Where there is no room for one, none is made in this job.
    pub(super) async fn copy_for(&self, job: &Job, n: usize) -> Result<(), Error> {
        let folders = self.folders(job, n)?;
        let joins = match &job.items[n - 1].part {
            Some(part) => part.joins.clone(),
            None => {
                if let Some(why) = self.has_no_room(&folders).await? {
                    return job::change(&self.files, &job.name, |job| job.goes_in_turn(n, why)).map(|_| ());
                }
                job::change(&self.files, &job.name, |job| job.has_a_copy(n, folders.machine()))?;
                None
            }
        };
        let made = async {
            folders.copy(None, FROM).await?;
            folders.copy(Some(FROM), OWN).await?;
            // All that the one had changed, and beside it how others made what two changed.
            if let Some((of, _)) = &joins {
                let before = self.folders(job, *of)?;
                self.is_where_it_was(job, *of, &before)?;
                let left = self.left(&job.items[*of - 1]);
                folders.asked(Work::TakeIn { folder: folders.main_folder(), from: before.name(FROM), to: before.name(OWN), beside: format!("{}/{LAID}", folders.name(OWN)), into: Some(folders.name(OWN)), left }).await?;
            }
            Ok(())
        };
        match made.await {
            Ok(()) => job::change(&self.files, &job.name, |job| job.copy_is_there(n)).map(|_| ()),
            // (Its disk filled meanwhile, say: what can be made without copies is.)
            Err(Error::Machine(_)) if joins.is_none() => {
                folders.remove("").await?;
                job::change(&self.files, &job.name, |job| job.goes_in_turn(n, InTurn::Room)).map(|_| ())
            }
            Err(problem) => Err(problem),
        }
    }

    /// Why the folder is not to be copied, looked at before anything is.
    async fn has_no_room(&self, folders: &Folders) -> Result<Option<InTurn>, Error> {
        let by = shape::parts(&self.files);
        let said = folders.asked(Work::Room { folder: folders.main_folder() }).await?;
        let kb: Vec<u64> = lines(&said).last().unwrap_or_default().split_whitespace().filter_map(|number| number.parse().ok()).collect();
        let [used, free] = kb[..] else { return Err(Error::Machine(format!("how much room there is could not be read: {said}"))) };
        // (How it was, its own, and what it is tried in.)
        let left = free.saturating_sub(used.saturating_mul(3));
        Ok(if used > by.most_mb * 1024 { Some(InTurn::Size) } else { (left < by.leave_mb * 1024).then_some(InTurn::Room) })
    }

    /// The copy was made on the machine that the folder is in now. What was made on another stays there.
    fn is_where_it_was(&self, job: &Job, n: usize, folders: &Folders) -> Result<(), Error> {
        let on = job.items[n - 1].part.as_ref().map_or("", |part| &part.on);
        if on == folders.machine() { Ok(()) } else { Err(Error::Machine(format!("\"{}\" was made in the {on}, and nothing of it comes into the folder on the {}: let the work go on where it was", job.items[n - 1].what, folders.machine()))) }
    }

    /// Looks at what was changed in the copy, before anybody tries it.
    pub(super) async fn compare(&self, job: &Job, n: usize) -> Result<(), Error> {
        let folders = self.folders(job, n)?;
        self.is_where_it_was(job, n, &folders)?;
        folders.quiet(OWN).await?;
        let found = self.differs(job, n, &folders).await?;
        let job = job::change(&self.files, &job.name, |job| job.compared(n, [found.own.clone(), found.both.clone()].concat(), found.left.clone()))?;
        // How each text was that it is not about, for who is to put it back.
        let item = &job.items[n - 1];
        if item.state == State::Open {
            let outside = found.own.iter().chain(&found.both).filter(|file| !job::is_in(&item.files, file)).cloned().collect();
            for (path, text) in folders.texts(FROM, outside).await? {
                folders.asked(Work::Write { folder: folders.folder(OWN), path: format!("{LAID}/{path}"), text }).await?;
            }
        }
        Ok(())
    }

    async fn differs(&self, job: &Job, n: usize, folders: &Folders) -> Result<Differs, Error> {
        folders.wake(OWN).await?;
        let mut found = folders.compared(FROM, OWN, self.left(&job.items[n - 1])).await?;
        found.left.retain(|file| !file.split('/').any(|name| name == LAID || NOT_ITS_OWN.contains(&name)));
        Ok(found)
    }

    /// What of this item is not joined: what is made anew where it is needed, but for what the item is about.
    fn left(&self, item: &Item) -> Vec<String> {
        let is_about = |name: &String| item.files.iter().any(|file| file.split('/').any(|step| step == name));
        shape::parts(&self.files).left().into_iter().filter(|name| !is_about(name)).chain([LAID.to_string()]).collect()
    }

    /// All that was found right in the copy comes into the folder, or nothing of it: where others changed the same files
    /// there, an item is made that joins the two.
    pub(super) async fn join(&self, job: &Job, n: usize) -> Result<(), Error> {
        let folders = self.folders(job, n)?;
        self.is_where_it_was(job, n, &folders)?;
        if job.items[n - 1].part.as_ref().is_some_and(|part| part.join.is_none()) {
            let found = self.differs(job, n, &folders).await?;
            if !found.both.is_empty() {
                let changed = [found.own, found.both.clone()].concat();
                return job::change(&self.files, &job.name, |job| job.conflicts(n, found.both.clone(), changed.clone())).map(|_| ());
            }
            let job = job::change(&self.files, &job.name, |job| job.joins(n, Join { files: found.own.clone(), is_beside: found.is_beside, at: now() }))?;
            if !job.is_being_joined(n) {
                return Ok(());
            }
        }
        let beside = folders.take_in(FROM, OWN, self.left(&job.items[n - 1])).await?;
        job::change(&self.files, &job.name, |job| job.was_joined(n, beside.clone())).map(|_| ())
    }

    /// Whoever was at work when the work broke off has let go.
    pub(super) fn let_go_of_turns(&self, name: &str) -> Result<(), Error> {
        change(&self.files, name, |quest| {
            quest.turns.iter_mut().filter(|turn| turn.ended.is_none()).for_each(|turn| (turn.ended, turn.came) = (Some(now()), super::how::How::BrokeOff.with("")));
            Ok(())
        })
        .map(|_| ())
    }

    /// The copies of the jobs that have ended are thrown away: at the end, and where the app was closed just then as the
    /// quest goes on. One that holds what nobody took in is kept. (One that cannot be removed is in the way of nothing.)
    pub(super) async fn throw_away_copies(&self, quest: &str) {
        for job in jobs(&self.files, quest).unwrap_or_default().iter().filter(|job| job.summary.is_some()) {
            let has_copies = |item: &Item| item.rounds.as_ref().is_some_and(|rounds| !rounds.each.is_empty()) || item.has_copies || item.part.is_some();
            let is_kept = |n: usize, item: &Item| item.part.is_some() && !matches!(item.state, State::Split { .. }) && !job.is_in_the_folder(n);
            for (n, _) in job.numbered().filter(|(n, item)| has_copies(item) && !is_kept(*n, item)) {
                if let Ok(folders) = self.folders(job, n) {
                    let _ = folders.remove("").await;
                }
            }
        }
    }
}

/// What a letter says of what others make, and of the copy its item is made in. (Whoever is told all the person wants, and
/// not that others make the rest of it, makes that too.)
pub(super) fn told(job: &Job, n: usize) -> String {
    let item = &job.items[n - 1];
    let others = |is_beside: bool, told: &str| {
        let is_other = |(other, item): &(usize, &Item)| *other != n && item.is_not_done() && !item.is_question && !matches!(item.state, State::Split { .. }) && job.are_apart(n, *other) == is_beside;
        let each: String = job.numbered().filter(is_other).map(|(_, item)| format!("\n- {}", item.what)).collect();
        if each.is_empty() { String::new() } else { format!("\n\n{told} Leave them out:{each}") }
    };
    let beside = if item.is_apart() { "Others make these beside you, in copies of their own." } else { "Others make these, before you or after you." };
    let others = others(true, beside) + &others(false, "These are made after yours, by others.");
    let joins = item.part.as_ref().filter(|_| item.is_apart()).and_then(|part| part.joins.as_ref()).map_or(String::new(), |(_, both)| {
        let each = both.iter().map(|file| format!("\n- {file}: how others made it is in {LAID}/{file}")).collect::<String>();
        format!("\n\nTwo changed the same files, each without the other. The folder you are in has all that is there already, and these as the one made them. Make one of both of them, so that nothing either had is lost, and change nothing else:{each}")
    });
    others + &joins
}

#[cfg(test)]
mod tests;
