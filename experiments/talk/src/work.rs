//! work.rs: how a request stands, in facts the engine gives as it goes. The status line is made from
//! them by code; the speaker is given them and nothing more.

use engine::Called;

use crate::inbox::short;

/// The names of docs/agent-gaps.md 3.1.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Doing {
    #[default]
    Waiting,
    /// The model writes its next answer.
    Thinking,
    Working {
        tool: String,
    },
    Replied,
    Stopped,
    Failed {
        why: String,
    },
}

/// How many of the last actions the speaker is told in full; of older ones only the beginning, which
/// still says that one failed.
const WHOLE: usize = 4;
const OLDER: usize = 150;

#[derive(Debug, Clone, Default)]
pub struct Work {
    pub quest: String,
    pub doing: Doing,
    /// When it began, and when `doing` last changed: milliseconds.
    pub began: i64,
    pub since: i64,
    /// How many times the model was asked.
    pub steps: usize,
    /// What the model said it does in this step: its words before the keys, else its `think`.
    pub intention: String,
    /// Each call made, with how its result begins, the oldest first.
    pub done: Vec<String>,
    /// What # Context says of the plan: the phase, its checklist. Empty without phases.
    pub plan: String,
}

/// Some models say to the person what they are about to do, before the keys they were asked for:
/// `Summing up the anchor first.` The engine lets it go; it is a status that costs nothing more.
pub fn before_the_keys(answer: &str) -> Option<String> {
    let said = answer.split("think [").next()?.split("<|").next()?.trim();
    let is_said = said.len() < answer.trim().len() && !said.is_empty() && !said.contains("act [");
    is_said.then(|| said.split_whitespace().collect::<Vec<_>>().join(" "))
}

impl Work {
    pub fn is_running(&self) -> bool {
        matches!(self.doing, Doing::Thinking | Doing::Working { .. })
    }

    pub fn did(&mut self, called: &str) {
        self.done.push(match Called::read(called) {
            Some(called) => format!("{}({}) → {}", called.name, short(&called.input, 60), short(&called.result.split_whitespace().collect::<Vec<_>>().join(" "), 160)),
            None => short(called, 160),
        });
        self.doing = Doing::Thinking;
    }

    /// One line for the person, made without a model.
    pub fn line(&self, now: i64) -> String {
        let doing = match &self.doing {
            Doing::Waiting => return "Waiting for you.".into(),
            Doing::Replied => return format!("Done, after {} steps.", self.steps),
            Doing::Stopped => return "You stopped it.".into(),
            Doing::Failed { why } => return format!("It failed: {why}"),
            Doing::Thinking if self.intention.is_empty() => "Thinking".to_string(),
            Doing::Thinking => self.intention.trim_end_matches('.').to_string(),
            Doing::Working { tool } => format!("Running {tool}"),
        };
        format!("{doing}. Step {}, {} s.", self.steps, (now - self.began) / 1000)
    }

    /// All the speaker is told of the work.
    pub fn facts(&self, now: i64, unread: &[String]) -> String {
        let mut lines = vec![format!("The task: {}", self.quest), format!("Now: {}", self.line(now))];
        if !self.plan.is_empty() {
            lines.push(format!("The plan:\n{}", self.plan));
        }
        if self.done.is_empty() {
            lines.push("Done so far: nothing yet.".into());
        } else {
            // No count and no numbers: a speaker took "3 actions" for three notes done.
            lines.push("Its actions so far, the oldest first:".into());
        }
        let older = self.done.len().saturating_sub(WHOLE);
        for (n, did) in self.done.iter().enumerate() {
            let told = if n < older { short(did, OLDER) } else { did.clone() };
            lines.push(format!("- {told}"));
        }
        for words in unread {
            lines.push(format!("Passed on, not read by the worker yet: {words}"));
        }
        lines.join("\n")
    }
}
