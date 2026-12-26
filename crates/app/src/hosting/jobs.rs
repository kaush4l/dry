//! The jobs: the slow steps of the instances, done for the host. Each time
//! the host looks, `keep_going` asks `instances::jobs` what to start and
//! stop, and starts each new job on a thread of its own with the `Worker`.
//! When one ends, its thread sends what came back to the host's thread as a
//! word, and `came_back` gives it to `instances::heard`, which writes the
//! run. There is no timer: a step that ends is what makes the next start.
//!
//! ```text
//!   the host looks ──► keep_going ──► jobs(wholes, busy)
//!                                       ├─ stop:  set that job's stop flag; its command is killed, or
//!                                       │         its model call is cut off
//!                                       │         (a stopped instance's MCP servers are ended too)
//!                                       └─ start: a thread: worker.work(job)
//!                                                      │
//!   the host looks ◄── came_back ◄── Word::CameBack ◄──┘
//! ```
//!
//! A thread, not a task of some executor: a model may think for minutes,
//! and a program with no window has no executor to lend one.
//!
//! A browser page does the same in `web/running.rs`, step for step:
//!
//! | step                    | a host on a computer (here)                    | browser page (`web/running.rs`) |
//! |-------------------------|------------------------------------------------|---------------------|
//! | at the start            | the host takes the state's lock, reopens the runs | `begin`: reopen the runs |
//! | the state was read      | `keep_going`: `jobs(wholes, busy)`             | `keep_going`: `jobs(wholes, busy)`, the same |
//! | do one job              | `Worker::work` on a thread of its own (it blocks) | `InPage::work`, awaited on the page's own thread (`fetch` does not block) |
//! | it came back            | `came_back`: `heard`, not busy; the host looks again and tells its subscribers | `came_back`: `heard`, not busy, save the store (a page's store is in memory until saved), `reload` |
//! | it all ends             | stop every job still running, and start none   | nothing: a page that closes closes its connections |

use std::sync::Arc;
use std::sync::mpsc::Sender;

use dry_agent::Stop;
use dry_core::engine::{Heard, Want};

use super::thread::Word;
use crate::instances::worker::Worker;
use crate::instances::{Outcome, Whole, growing, heard, jobs, serving};
use crate::store::Store;

/// One job being done: for which instance, what its run wanted when it
/// began, and the flag that stops it.
#[derive(Clone, Debug)]
pub struct Busy {
    pub id: String,
    pub waits_for: Want,
    pub stop: Stop,
}

/// The jobs being done, and who does them.
pub struct Jobs {
    worker: Arc<dyn Worker>,
    busy: Vec<Busy>,
    /// The instances whose result could not be kept, and why: not given a
    /// job again until the person acts on them or the host starts again,
    /// so a store that cannot be written never has the model asked again
    /// and again.
    not_kept: Vec<(String, String)>,
}

impl Jobs {
    pub fn new(worker: Arc<dyn Worker>) -> Jobs {
        Jobs { worker, busy: Vec::new(), not_kept: Vec::new() }
    }

    /// Start and stop jobs, as `jobs` decides from the instances just read.
    /// Each job started sends what came of it on `words`, once.
    pub fn keep_going(&mut self, wholes: &[Whole], words: &Sender<Word>) {
        // An instance the person stopped keeps no MCP server running. One
        // it needs later is started again then (`instances/serving.rs`).
        serving::stop_those_stopped(wholes);
        serving::end_those_done(wholes);
        serving::tell(wholes);
        let to_do = jobs(wholes, &passed_by(&self.busy, &self.not_kept));
        // A job whose run now wants something else is stopped: its command is
        // killed, or its model call is cut off and the connection closed. The
        // job stays busy until it comes back, in a moment, so one instance never
        // has two jobs at once.
        for busy in self.busy.iter().filter(|busy| to_do.stop.contains(&busy.id)) {
            busy.stop.stop();
        }
        for job in to_do.start {
            let stop = Stop::new();
            let busy = Busy { id: job.id.clone(), waits_for: job.waits_for.clone(), stop: stop.clone() };
            self.busy.push(busy.clone());
            let (worker, back, sent) = (Arc::clone(&self.worker), words.clone(), busy.clone());
            // (`move`: the thread takes the worker, the job, the flag and
            // its end of the channel with it. A send fails only when the
            // host has stopped: then nobody waits for what came.)
            let thread = std::thread::Builder::new().name(format!("job {}", busy.id)).spawn(move || {
                let came = worker.work(&job, &stop);
                let _ = back.send(Word::CameBack(sent, came));
            });
            // No thread: that comes back too, as a sentence, so the
            // instance is kept failed with it and waits for the person.
            if let Err(problem) = thread {
                let _ = words.send(Word::CameBack(busy, Err(format!("No thread could be started for this step: {problem}."))));
            }
        }
    }

    /// A job came back: the run hears it (or drops it, when it no longer
    /// waits for it), and the job is no longer busy. `store` is the state's,
    /// or why it could not be opened. A result that could not be kept is
    /// given back as a sentence to say, and its instance gets no new job
    /// until the person acts on it.
    pub fn came_back(&mut self, store: Result<&dyn Store, String>, busy: &Busy, came: Result<Heard, String>) -> Option<String> {
        // Whole, cut off or failed: the answer grows no more.
        growing::forget(&busy.id);
        let taken = if cut_off(busy, &came) { Ok(Outcome::Dropped) } else { store.and_then(|store| heard(store, &busy.id, &busy.waits_for, came)) };
        self.busy.retain(|one| one.id != busy.id);
        let problem = taken.err()?;
        let why = format!("{}: what came back was not kept: {problem}", busy.id);
        self.not_kept.push((busy.id.clone(), why.clone()));
        Some(why)
    }

    /// The host stops: a job came back, and nothing is made of it but that
    /// its answer grows no more. The next start asks the model again, and
    /// closes a command that was cut off.
    pub fn came_back_too_late(&mut self, busy: &Busy) {
        growing::forget(&busy.id);
        self.busy.retain(|one| one.id != busy.id);
    }

    /// Set every job's stop flag: a command still running is killed, and a
    /// model call cut off, not left behind.
    pub fn stop_all(&self) {
        self.busy.iter().for_each(|busy| busy.stop.stop());
    }

    /// The person acted: an instance whose result could not be kept may be
    /// given a job again.
    pub fn acted(&mut self) {
        self.not_kept.clear();
    }

    /// Why each instance whose result could not be kept waits, for the notices.
    pub fn not_kept(&self) -> Vec<String> {
        self.not_kept.iter().map(|(_, why)| why.clone()).collect()
    }

    /// How many jobs are being done now.
    pub fn busy(&self) -> usize {
        self.busy.len()
    }
}

/// The instances `jobs` is to pass by: the busy ones, with what they wait
/// for, and those whose result could not be kept, as if busy with nothing,
/// so none of them gets a new job.
fn passed_by(busy: &[Busy], not_kept: &[(String, String)]) -> Vec<(String, Want)> {
    let busy = busy.iter().map(|busy| (busy.id.clone(), busy.waits_for.clone()));
    let held = not_kept.iter().map(|(id, _)| (id.clone(), Want::Nothing));
    busy.chain(held).collect()
}

/// Whether the job has nothing to say because it was stopped. That is not a
/// failure of the instance: whoever stopped it has said what the run wants
/// now, and if that is the same thing again, it is simply done again.
fn cut_off(busy: &Busy, came: &Result<Heard, String>) -> bool {
    busy.stop.stopped() && came.is_err()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instances::worker::Scripted;
    use crate::instances::{ENGINE, Steer, all, read, start, steer};
    use crate::store::Database;
    use std::sync::mpsc::channel;

    /// A store with `helper-1` in it, told something: its run asks the model.
    fn asking() -> Database {
        let store = Database::in_memory();
        store.write_bytes("models/local.md", b"Here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1\n- model: small\n").unwrap();
        start(&store, ENGINE, None, &crate::host::offered()).unwrap();
        steer(&store, "helper-1", Steer::Say("Hi".into()), &crate::host::offered()).unwrap();
        store
    }

    #[test]
    fn a_result_that_cannot_be_kept_does_not_ask_the_model_again_and_again() {
        let store = asking();
        let wholes = all(&store, &mut Vec::new());
        assert_eq!(jobs(&wholes, &passed_by(&[], &[])).start.len(), 1, "it asks the model");
        let not_kept = [("helper-1".to_string(), "helper-1: what came back was not kept: disk full".to_string())];
        let to_do = jobs(&wholes, &passed_by(&[], &not_kept));
        assert!(to_do.start.is_empty(), "not asked again until the person acts");
    }

    /// The same through the jobs themselves: the state cannot be opened
    /// when the reply comes, so it is held back, said, and not asked again
    /// until the person acts.
    #[test]
    fn a_reply_that_meets_a_state_that_cannot_be_opened_is_held_back_until_the_person_acts() {
        let store = asking();
        let wholes = all(&store, &mut Vec::new());
        let (words, heard_words) = channel();
        let mut jobs = Jobs::new(Arc::new(Scripted::new(vec![Heard::Replied { status: 500, body: String::new() }], std::path::PathBuf::new())));
        jobs.keep_going(&wholes, &words);
        assert_eq!(jobs.busy(), 1);
        // Looked at again while it is busy: one instance never has two jobs.
        jobs.keep_going(&wholes, &words);
        assert_eq!(jobs.busy(), 1);
        let Ok(Word::CameBack(busy, came)) = heard_words.recv_timeout(std::time::Duration::from_secs(20)) else { panic!("the job never came back") };
        let said = jobs.came_back(Err("the disk is gone".to_string()), &busy, came);
        assert_eq!(said.as_deref(), Some("helper-1: what came back was not kept: the disk is gone"));
        assert_eq!((jobs.busy(), jobs.not_kept()), (0, vec![said.unwrap()]));
        jobs.keep_going(&wholes, &words);
        assert_eq!(jobs.busy(), 0, "not asked again by itself");
        jobs.acted();
        assert!(jobs.not_kept().is_empty());
        jobs.keep_going(&wholes, &words);
        assert_eq!(jobs.busy(), 1, "asked again once the person acted");
        // The script has no second reply: that sentence is kept in the run's instance.
        let Ok(Word::CameBack(busy, came)) = heard_words.recv_timeout(std::time::Duration::from_secs(20)) else { panic!("the job never came back") };
        assert_eq!(jobs.came_back(Ok(&store as &dyn Store), &busy, came), None);
        assert_eq!(read(&store, "helper-1").unwrap().instance.failed.as_deref(), Some("The script has no more replies."));
    }

    #[test]
    fn a_call_that_was_stopped_is_not_a_failure_but_one_that_broke_is() {
        let busy = Busy { id: "helper-1".into(), waits_for: Want::Nothing, stop: Stop::new() };
        let broke = Err("The connection was lost.".to_string());
        assert!(!cut_off(&busy, &broke));
        busy.stop.stop();
        assert!(cut_off(&busy, &broke));
        // A stopped command has words for the model: those are heard.
        assert!(!cut_off(&busy, &Ok(Heard::CameBack { words: "[stopped by the person]".into(), failed: true })));
    }
}
