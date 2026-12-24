//! how.rs: the words a record has for how a turn ended, and for what was done about a sign. The code writes them and
//! a page reads them, so both have them from here: a page says them in the app's language, and never guesses.

/// How a turn ended, or what was done about a sign.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    HandedIn,
    Right,
    Wrong,
    CannotBeTried,
    Stopped,
    Closed,
    BrokeOff,
    Decided,
    Said,
    Told,
    Split,
    NewMember,
    Again,
    GivenUp,
    Asked,
    TakenBack,
    /// Another role goes on, or another model: these two begin with its name.
    Role,
    Model,
}

/// Those that end in a colon have more after it.
const EVERY: [(How, &str); 16] = [
    (How::HandedIn, "handed in"),
    (How::Right, "said it is right"),
    (How::Wrong, "said it is wrong"),
    (How::CannotBeTried, "said it cannot be tried"),
    (How::Stopped, "stopped by the person"),
    (How::Closed, "the app was closed"),
    (How::BrokeOff, "let go of, as the work on the quest broke off"),
    (How::Decided, "it decided"),
    (How::Said, "it said: "),
    (How::Told, "it was told: "),
    (How::Split, "the item was split: "),
    (How::NewMember, "someone new goes on with it, told only what there is so far"),
    (How::Again, "it was asked again a little later"),
    (How::GivenUp, "the item was given up: "),
    (How::Asked, "the person is asked: "),
    (How::TakenBack, "the person took it back meanwhile"),
];
const MODEL: &str = "the model ";
const GOES_ON: &str = " goes on with it: ";

impl How {
    /// As the record has it; `more` is only for those that have more.
    pub fn with(self, more: &str) -> String {
        let words = EVERY.iter().find(|(how, _)| *how == self).map_or("", |(_, words)| words);
        if words.ends_with(": ") { format!("{words}{more}") } else { words.to_string() }
    }

    /// The same for one that goes on with it: by its name, and why.
    pub fn goes_on(self, who: &str, why: &str) -> String {
        format!("{}{who}{GOES_ON}{why}", if self == How::Model { MODEL } else { "" })
    }

    /// What a record says, with what is after it, or who goes on. None: they are nobody's words but a machine's, such as
    /// why a model gave no answer.
    pub fn read(words: &str) -> Option<(How, &str)> {
        let known = |(how, known): &(How, &'static str)| {
            let rest = words.strip_prefix(known)?;
            (known.ends_with(": ") || rest.is_empty()).then_some((*how, rest))
        };
        let goes_on = || {
            let (who, _) = words.split_once(GOES_ON)?;
            Some(who.strip_prefix(MODEL).map_or((How::Role, who), |model| (How::Model, model)))
        };
        EVERY.iter().find_map(known).or_else(goes_on)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_is_read_as_the_same() {
        for (how, words) in EVERY {
            let more = if words.ends_with(": ") { "look: again" } else { "" };
            assert_eq!(How::read(&how.with("look: again")), Some((how, more)));
        }
        assert_eq!(How::read(&How::Role.goes_on("designer", "it draws")), Some((How::Role, "designer")));
        assert_eq!(How::read(&How::Model.goes_on("big", "it knows more")), Some((How::Model, "big")));
        assert_eq!(How::read("connection refused"), None);
        assert_eq!(How::read("handed in late"), None);
    }
}
