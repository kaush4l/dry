//! inference/line.rs: who is answered next, when more ask one server than it answers at once.
//!
//! ```text
//!   the person's words ─┐
//!   the super agent ────┼─► the line of http://127.0.0.1:1234 ─► as many at once as it is set to
//!   the items in turn ──┘        (one line for each server)
//! ```
//!
//! Within a rank it is first come, first served, so items take turns by themselves: each gets one answer
//! and stands at the end again. One that was passed over often enough goes next, whoever it is.
//!
//! A place is given back when the server is done with the request, not when nobody waits for it any more:
//! on a computer a request that was let go of still keeps the server at work (`http.rs`).

use std::collections::BTreeMap;
use std::future::poll_fn;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Poll, Waker};

use super::Hears;
use super::address::is_here;

/// How many one server answers at once until somebody sets it: on this computer they would share one
/// machine; elsewhere they do not.
const HERE: usize = 1;
const ELSEWHERE: usize = 4;
/// So many others were answered before one that came first: then it is its turn.
const PASSED: usize = 8;

/// Who asks, the first to be answered first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Rank {
    /// What the person just said.
    #[default]
    Person,
    SuperAgent,
    Item,
}

/// Told `true` when it has to wait, and `false` when it has its place.
pub type Tells = Arc<dyn Fn(bool) + Send + Sync>;

/// How one asks for a place.
#[derive(Clone, Default)]
pub struct Stand {
    pub rank: Rank,
    /// How many its server answers at once; none: as `at_once` has it.
    pub at_once: Option<usize>,
    pub tells: Option<Tells>,
    /// Told what its model says while it says it; none: the answer comes whole.
    pub hears: Option<Hears>,
}

/// One server's line.
#[derive(Default)]
struct Line {
    answered: usize,
    waiting: Vec<Waiting>,
}

struct Waiting {
    came: u64,
    rank: Rank,
    at_once: usize,
    passed: usize,
    may_go: bool,
    waker: Option<Waker>,
}

#[derive(Default)]
struct Lines {
    of: BTreeMap<String, Line>,
    came: u64,
}

static LINES: Mutex<Lines> = Mutex::new(Lines { of: BTreeMap::new(), came: 0 });

fn lines() -> MutexGuard<'static, Lines> {
    LINES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The server at this address: every path of it is one server, and this computer has one name here.
fn server(address: &str) -> String {
    let (scheme, rest) = address.split_once("://").unwrap_or(("", address));
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default().to_lowercase();
    let port = host.rsplit_once(':').map(|(_, port)| port).filter(|port| !port.ends_with(']')).unwrap_or(if scheme == "https" { "443" } else { "80" });
    if is_here(address) { format!("here:{port}") } else { host }
}

/// How many the server at this address answers at once, until somebody sets it.
pub fn at_once(address: &str) -> usize {
    if is_here(address) { HERE } else { ELSEWHERE }
}

/// Whether the server at this address would answer one more at once, where `mine` of those who ask now, or will in a
/// moment, are the same one's.
pub fn has_room(address: &str, mine: usize) -> bool {
    mine < at_once(address) && lines().of.get(&server(address)).is_none_or(|line| line.waiting.is_empty() && line.answered < at_once(address))
}

/// Whether two addresses are of one server.
pub fn is_one_server(one: &str, other: &str) -> bool {
    server(one) == server(other)
}

/// A place at a server, until it is let go of.
pub struct Turn {
    server: String,
}

impl Drop for Turn {
    fn drop(&mut self) {
        leave(&self.server, None);
    }
}

/// One in the line; it leaves the line when nobody waits for it any more.
struct Waits {
    server: String,
    came: u64,
    has_gone: bool,
}

impl Drop for Waits {
    fn drop(&mut self) {
        if !self.has_gone {
            leave(&self.server, Some(self.came));
        }
    }
}

impl Stand {
    /// Waits for a place at the server at `address`.
    pub async fn turn(&self, address: &str) -> Turn {
        let server = server(address);
        let at_once = self.at_once.unwrap_or_else(|| at_once(address)).max(1);
        let mut waits = {
            let mut lines = lines();
            lines.came += 1;
            let came = lines.came;
            let line = lines.of.entry(server.clone()).or_default();
            line.waiting.push(Waiting { came, rank: self.rank, at_once, passed: 0, may_go: false, waker: None });
            wake(line.next());
            Waits { server: server.clone(), came, has_gone: false }
        };
        let tells = |waits: bool| self.tells.iter().for_each(|tells| tells(waits));
        let mut has_waited = false;
        poll_fn(|cx| {
            let may_go = {
                let mut lines = lines();
                let line = lines.of.entry(server.clone()).or_default();
                let at = line.waiting.iter().position(|one| one.came == waits.came).expect("it is in the line until it goes");
                line.waiting[at].waker = Some(cx.waker().clone());
                line.waiting[at].may_go.then(|| line.waiting.remove(at))
            };
            match may_go {
                Some(_) => {
                    waits.has_gone = true;
                    Poll::Ready(())
                }
                None => {
                    if !std::mem::replace(&mut has_waited, true) {
                        tells(true);
                    }
                    Poll::Pending
                }
            }
        })
        .await;
        tells(false);
        Turn { server }
    }
}

impl Line {
    /// Gives a place to whoever is next, while there is one. Whom to wake.
    fn next(&mut self) -> Vec<Waker> {
        let mut woken = Vec::new();
        loop {
            let still = self.waiting.iter().enumerate().filter(|(_, one)| !one.may_go);
            let Some((at, _)) = still.min_by_key(|(_, one)| (one.passed < PASSED, if one.passed < PASSED { one.rank } else { Rank::Person }, one.came)) else { return woken };
            if self.answered >= self.waiting[at].at_once {
                return woken;
            }
            self.answered += 1;
            let came = self.waiting[at].came;
            self.waiting.iter_mut().filter(|one| !one.may_go && one.came < came).for_each(|one| one.passed += 1);
            self.waiting[at].may_go = true;
            woken.extend(self.waiting[at].waker.take());
        }
    }
}

/// Gives a place back, or takes one who waited out of the line, with the place it may have been given.
fn leave(server: &str, came: Option<u64>) {
    let mut lines = lines();
    let Some(line) = lines.of.get_mut(server) else { return };
    let had_place = match came {
        None => true,
        Some(came) => line.waiting.iter().position(|one| one.came == came).is_some_and(|at| line.waiting.remove(at).may_go),
    };
    line.answered -= usize::from(had_place);
    let woken = line.next();
    if line.answered == 0 && line.waiting.is_empty() {
        lines.of.remove(server);
    }
    drop(lines);
    wake(woken);
}

fn wake(woken: Vec<Waker>) {
    woken.into_iter().for_each(Waker::wake);
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::pin::{Pin, pin};
    use std::task::Context;

    use super::*;

    fn stand(rank: Rank, at_once: usize) -> Stand {
        Stand { rank, at_once: Some(at_once), ..Stand::default() }
    }

    type Asks<'a> = Pin<Box<dyn Future<Output = Turn> + 'a>>;

    fn looks(asks: &mut Asks) -> Option<Turn> {
        match asks.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(turn) => Some(turn),
            Poll::Pending => None,
        }
    }

    /// Those who asked, in the order in which they were answered, each once.
    fn order(address: &str, first: Turn, asked: Vec<(&'static str, &Stand)>) -> Vec<&'static str> {
        let mut waiting: Vec<(&str, Asks)> = asked.into_iter().map(|(name, stand)| (name, Box::pin(stand.turn(address)) as Asks)).collect();
        waiting.iter_mut().for_each(|(_, asks)| assert!(looks(asks).is_none()));
        let (mut now, mut order) = (Some(first), Vec::new());
        while !waiting.is_empty() {
            drop(now.take());
            let came: Vec<usize> = (0..waiting.len()).filter(|at| looks(&mut waiting[*at].1).map(|turn| now = Some(turn)).is_some()).collect();
            assert_eq!(came.len(), 1, "one at a time");
            order.push(waiting.remove(came[0]).0);
        }
        order
    }

    #[test]
    fn the_person_goes_first_then_the_super_agent_and_the_items_take_turns() {
        let at = "http://127.0.0.1:4001/v1";
        let (person, lead, item) = (stand(Rank::Person, 1), stand(Rank::SuperAgent, 1), stand(Rank::Item, 1));
        let first = pollster::block_on(item.turn(at));
        let asked = vec![("one", &item), ("two", &item), ("lead", &lead), ("said", &person)];
        assert_eq!(order(at, first, asked), ["said", "lead", "one", "two"]);
    }

    #[test]
    fn one_more_has_room_where_fewer_are_answered_than_can_be_and_nobody_waits() {
        let (here, far) = ("http://127.0.0.1:4009/v1", "https://room.example/v1");
        let stand = Stand { rank: Rank::Item, ..Stand::default() };
        assert!(has_room(here, 0) && !has_room(here, 1) && has_room(far, 3) && !has_room(far, 4));
        assert!(is_one_server(here, "http://localhost:4009/other") && !is_one_server(here, far));
        let answered: Vec<Turn> = (0..4).map(|_| pollster::block_on(stand.turn(far))).collect();
        assert!(!has_room(far, 0), "others have all of it");
        drop(answered);
        assert!(has_room(far, 0));
        let first = pollster::block_on(stand.turn(here));
        assert!(!has_room(here, 0));
        drop(first);
    }

    #[test]
    fn one_that_was_passed_over_often_goes_next() {
        let at = "http://127.0.0.1:4002/v1";
        let (person, item) = (stand(Rank::Person, 1), stand(Rank::Item, 1));
        let first = pollster::block_on(person.turn(at));
        let mut asked = vec![("item", &item)];
        asked.extend((0..PASSED + 3).map(|_| ("said", &person)));
        assert_eq!(order(at, first, asked).iter().position(|name| *name == "item"), Some(PASSED));
    }

    #[test]
    fn a_server_answers_as_many_at_once_as_it_is_set_to_and_each_server_has_a_line_of_its_own() {
        let (at, two) = ("http://127.0.0.1:4003/v1", stand(Rank::Item, 2));
        let _first = pollster::block_on(two.turn(at));
        let second = pollster::block_on(two.turn("http://localhost:4003/other"));
        let mut third: Asks = Box::pin(two.turn(at));
        assert!(looks(&mut third).is_none(), "localhost is the same server");
        assert!(looks(&mut (Box::pin(two.turn("http://127.0.0.1:4004/v1")) as Asks)).is_some());
        drop(second);
        assert!(looks(&mut third).is_some());
        assert_eq!((at_once(at), at_once("https://models.example/v1")), (1, 4));
    }

    #[test]
    fn whoever_stops_waiting_leaves_the_line_and_the_place_it_was_just_given() {
        let (at, item) = ("http://127.0.0.1:4005/v1", stand(Rank::Item, 1));
        let first = pollster::block_on(item.turn(at));
        let mut gone: Asks = Box::pin(item.turn(at));
        let mut given: Asks = Box::pin(item.turn(at));
        let mut last: Asks = Box::pin(item.turn(at));
        assert!(looks(&mut gone).is_none() && looks(&mut given).is_none() && looks(&mut last).is_none());
        drop(gone);
        drop(first);
        // (It has its place now, and nobody looked yet.)
        assert!(looks(&mut last).is_none());
        drop(given);
        assert!(looks(&mut last).is_some());
        assert!(!lines().of.contains_key("here:4005"));
    }

    #[test]
    fn it_is_told_that_one_waits_and_that_one_has_its_place() {
        let told: Arc<Mutex<Vec<bool>>> = Arc::default();
        let tells = told.clone();
        let item = Stand { tells: Some(Arc::new(move |waits| tells.lock().unwrap().push(waits))), ..stand(Rank::Item, 1) };
        let at = "http://127.0.0.1:4006/v1";
        let first = pollster::block_on(item.turn(at));
        assert_eq!(*told.lock().unwrap(), [false], "it did not wait");
        let mut second = pin!(item.turn(at));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(second.as_mut().poll(&mut cx).is_pending() && second.as_mut().poll(&mut cx).is_pending());
        drop(first);
        assert!(second.as_mut().poll(&mut cx).is_ready());
        assert_eq!(*told.lock().unwrap(), [false, true, false]);
    }
}
