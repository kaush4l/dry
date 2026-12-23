//! speaker.rs: a light request that keeps the talk going while the worker works. It sees what was
//! said and how the work stands, never the worker's prompt. It has no tools and no loop: one short
//! answer, whose first word says what to do with what the person said.
//!
//! ```text
//! answer: three of eight are done.          no action waits for the person's words any more
//! pass: I'll tell it to skip delta.txt.     they stay there, as they were said
//! stop: Stopping now.                       the work is stopped
//! ```
//!
//! What cannot be read counts as pass: nothing the person says is lost to a bad answer.

use engine::Error;
use engine::inference::Asked;

/// A model whose words are heard as they come.
pub trait Speaks {
    fn speak<'a>(&'a self, prompt: &'a str, each: &'a mut dyn FnMut(&str)) -> Asked<'a, Result<String, Error>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Answer,
    Pass,
    Stop,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    pub act: Act,
    pub words: String,
}

const RULES: &str = "\
Write one line: the word answer, pass or stop, a colon, and what you say to them in at most 25 words.\n\
- answer: you can tell from The work, or nothing has to be done. Say only what is written there.\n\
- pass: they want something changed, added or left out, or ask what The work does not say. The worker gets their words. Say in short that you tell the worker; it is not done yet.\n\
- stop: they plainly want all of the work ended now.\n\
For example:\n\
answer: Two of the five pages are translated; the third is being read.\n\
pass: I'll tell the worker to leave out the last page.\n\
stop: Stopping the work now.\n\
";

pub fn prompt(facts: &str, said: &[String], words: &str) -> String {
    let said = if said.is_empty() { "(nothing yet)".to_string() } else { said.join("\n") };
    format!(
        "You speak with a person while a worker does a task for them. You cannot do or change anything yourself.\n\
         \n# The work\n{facts}\n\
         \n# Said so far\n{said}\n\
         \n# The person says now\n{words}\n\
         \n# Your answer\n{RULES}"
    )
}

/// `pass: I'll tell it.` → Pass, `I'll tell it.` None while its first word is not complete.
pub fn read(line: &str) -> Option<Heard> {
    let (first, rest) = line.trim_start().split_once(':')?;
    let act = match first.trim().to_lowercase().as_str() {
        "answer" => Act::Answer,
        "pass" => Act::Pass,
        "stop" => Act::Stop,
        _ => return None,
    };
    Some(Heard { act, words: rest.trim().to_string() })
}

/// The whole answer, read; passed on when it cannot be.
pub fn read_whole(answer: &str) -> Heard {
    let line = answer.lines().find(|line| !line.trim().is_empty()).unwrap_or_default();
    read(line).unwrap_or_else(|| Heard { act: Act::Pass, words: "I pass that on.".into() })
}
