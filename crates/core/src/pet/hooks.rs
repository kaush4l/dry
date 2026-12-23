//! A pet's hooks: what it does when something happens in the app, as its
//! file says (`## hooks`):
//!
//! ```markdown
//! ## hooks
//! - take: playful
//! - thinking: look-up, until answered
//! - item-done: hop
//! - error: ears-down for 4s
//! - typing: nothing
//! ```
//!
//! `take` begins with a standard template; a line of the pet's own takes the
//! place of the template's for the same event, and `nothing` takes it away.
//! With neither `for` nor `until`, one that goes on (`Event::ends`) is held
//! as long as it does, and one that is over at once is done once.
//!
//! `T` is what the kind of pet can do: a cat's acts, a scene's.

use crate::Event;

/// The longest a pose is held, in seconds: a request nobody ends must not
/// keep a pet looking up for ever.
pub const LONGEST: f64 = 600.0;

/// How the app may tell a pet of things: the person's own setting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reactions {
    #[default]
    All,
    Few,
    None,
}

impl Reactions {
    /// Each with its name, and what it means.
    pub const ALL: [(&str, Reactions, &str); 3] = [
        ("all", Reactions::All, "to everything its file has a hook for"),
        ("few", Reactions::Few, "only to what matters: the agent waits, answered or failed"),
        ("none", Reactions::None, "to nothing; it lives by itself"),
    ];

    /// The one of this name, or what there is.
    pub fn named(name: &str) -> Result<Reactions, String> {
        let found = Reactions::ALL.iter().find(|(word, ..)| *word == name).map(|(_, one, _)| *one);
        found.ok_or_else(|| format!("{name}: not a way for a pet to react ({})", Reactions::ALL.map(|(word, ..)| word).join(", ")))
    }

    pub fn name(self) -> &'static str {
        Reactions::ALL.iter().find(|(_, one, _)| *one == self).map_or("all", |(word, ..)| word)
    }

    /// Whether a pet is told of `event`.
    pub fn hears(self, event: Event) -> bool {
        match self {
            Reactions::All => true,
            Reactions::Few => event.weight() == crate::Weight::Much,
            Reactions::None => false,
        }
    }
}

/// How long it does it.
#[derive(Clone, Debug, PartialEq)]
pub enum Stays {
    /// As long as the thing itself takes.
    Once,
    /// This many seconds.
    For(f64),
    /// Until one of these comes.
    Until(Vec<Event>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hook<T> {
    pub event: Event,
    pub does: T,
    pub stays: Stays,
}

/// A pet's hooks, one for an event at most.
#[derive(Clone, Debug, PartialEq)]
pub struct Hooks<T>(pub Vec<Hook<T>>);

// (Written out: `derive` would ask that `T` has a default too.)
impl<T> Default for Hooks<T> {
    fn default() -> Hooks<T> {
        Hooks(Vec::new())
    }
}

impl<T> Hooks<T> {
    pub fn of(&self, event: Event) -> Option<&Hook<T>> {
        self.0.iter().find(|hook| hook.event == event)
    }

    /// Whether `event` has a hook, or ends what another holds.
    pub fn heeds(&self, event: Event) -> bool {
        self.0.iter().any(|hook| hook.event == event || matches!(&hook.stays, Stays::Until(ends) if ends.contains(&event)))
    }

    /// `hook` for `event`, in place of the one there was; none takes it away.
    pub fn set(&mut self, event: Event, hook: Option<Hook<T>>) {
        self.0.retain(|one| one.event != event);
        self.0.extend(hook);
    }
}

/// Read what a line says after its event: `look-up, until answered`. `does`
/// reads the pose. `None` for `nothing`.
pub fn read<T>(event: Event, value: &str, does: impl Fn(&str) -> Result<T, String>) -> Result<Option<Hook<T>>, String> {
    if value == "nothing" {
        return Ok(None);
    }
    let (rest, until) = match value.split_once(", until ") {
        Some((rest, until)) => (rest, Some(until)),
        None => (value, None),
    };
    let (name, seconds) = match rest.split_once(" for ") {
        Some((name, seconds)) => (name, Some(seconds)),
        None => (rest, None),
    };
    let does = does(name.trim())?;
    let stays = match (seconds, until) {
        (Some(_), Some(_)) => return Err(format!("`{value}`: `for` or `until`, not both")),
        (Some(seconds), None) => Stays::For(length(seconds)?),
        (None, Some(until)) => {
            // What ends the event ends the pose as well: no pet looks up
            // for an answer after the request failed.
            let mut ends = event.ends().to_vec();
            for name in until.split(" or ") {
                ends.push(Event::named(name.trim())?);
            }
            if ends.contains(&event) {
                return Err(format!("`{value}`: `{}` cannot end itself", event.name()));
            }
            Stays::Until(ends)
        }
        (None, None) if event.ends().is_empty() => Stays::Once,
        (None, None) => Stays::Until(event.ends().to_vec()),
    };
    Ok(Some(Hook { event, does, stays }))
}

/// `4s`, from half a second to a minute.
fn length(words: &str) -> Result<f64, String> {
    let number = words.trim().strip_suffix('s').and_then(|number| number.parse::<f64>().ok());
    number.filter(|number| (0.5..=60.0).contains(number)).ok_or_else(|| format!("`for {words}`: seconds, from 0.5s to 60s"))
}

/// A standard set of hooks a pet may begin with: its name, what it is like,
/// and its lines for a pet with a body and for a scene.
pub struct Template {
    pub name: &'static str,
    pub about: &'static str,
    pub body: &'static [(&'static str, &'static str)],
    pub scene: &'static [(&'static str, &'static str)],
}

pub const TEMPLATES: [Template; 3] = [
    Template {
        name: "calm",
        about: "notices only what the person would want to know",
        body: &[("thinking", "look-up"), ("waiting", "look-at-you"), ("answered", "purr"), ("error", "ears-down for 4s"), ("instance-waiting", "look-at-you for 4s"), ("instance-failed", "ears-down for 4s")],
        scene: &[("waiting", "stop"), ("error", "stop for 4s"), ("instance-failed", "stop for 4s")],
    },
    Template {
        name: "playful",
        about: "takes part in everything, and is glad of every step",
        body: &[
            ("asked", "tilt"),
            ("thinking", "look-up"),
            ("using-tool", "knead"),
            ("item-done", "hop"),
            ("phase-done", "hop"),
            ("waiting", "wave"),
            ("replied", "tilt"),
            ("answered", "purr"),
            ("error", "ears-down for 4s"),
            ("back", "stretch"),
            ("theme-changed", "look"),
            ("instance-running", "hop"),
            ("instance-waiting", "wave for 6s"),
            ("instance-failed", "ears-down for 4s"),
            ("night", "yawn"),
        ],
        scene: &[("thinking", "fast"), ("waiting", "stop"), ("error", "stop for 4s"), ("instance-failed", "stop for 4s"), ("page-changed", "fast for 1s")],
    },
    Template {
        name: "observer",
        about: "watches what goes on, and never makes a fuss",
        body: &[
            ("typing", "look-at-you"),
            ("page-changed", "look"),
            ("asked", "tilt"),
            ("thinking", "look-up"),
            ("waiting", "look-at-you"),
            ("answered", "look-at-you for 3s"),
            ("error", "tilt for 4s"),
            ("instance-starting", "look for 2s"),
            ("instance-waiting", "look-at-you for 6s"),
        ],
        scene: &[("thinking", "slow"), ("waiting", "stop"), ("error", "stop for 4s")],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    fn word(name: &str) -> Result<String, String> {
        if name.contains(' ') { Err(format!("`{name}`: not one")) } else { Ok(name.to_string()) }
    }

    #[test]
    fn a_line_says_what_and_how_long() {
        let stays = |event: Event, value: &str| read(event, value, word).unwrap().map(|hook| (hook.does, hook.stays));
        assert_eq!(stays(Event::ItemDone, "hop"), Some(("hop".to_string(), Stays::Once)));
        assert_eq!(stays(Event::Error, "ears-down for 4s"), Some(("ears-down".to_string(), Stays::For(4.0))));
        // One that goes on is held as long as it does, and `until` adds an end.
        assert_eq!(stays(Event::Typing, "look"), Some(("look".to_string(), Stays::Until(vec![Event::TypingStopped]))));
        assert_eq!(stays(Event::Typing, "look, until asked or idle"), Some(("look".to_string(), Stays::Until(vec![Event::TypingStopped, Event::Asked, Event::Idle]))));
        assert_eq!(stays(Event::Typing, "nothing"), None);
    }

    #[test]
    fn a_line_with_a_mistake_says_which() {
        let wrong = |value: &str| read(Event::Thinking, value, word).unwrap_err();
        assert_eq!(wrong("hop for ever"), "`for ever`: seconds, from 0.5s to 60s");
        assert_eq!(wrong("hop for 2s, until asked"), "`hop for 2s, until asked`: `for` or `until`, not both");
        assert!(wrong("hop, until dinner").starts_with("`dinner`: not an event (pointer-near, "));
        assert_eq!(wrong("hop, until thinking"), "`hop, until thinking`: `thinking` cannot end itself");
    }

    #[test]
    fn few_hears_only_what_matters_and_none_nothing() {
        let heard = |reactions: Reactions| Event::ALL.iter().filter(|event| reactions.hears(**event)).count();
        assert_eq!((heard(Reactions::All), heard(Reactions::None)), (Event::ALL.len(), 0));
        assert!(Reactions::Few.hears(Event::Waiting) && !Reactions::Few.hears(Event::Typing));
        assert_eq!(Reactions::named("some").unwrap_err(), "some: not a way for a pet to react (all, few, none)");
    }
}
