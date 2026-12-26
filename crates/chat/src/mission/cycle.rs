//! cycle.rs: `cycles/mission.md`, the numbers of a mission and what the code says to those who work on it. What
//! happens when is code (`run.rs`). They are read anew each time, so a change counts for a mission that goes on.

use std::ops::RangeInclusive;
use std::sync::Arc;

use engine::cycle::{Cycle, KIND, cycle};
use engine::record::written::number;
use engine::{Kind, Record, Store};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Managing {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// The model calls after which an agent is asked how it stands, where its maker said nothing else; and the
    /// calls it then has for that.
    #[serde(deserialize_with = "number")]
    pub status_every: u32,
    #[serde(deserialize_with = "number")]
    pub status_within: u32,
    /// How many work at one moment. The others wait their turn.
    #[serde(deserialize_with = "number")]
    pub at_once: usize,
    /// How often a call gives the same before that is told as a circle.
    #[serde(deserialize_with = "number")]
    pub same: usize,
    /// The minutes in which nothing at all came from one who works, before it is asked anew.
    #[serde(deserialize_with = "number")]
    pub silent: u32,
    /// The room on the disk, in GB, under which nobody new is made.
    #[serde(deserialize_with = "number")]
    pub keep_free: u32,
    /// How often work whose proof fails goes back to who made it, before its maker is told.
    #[serde(deserialize_with = "number")]
    pub back: u32,
    /// Names of folders that are made anew where they are needed: no copy's go into another.
    pub left_out: String,
    /// Said to one who is to say how it stands.
    pub status: String,
    /// Said to the super agent where nobody works.
    pub nobody: String,
    /// Said to one whose proof fails.
    pub fails: String,
    /// Said to a lead that replies while steps are open.
    pub undone: String,
    /// Said to one that goes on after the app was ended in the middle.
    pub cut: String,
    /// Said to one that goes on after the mission was stopped in the middle, by the person or for this reason.
    pub halted: String,
    /// Said to a worker whose lines were changed by another meanwhile.
    pub both: String,
    /// Said to a maker once so many came back in vain, and to one that would make yet another.
    pub in_vain: String,
    /// Said to one that was silent.
    pub quiet: String,
    /// Where a worker is, and that it is alone there.
    pub apart: String,
    /// The text: what each who works for a mission is told of it.
    pub text: String,
}

/// As the store has it now.
pub fn managing(store: &Arc<dyn Store>) -> Managing {
    cycle(store.as_ref()).0
}

impl Record for Managing {
    const KIND: Kind = KIND;
    const DEFAULTS: &'static [(&'static str, &'static str)] = &[
        ("status-every", "15"),
        ("status-within", "5"),
        ("at-once", "3"),
        ("same", "3"),
        ("silent", "5"),
        ("keep-free", "8"),
        ("back", "2"),
        ("left-out", "node_modules, __pycache__, .venv, venv, target, .cache, .DS_Store"),
        ("status", "Say how it stands with status(…), beside your next call. Do not wait for an answer, and do not stop for it. Where your next step is your reply, make no call for it: the reply says how it stands."),
        ("nobody", "Nobody is at work. Begin what is next, or call mission.wait."),
        ("fails", "It is not so yet: {why}\\nMend it, and reply again."),
        ("undone", "Not made yet on your pad: {open}. Go on with these. If one cannot be made, reply with stuck: and why."),
        ("cut", "The app was ended in the middle of your work, and goes on now. A command that ran just then was cut off, and what it did is not known: look before you do it again. What you were at: {goal}"),
        ("halted", "The mission was stopped in the middle of your work ({why}), and goes on now because the person says so. A command that ran just then was ended: look before you do it again. What you were at: {goal}"),
        ("both", "While you worked, another changed the same lines: {files}. Both ways stand in your copy now, between <<<<<<< the folder and >>>>>>> your copy. Open each, make one text that does both, take those marks out, look whether it holds, and reply again."),
        ("in-vain", "{count} of yours have come back, and nothing more is shown than before. Make no other for the same: find out what stands in the way, make it yourself in another way, or ask the person."),
        ("quiet", "Nothing came from you for {minutes} minutes, so your last call was ended. Say how it stands with status(…), then go on."),
        ("apart", "You work in a copy of the folder, alone in it: what you change there is taken into the folder when your reply comes and its proof holds."),
        ("text", "From {lead}, who made you: {goal}\n\nIt is made when: {when}\nThe folder is where files.* and terminal.* are already; name files by their path in it.\nThe mission, in the person's words: {mission}"),
    ];
}

impl Cycle for Managing {
    const NAME: &'static str = "mission";
    const NUMBERS: &'static [(&'static str, RangeInclusive<u32>)] = &[("status-every", 5..=1000), ("status-within", 1..=100), ("at-once", 1..=12), ("same", 2..=20), ("silent", 1..=600), ("keep-free", 0..=500), ("back", 0..=20)];
    const HOLES: &'static [(&'static str, &'static [&'static str])] = &[("fails", &["{why}"]), ("undone", &["{open}"]), ("cut", &["{goal}"]), ("halted", &["{why}", "{goal}"]), ("both", &["{files}"]), ("in-vain", &["{count}"]), ("text", &["{goal}", "{when}"])];
}
