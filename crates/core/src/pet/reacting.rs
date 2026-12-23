//! What a pet shows of what it was told, now. Two things at once:
//!
//! ```text
//!   told ──► its hook ──┬─ held: until something ends it ──► holds ──┐
//!                       └─ once, or for so long ──► the moment ──────┤
//!                                                                    ▼
//!                        the moment while there is one, else the hold that matters most
//! ```
//!
//! So a cat that looks up while the agent thinks hops when an item is done,
//! and looks up again.
//!
//! Nothing flickers: what is shown stays `LEAST` seconds before another
//! takes its place. What matters more comes in then; what matters as much
//! waits for the moment to end; what matters less is let go of. One waits at
//! a time, and not for long (`STALE`): a late hop is a wrong one.
//!
//! Pure: every time is in seconds, as it is given.

use super::hooks::{Hook, Hooks, LONGEST, Stays};
use crate::{Event, Weight};

/// The least time one reaction shows.
const LEAST: f64 = 0.7;
/// One that waited longer than this is dropped.
const STALE: f64 = 3.0;

/// One of the hooks (its place), from when until when.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Playing {
    hook: usize,
    since: f64,
    ends: f64,
}

/// What a pet does now, and why.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Showing<T> {
    pub does: T,
    pub event: Event,
    pub since: f64,
    /// Held until something ends it, not done once.
    pub held: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reacting<T> {
    hooks: Hooks<T>,
    holds: Vec<Playing>,
    moment: Option<Playing>,
    /// The one that waits, and when it was told.
    next: Option<(usize, f64)>,
    /// When what is shown began to show.
    shown: f64,
}

impl<T: Copy + PartialEq> Reacting<T> {
    pub fn new(hooks: Hooks<T>) -> Reacting<T> {
        Reacting { hooks, holds: Vec::new(), moment: None, next: None, shown: f64::MIN }
    }

    /// Told `event` at `t`. `lasts` is how long a thing takes, done once.
    pub fn hear(&mut self, event: Event, t: f64, lasts: impl Fn(T) -> f64) {
        self.advance(t, &lasts);
        let before = self.showing().map(|showing| showing.event);
        let hooks = &self.hooks.0;
        self.holds.retain(|held| !matches!(&hooks[held.hook].stays, Stays::Until(ends) if ends.contains(&event)));
        if let Some(at) = self.hooks.0.iter().position(|hook| hook.event == event) {
            match self.hooks.0[at].stays {
                Stays::Until(_) => {
                    // Told again, it goes on as it was, for longer.
                    let since = self.holds.iter().find(|held| held.hook == at).map_or(t, |held| held.since);
                    self.holds.retain(|held| held.hook != at);
                    self.holds.push(Playing { hook: at, since, ends: t + LONGEST });
                }
                Stays::Once | Stays::For(_) => self.wait(at, t),
            }
        }
        self.advance(t, &lasts);
        if self.showing().map(|showing| showing.event) != before {
            self.shown = t;
        }
    }

    /// `at` waits for its turn, unless one that matters more plays or waits.
    fn wait(&mut self, at: usize, t: f64) {
        let weight = |hook: usize| self.weight(hook);
        let shown = self.holds.iter().map(|held| held.hook).max_by_key(|hook| weight(*hook));
        let others = [shown, self.moment.map(|playing| playing.hook), self.next.map(|(hook, _)| hook)];
        if others.into_iter().flatten().all(|other| weight(at) >= weight(other)) {
            self.next = Some((at, t));
        }
    }

    fn weight(&self, hook: usize) -> Weight {
        self.hooks.0[hook].event.weight()
    }

    /// When the one that waits has its turn.
    fn turn(&self) -> Option<f64> {
        let (at, _) = self.next?;
        let seen = self.shown + LEAST;
        Some(match self.moment {
            Some(playing) if self.weight(at) > self.weight(playing.hook) => seen,
            Some(playing) => playing.ends,
            None if self.holds.is_empty() => f64::MIN,
            None => seen,
        })
    }

    /// Go on to `t`: what is over ends, and what waits has its turn.
    pub fn advance(&mut self, t: f64, lasts: impl Fn(T) -> f64) {
        while let Some(at) = self.due().filter(|due| *due <= t) {
            self.holds.retain(|held| held.ends > at);
            let turn = self.turn().is_some_and(|turn| turn <= at);
            if self.moment.is_some_and(|playing| playing.ends <= at) {
                self.moment = None;
                self.shown = at;
            }
            if let Some((hook, told)) = self.next.filter(|_| turn) {
                self.next = None;
                // Its turn may have come before it was told.
                let since = at.max(told);
                if since - told <= STALE {
                    let long = match self.hooks.0[hook].stays {
                        Stays::For(seconds) => seconds,
                        _ => lasts(self.hooks.0[hook].does),
                    };
                    self.moment = Some(Playing { hook, since, ends: since + long.max(LEAST) });
                    self.shown = since;
                }
            }
        }
    }

    /// When what is shown next changes by itself; `None`, not until it is
    /// told something.
    pub fn due(&self) -> Option<f64> {
        let times = self.holds.iter().map(|held| held.ends).chain(self.moment.map(|playing| playing.ends)).chain(self.turn());
        times.min_by(f64::total_cmp)
    }

    /// What it does now, when it reacts to anything.
    pub fn showing(&self) -> Option<Showing<T>> {
        // (`max_by_key` gives the last of those that matter as much: the
        // newest hold.)
        let held = || self.holds.iter().max_by_key(|held| self.weight(held.hook));
        let playing = self.moment.as_ref().or_else(held)?;
        let Hook { event, does, .. } = &self.hooks.0[playing.hook];
        Some(Showing { does: *does, event: *event, since: playing.since, held: self.moment.is_none() })
    }
}

#[cfg(test)]
mod tests {
    use super::super::hooks;
    use super::*;

    /// Told each event at its time, what shows at `t`.
    fn told(lines: &[(Event, &str)]) -> Reacting<char> {
        let mut own = Hooks::default();
        for (event, line) in lines {
            own.set(*event, hooks::read(*event, line, |name| Ok(name.chars().next().unwrap_or('?'))).unwrap());
        }
        Reacting::new(own)
    }
    fn second(_: char) -> f64 {
        1.0
    }
    fn shows(pet: &mut Reacting<char>, t: f64) -> Option<char> {
        pet.advance(t, second);
        pet.showing().map(|showing| showing.does)
    }

    #[test]
    fn a_moment_plays_over_a_hold_which_then_goes_on() {
        let mut pet = told(&[(Event::Thinking, "up"), (Event::ItemDone, "hop")]);
        pet.hear(Event::Thinking, 0.0, second);
        assert_eq!((shows(&mut pet, 5.0), pet.due()), (Some('u'), Some(LONGEST)), "held, with nothing to wake for");
        pet.hear(Event::ItemDone, 5.0, second);
        assert_eq!((shows(&mut pet, 5.5), shows(&mut pet, 6.0)), (Some('h'), Some('u')));
        pet.hear(Event::Answered, 7.0, second);
        assert_eq!((shows(&mut pet, 7.0), pet.due()), (None, None), "over, and it asks for nothing");
    }

    #[test]
    fn what_matters_more_comes_in_and_what_matters_less_is_let_go_of() {
        let mut pet = told(&[(Event::ItemDone, "hop for 5s"), (Event::Error, "ears"), (Event::PageChanged, "look")]);
        pet.hear(Event::ItemDone, 0.0, second);
        pet.hear(Event::PageChanged, 0.1, second);
        pet.hear(Event::Error, 0.2, second);
        assert_eq!(shows(&mut pet, 0.6), Some('h'), "not before the first was seen");
        assert_eq!(shows(&mut pet, 0.75), Some('e'));
        pet.hear(Event::ItemDone, 1.0, second);
        assert_eq!(shows(&mut pet, 1.0), Some('e'), "less: it does not come in");
        assert_eq!(shows(&mut pet, 1.8), None, "nor after");
    }

    #[test]
    fn many_at_once_are_one_and_one_more() {
        let mut pet = told(&[(Event::ItemDone, "hop")]);
        (0..5).for_each(|_| pet.hear(Event::ItemDone, 0.0, second));
        assert_eq!([0.5, 1.5, 2.5].map(|t| shows(&mut pet, t)), [Some('h'), Some('h'), None]);
        // One that waited too long is dropped.
        let mut pet = told(&[(Event::ItemDone, "hop for 9s"), (Event::Asked, "tilt")]);
        pet.hear(Event::ItemDone, 0.0, second);
        pet.hear(Event::Asked, 1.0, second);
        assert_eq!(shows(&mut pet, 9.5), None);
    }

    #[test]
    fn a_short_think_does_not_flicker() {
        let mut pet = told(&[(Event::Thinking, "up"), (Event::UsingTool, "knead")]);
        pet.hear(Event::Thinking, 0.0, second);
        pet.hear(Event::UsingTool, 0.1, second);
        assert_eq!([0.2, 0.8, 2.0].map(|t| shows(&mut pet, t)), [Some('u'), Some('k'), Some('u')]);
    }

    #[test]
    fn a_hold_nobody_ends_ends_by_itself() {
        let mut pet = told(&[(Event::Waiting, "wave")]);
        pet.hear(Event::Waiting, 0.0, second);
        assert_eq!((shows(&mut pet, LONGEST - 1.0), shows(&mut pet, LONGEST)), (Some('w'), None));
    }

    #[test]
    fn of_two_holds_the_one_that_matters_more_shows() {
        let mut pet = told(&[(Event::InstanceWaiting, "wave"), (Event::Thinking, "up")]);
        pet.hear(Event::InstanceWaiting, 0.0, second);
        pet.hear(Event::Thinking, 1.0, second);
        assert_eq!(shows(&mut pet, 2.0), Some('w'));
        pet.hear(Event::InstanceRunning, 3.0, second);
        assert_eq!(shows(&mut pet, 3.0), Some('u'));
    }
}
