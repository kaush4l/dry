//! What happens in the app that anyone may want to know: one list, each
//! with its name, what it means and how much it matters. The app says each
//! from the one place that knows it (`crates/app/src/events.rs`); whoever
//! listens decides what to do. A pet's file names them (`## hooks`).
//!
//! Some go on until another comes: the agent thinks until it answers. Those
//! say which ones end them (`Event::ends`), so whoever shows one knows when
//! to stop.

/// How much an event matters: what lets one reaction take another's place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Weight {
    /// Company: nice to notice, missed without loss.
    Little,
    /// How the work goes.
    Some,
    /// The person wants to know this now: it waits for them, or it is over.
    Much,
}

/// The events: a line each, with its name in a file, what it means, how
/// much it matters, and the events that end it when it goes on.
macro_rules! events {
    ($($name:ident $word:literal $weight:ident [$($end:ident)*] $about:literal;)+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Event { $(#[doc = $about] $name),+ }

        impl Event {
            pub const ALL: &[Event] = &[$(Event::$name),+];

            /// As a file writes it: `item-done`.
            pub fn name(self) -> &'static str {
                match self { $(Event::$name => $word),+ }
            }

            /// What it means, in a sentence.
            pub fn about(self) -> &'static str {
                match self { $(Event::$name => $about),+ }
            }

            pub fn weight(self) -> Weight {
                match self { $(Event::$name => Weight::$weight),+ }
            }

            /// The events that end it; none for one that is over at once.
            pub fn ends(self) -> &'static [Event] {
                match self { $(Event::$name => &[$(Event::$end),*]),+ }
            }
        }
    };
}

events! {
    // The person.
    PointerNear "pointer-near" Little [PointerAway] "The pointer came near.";
    PointerAway "pointer-away" Little [] "The pointer, which was near, went away.";
    Pressed "pressed" Some [] "The person clicked on it.";
    Typing "typing" Little [TypingStopped] "The person began to type.";
    TypingStopped "typing-stopped" Little [] "No key was pressed for two seconds after typing.";
    Idle "idle" Little [Back] "No key and no pointer for a minute.";
    Back "back" Little [] "The person moved or typed again after being idle.";
    // What the app shows.
    PageChanged "page-changed" Little [] "Another page is shown.";
    ThemeChanged "theme-changed" Little [] "Another theme or variation is shown.";
    // The agent of the chat.
    Asked "asked" Some [] "The person asked the agent something.";
    Thinking "thinking" Some [Answered Error Stopped] "The model is asked, and its words are awaited.";
    UsingTool "using-tool" Some [] "The agent called a tool.";
    Waiting "waiting" Much [Replied Answered Error Stopped] "The agent asked the person, and goes no further until they reply.";
    Replied "replied" Some [] "The person replied to what the agent asked.";
    ItemDone "item-done" Some [] "An item of the agent's checklist is done.";
    PhaseDone "phase-done" Much [] "A phase of the agent's work is done.";
    Answered "answered" Much [] "The agent answered: the request ended well.";
    Error "error" Much [] "The request stopped with an error.";
    Stopped "stopped" Some [] "The person stopped the request.";
    // What runs: an instance of an engine, or a session's program.
    InstanceStarting "instance-starting" Some [InstanceRunning InstanceFailed InstanceEnded] "Something that runs was started.";
    InstanceRunning "instance-running" Some [] "It is up, or at work again.";
    InstanceWaiting "instance-waiting" Much [InstanceRunning InstanceFailed InstanceEnded] "One that runs waits for the person.";
    InstanceEnded "instance-ended" Some [] "One that ran is over.";
    InstanceFailed "instance-failed" Much [] "One that ran failed, or could not start.";
    // The time of day here.
    Morning "morning" Little [] "It is six in the morning.";
    Afternoon "afternoon" Little [] "It is noon.";
    Evening "evening" Little [] "It is six in the evening.";
    Night "night" Little [] "It is ten at night.";
}

impl Event {
    /// The event of this name, or what there is.
    pub fn named(name: &str) -> Result<Event, String> {
        let found = Event::ALL.iter().find(|event| event.name() == name).copied();
        found.ok_or_else(|| format!("`{name}`: not an event ({})", Event::ALL.iter().map(|event| event.name()).collect::<Vec<_>>().join(", ")))
    }

    /// The next time of day after `hour` (13.5 is half past one), and in how
    /// many hours it comes.
    pub fn next_time_of_day(hour: f64) -> (Event, f64) {
        const TIMES: [(f64, Event); 4] = [(6.0, Event::Morning), (12.0, Event::Afternoon), (18.0, Event::Evening), (22.0, Event::Night)];
        let (at, event) = TIMES.into_iter().find(|(at, _)| *at > hour).unwrap_or((30.0, Event::Morning));
        (event, at - hour)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_event_describes_itself_and_has_a_name_of_its_own() {
        for (at, event) in Event::ALL.iter().enumerate() {
            assert!(crate::ui::outline::is_name(event.name()) && event.about().ends_with('.'), "{event:?}");
            assert_eq!(Event::named(event.name()), Ok(*event));
            assert!(Event::ALL[..at].iter().all(|before| before.name() != event.name()), "{event:?}");
            // What ends one never goes on until the first again.
            assert!(!event.ends().contains(event));
        }
        assert!(Event::named("sneezing").unwrap_err().starts_with("`sneezing`: not an event (pointer-near, "));
    }

    #[test]
    fn the_next_time_of_day_is_the_first_one_still_to_come() {
        assert_eq!(Event::next_time_of_day(5.0), (Event::Morning, 1.0));
        assert_eq!(Event::next_time_of_day(18.0), (Event::Night, 4.0));
        assert_eq!(Event::next_time_of_day(23.0), (Event::Morning, 7.0));
    }
}
