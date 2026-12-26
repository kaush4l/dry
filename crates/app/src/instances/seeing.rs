//! Seeing: what an instance's model is shown beside its run, each time it
//! is asked: its artifacts (`dry_core::engine::artifact`), as they are at
//! that moment. The same code on the desktop and in a browser page; only
//! where the files are differs (`host::files_to_look_at`).
//!
//! ```text
//!   jobs ──► Job { run, waits_for: Model(plain) }     the plain want: what `jobs` and `heard` compare
//!                        │
//!   the worker, just before it sends (`asked`):
//!     the instance's files ───┐
//!     the clock, now ─────────┼─► gathered ──► Seen ──► request ──► what is sent to the model
//!     its terminal's screen ──┤                 │        (written by the sealed file: `sealed::want_seeing`)
//!     the other instances ────┘                 └─ dropped after the one ask; the run is never given it
//!
//!   the open instance's page:
//!     Looking { files, others } ──► .seen(now) ──► the artifact cards
//!                                   at each reload, and again while its run goes on (`follow.rs`)
//! ```
//!
//! Why the worker gathers, and not `jobs`: `heard` takes a reply only while
//! the run still wants exactly what was asked. A clock inside that want
//! would have moved by the time the reply came, and every reply would be
//! dropped. So the want stays a plain function of the run, and what is
//! seen joins the request at the last moment, for one ask.
//!
//! What the app gives each kind of live artifact:
//!
//! | kind       | from |
//! |------------|------|
//! | `clock`    | this device's own clock and zone (`now`) |
//! | `file`     | nothing more: the instance's own files |
//! | `terminal` | nothing yet: an instance has no terminal of its own (`screen_of`) |
//! | `sessions` | the other instances kept here, a line each (`others`) |
//!
//! Nothing here is kept: a `Seen` is made, used once, and dropped.

use dry_core::engine::artifact::{Kind, gather};
use dry_core::engine::{Clock, Folder, Outside, Request, Seen, Want};
use dry_core::instances::{Doing, Summary};

use super::{Instance, Job, all, read, sealed};
use crate::host;
use crate::store::Store;

/// The time now on this device's own clock, with how far it is from UTC.
/// (The same call on a computer, a phone and in a browser page, where the
/// browser says the zone.)
pub fn now() -> Clock {
    let now = chrono::Local::now();
    Clock { unix: now.timestamp(), offset: now.offset().local_minus_utc() }
}

/// The text on the instance's own terminal, for a `kind: terminal` artifact.
///
/// TERMINAL SCREEN: THE ONE PLACE IT IS HANDED IN. An engine instance has
/// no terminal of its own yet, so this is `None`, and such an artifact
/// says "No terminal is open." When an instance gets a terminal session,
/// give its screen's text here (`dry_core::terminal::Screen::text`), found
/// by the instance's id; `gathered` below hands it to the core as
/// `Outside.screen`, and nothing else has to change.
fn screen_of(_id: &str) -> Option<String> {
    None
}

/// Every artifact of the instance `id`, whose files are `files`, as it is
/// at `clock`. `others` gives the other instances, a line each; it is
/// asked only when an artifact shows them, because finding out what each
/// is doing is a step of its own for every one of them.
// (`&mut dyn FnMut() -> Vec<String>`: any function that gives the lines,
// called at most once, as a Java `Supplier`.)
pub fn gathered(id: &str, files: &dyn Folder, clock: Clock, others: &mut dyn FnMut() -> Vec<String>) -> Seen {
    let screen = screen_of(id);
    let outside = Outside { clock: Some(clock), screen: screen.as_deref(), sessions: &[] };
    let seen = gather(files, &outside);
    let shows_others = seen.artifacts.iter().any(|artifact| artifact.kind == Some(Kind::Sessions));
    if !shows_others {
        return seen;
    }
    // Looked at once more, now with the lines: only an instance that keeps
    // such an artifact pays for them.
    let lines = others();
    gather(files, &Outside { sessions: &lines, ..outside })
}

/// The request to send the model for a job: the plain one, or, when the
/// instance has artifacts, the one that ends with them. The sealed file
/// writes it, as it writes every request, from the run the job was made
/// from. The question for notes comes back as it was: it carries none.
pub fn request(job: &Job, plain: &Request, seen: &Seen) -> Result<Request, String> {
    if seen.artifacts.is_empty() {
        return Ok(plain.clone());
    }
    match sealed::want_seeing(&job.agent, &job.run, seen)? {
        Want::Model(request) => Ok(request),
        // The job was made for a run that waits for the model, so this
        // does not happen; if it did, the plain request is still the truth.
        _ => Ok(plain.clone()),
    }
}

/// What a worker sends the model for a job, decided just before it sends:
/// the instance's artifacts are looked at now, with the time now.
///
/// An instance with no folder yet, or one whose folder cannot be opened,
/// has nothing to show: the model is asked plainly, and the tool that next
/// needs the folder says what is wrong with it. `Err` only when the sealed
/// file could not write the request.
pub fn asked(store: &dyn Store, job: &Job, plain: &Request) -> Result<Request, String> {
    let files = read(store, &job.id).and_then(|whole| host::files_to_look_at(store, &whole.instance));
    let Ok(Some(files)) = files else {
        return Ok(plain.clone());
    };
    let seen = gathered(&job.id, files.as_ref(), now(), &mut || others(store, &job.id));
    request(job, plain, &seen)
}

/// The other instances kept in a store, a line each: what a `kind:
/// sessions` artifact of the instance `id` shows.
pub fn others(store: &dyn Store, id: &str) -> Vec<String> {
    let cards: Vec<Summary> = all(store, &mut Vec::new()).iter().map(|whole| whole.shown().instance).collect();
    lines(&cards, id)
}

/// A line for each of these instances but `id`: its id, and what it is
/// doing, in words for a model (the cards' own words speak to the person).
pub fn lines(cards: &[Summary], id: &str) -> Vec<String> {
    cards.iter().filter(|card| card.id != id).map(line).collect()
}

/// One instance in a line: `helper-2: runs read`.
fn line(card: &Summary) -> String {
    let doing = match &card.doing {
        Doing::Waiting => "waits for the person to speak".to_string(),
        Doing::Thinking => "its model is being asked".to_string(),
        Doing::Working { tool } => format!("runs {tool}"),
        Doing::Asking => "waits for the person's yes or no".to_string(),
        Doing::Stopped => "stopped by the person".to_string(),
        // Why it failed is for the person: it may name a path or an address.
        Doing::Failed { .. } => "failed, and waits for the person".to_string(),
    };
    format!("{}: {doing}", card.id)
}

/// What the window keeps to look at the open instance's artifacts again
/// between two reloads, without opening the store: its files, and the
/// lines of the other instances as the last reload read them (a change to
/// any of them is a reload).
pub struct Looking {
    pub id: String,
    files: Box<dyn Folder>,
    others: Vec<String>,
}

impl Looking {
    /// For an instance kept here, among `cards`. `Ok(None)`: it has no
    /// folder yet, so no artifact. `Err`: its folder cannot be opened.
    pub fn at(store: &dyn Store, instance: &Instance, cards: &[Summary]) -> Result<Option<Looking>, String> {
        let files = host::files_to_look_at(store, instance)?;
        Ok(files.map(|files| Looking { id: instance.id.clone(), files, others: lines(cards, &instance.id) }))
    }

    /// Its artifacts as they are at `clock`.
    pub fn seen(&self, clock: Clock) -> Seen {
        gathered(&self.id, self.files.as_ref(), clock, &mut || self.others.clone())
    }
}

/// For the open instance's page, at a reload: its artifacts as they are
/// now (or why they cannot be looked at), and what to look at them again
/// with until the next reload. One with no folder yet keeps none.
pub fn for_page(store: &dyn Store, instance: &Instance, cards: &[Summary]) -> (Result<Seen, String>, Option<Looking>) {
    match Looking::at(store, instance, cards) {
        Ok(Some(looking)) => (Ok(looking.seen(now())), Some(looking)),
        Ok(None) => (Ok(Seen::default()), None),
        Err(why) => (Err(why), None),
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::super::{ENGINE, Outcome, Steer, heard, jobs, start, start_in, steer};
    use super::*;
    use crate::store::Files;
    use dry_core::engine::Heard;
    use dry_core::instances::Begin;
    use serde_json::json;
    use std::path::PathBuf;

    const LOCAL: &str = "The model here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1\n- model: small\n";

    /// 2026-11-22 14:05:30 UTC, a Sunday.
    const SUNDAY: i64 = 1_795_356_330;

    /// What every request with artifacts holds, and no plain one does.
    const SHOWN: &str = "Your artifacts now:";

    /// A state folder of its own for one test, gone when the test ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(test: &str) -> Scratch {
            let root = std::env::temp_dir().join(format!("dry-seeing-{test}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(root.join("models")).unwrap();
            std::fs::write(root.join("models/local.md"), LOCAL).unwrap();
            Scratch(root)
        }

        /// Keep a file in the own folder of an instance, as its tools would.
        fn write(&self, id: &str, path: &str, text: &str) {
            let file = self.0.join("folders").join(id).join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A chat reply's body with these words and no call.
    fn reply(words: &str) -> Heard {
        let body = json!({ "choices": [{ "finish_reason": "stop", "message": { "content": words, "tool_calls": [] } }] });
        Heard::Replied { status: 200, body: body.to_string() }
    }

    /// Start `helper-1`, say this to it, and give the job that asks its model.
    fn asking(store: &dyn Store, words: &str) -> Job {
        start(store, ENGINE, None, &host::offered()).unwrap();
        steer(store, "helper-1", Steer::Say(words.into()), &host::offered()).unwrap();
        the_job(store, "helper-1")
    }

    /// The job `jobs` starts now for this instance.
    fn the_job(store: &dyn Store, id: &str) -> Job {
        let to_do = jobs(&all(store, &mut Vec::new()), &[]);
        to_do.start.into_iter().find(|job| job.id == id).expect("a job for it")
    }

    /// The plain request of a job that asks the model.
    fn plain(job: &Job) -> Request {
        match &job.waits_for {
            Want::Model(request) => request.clone(),
            other => panic!("the job does not ask the model: {other:?}"),
        }
    }

    /// What is sent for a job when the clock says `unix`.
    fn sent_at(store: &dyn Store, job: &Job, unix: i64) -> String {
        let instance = read(store, &job.id).unwrap().instance;
        let files = host::files_to_look_at(store, &instance).unwrap().expect("its folder");
        let seen = gathered(&job.id, files.as_ref(), Clock { unix, offset: 0 }, &mut || others(store, &job.id));
        request(job, &plain(job), &seen).unwrap().body.to_string()
    }

    #[test]
    fn a_reply_is_still_heard_when_the_clock_moved_while_the_model_wrote() {
        let scratch = Scratch::new("clock");
        let store = Files::new(&scratch.0);
        let job = asking(&store, "What is step two?");
        scratch.write("helper-1", "artifacts/now.md", "kind: clock\n");
        scratch.write("helper-1", "artifacts/plan.md", "1. read\n2. answer\n");

        // What is sent has the artifacts, the clock last, as it stood then.
        let (first, later) = (sent_at(&store, &job, SUNDAY), sent_at(&store, &job, SUNDAY + 60));
        assert!(first.contains("2. answer") && first.contains("2026-11-22 Sunday 14:05 UTC"), "{first}");
        assert!(later.contains("2026-11-22 Sunday 14:06 UTC"), "{later}");
        assert_ne!(first, later, "a minute later the model would be sent another request");

        // What the run waits for has none of it, and is the same a minute on.
        assert!(!plain(&job).body.to_string().contains(SHOWN));
        assert_eq!(the_job(&store, "helper-1").waits_for, job.waits_for);

        // So the reply to what was sent at 14:05, come back at 14:06, is heard.
        assert_eq!(heard(&store, "helper-1", &job.waits_for, Ok(reply("Answer the question."))), Ok(Outcome::Heard));
        let whole = read(&store, "helper-1").unwrap();
        assert_eq!(whole.run.reply(), Some("Answer the question."));
        // And the run that is kept holds no snapshot: neither the time nor the plan.
        let kept = std::fs::read_to_string(scratch.0.join("instances/helper-1/run.json")).unwrap();
        assert!(!kept.contains("Sunday") && !kept.contains(SHOWN) && !kept.contains("2. answer"), "{kept}");
    }

    #[test]
    fn with_no_artifact_the_model_is_asked_the_plain_request_and_looking_makes_no_folder() {
        let scratch = Scratch::new("none");
        let store = Files::new(&scratch.0);
        let job = asking(&store, "Hi");
        assert_eq!(asked(&store, &job, &plain(&job)), Ok(plain(&job)));
        assert!(!scratch.0.join("folders/helper-1").exists(), "looking made its folder");
        // A folder with files but no artifact, and an artifact emptied (removed).
        scratch.write("helper-1", "notes.txt", "hello\n");
        scratch.write("helper-1", "artifacts/plan.md", "");
        assert_eq!(asked(&store, &job, &plain(&job)), Ok(plain(&job)));
        // A job for an instance that is gone is asked plainly too.
        let gone = Job { id: "helper-9".into(), ..job.clone() };
        assert_eq!(asked(&store, &gone, &plain(&job)), Ok(plain(&job)));
    }

    #[test]
    fn the_worker_shows_the_artifacts_as_they_are_just_before_each_ask() {
        let scratch = Scratch::new("fresh");
        let store = Files::new(&scratch.0);
        let job = asking(&store, "Count the lines");
        scratch.write("helper-1", "artifacts/code.md", "kind: file\npath: notes.txt\n");
        scratch.write("helper-1", "notes.txt", "one\n");
        let first = asked(&store, &job, &plain(&job)).unwrap().body.to_string();
        assert!(first.contains("### code — these files as they are now") && first.contains("#### notes.txt\\none"), "{first}");
        // The file changes (a command, the person's editor): the next ask shows it.
        scratch.write("helper-1", "notes.txt", "one\ntwo\n");
        let second = asked(&store, &job, &plain(&job)).unwrap().body.to_string();
        assert!(second.contains("#### notes.txt\\none\\ntwo"), "{second}");
    }

    #[test]
    fn an_instance_in_a_folder_of_the_persons_sees_the_artifacts_kept_there() {
        // The person's project, beside the app's state (never inside it).
        let scratch = Scratch::new("chosen");
        let (project, state) = (scratch.0.join("project"), scratch.0.join("state"));
        std::fs::create_dir_all(project.join("artifacts")).unwrap();
        std::fs::write(project.join("artifacts/plan.md"), "1. look\n").unwrap();
        std::fs::create_dir_all(state.join("models")).unwrap();
        std::fs::write(state.join("models/local.md"), LOCAL).unwrap();
        let store = Files::new(&state);
        start_in(&store, ENGINE, None, &Begin::in_folder(project.to_str().unwrap()), &host::offered()).unwrap();
        steer(&store, "helper-1", Steer::Say("Go on".into()), &host::offered()).unwrap();
        let job = the_job(&store, "helper-1");
        let sent = asked(&store, &job, &plain(&job)).unwrap().body.to_string();
        assert!(sent.contains("### plan (7 characters)\\n\\n1. look"), "{sent}");
        // Its folder is gone: nothing to show, so it is asked plainly, and a tool says why later.
        std::fs::rename(&project, scratch.0.join("moved")).unwrap();
        assert_eq!(asked(&store, &job, &plain(&job)), Ok(plain(&job)));
    }

    #[test]
    fn a_terminal_artifact_says_none_is_open_and_a_sessions_one_lists_the_other_instances() {
        let scratch = Scratch::new("live");
        let store = Files::new(&scratch.0);
        let job = asking(&store, "Who else is there?");
        scratch.write("helper-1", "artifacts/term.md", "kind: terminal\n");
        let alone = sent_at(&store, &job, SUNDAY);
        assert!(alone.contains("### term — the terminal's screen now\\n\\nNo terminal is open."), "{alone}");
        // A second instance, asking its model; the first now keeps a list of the others.
        start(&store, ENGINE, None, &host::offered()).unwrap();
        steer(&store, "helper-2", Steer::Say("Hi".into()), &host::offered()).unwrap();
        start(&store, ENGINE, None, &host::offered()).unwrap();
        scratch.write("helper-1", "artifacts/others.md", "kind: sessions\n");
        let sent = sent_at(&store, &job, SUNDAY);
        assert!(sent.contains("### others — the other sessions now\\n\\nhelper-2: its model is being asked\\nhelper-3: waits for the person to speak"), "{sent}");
        assert!(!sent.contains("helper-1:"), "it is not one of the others");
    }

    #[test]
    fn the_other_instances_are_asked_about_only_when_an_artifact_shows_them() {
        let scratch = Scratch::new("lazy");
        let store = Files::new(&scratch.0);
        let job = asking(&store, "Hi");
        scratch.write("helper-1", "artifacts/plan.md", "1. read\n");
        let instance = read(&store, "helper-1").unwrap().instance;
        let files = host::files_to_look_at(&store, &instance).unwrap().unwrap();
        // (`Cell`: a count the function below may change while it is only borrowed.)
        let times = std::cell::Cell::new(0);
        let mut counted = || {
            times.set(times.get() + 1);
            vec!["helper-2: runs read".to_string()]
        };
        let seen = gathered(&job.id, files.as_ref(), Clock { unix: SUNDAY, offset: 0 }, &mut counted);
        assert_eq!((seen.artifacts.len(), times.get()), (1, 0));
        scratch.write("helper-1", "artifacts/others.md", "kind: sessions\n");
        let seen = gathered(&job.id, files.as_ref(), Clock { unix: SUNDAY, offset: 0 }, &mut counted);
        assert_eq!(seen.artifacts[1].body, "helper-2: runs read");
        assert_eq!(times.get(), 1);
    }

    #[test]
    fn the_question_for_notes_is_sent_without_artifacts() {
        let scratch = Scratch::new("notes");
        let store = Files::new(&scratch.0);
        let job = asking(&store, "Hi");
        scratch.write("helper-1", "artifacts/plan.md", "1. read\n");
        heard(&store, "helper-1", &job.waits_for, Ok(reply("Hello."))).unwrap();
        steer(&store, "helper-1", Steer::Shorten, &host::offered()).unwrap();
        let notes = the_job(&store, "helper-1");
        assert_eq!(asked(&store, &notes, &plain(&notes)), Ok(plain(&notes)));
    }

    #[test]
    fn the_page_looks_again_with_the_files_and_the_lines_of_the_last_reload() {
        let scratch = Scratch::new("looking");
        let store = Files::new(&scratch.0);
        let instance = start(&store, ENGINE, None, &host::offered()).unwrap().instance;
        assert!(Looking::at(&store, &instance, &[]).unwrap().is_none(), "no folder yet, so nothing to look at");
        scratch.write("helper-1", "artifacts/now.md", "kind: clock\n");
        let looking = Looking::at(&store, &instance, &[]).unwrap().expect("its folder is there now");
        assert_eq!(looking.seen(Clock { unix: SUNDAY, offset: 0 }).artifacts[0].body, "2026-11-22 Sunday 14:05 UTC");
        // A minute on, and a plan written since: both show, with no store opened.
        scratch.write("helper-1", "artifacts/plan.md", "1. read\n");
        let later = looking.seen(Clock { unix: SUNDAY + 60, offset: 0 });
        let shown: Vec<(&str, &str)> = later.artifacts.iter().map(|artifact| (artifact.name.as_str(), artifact.body.as_str())).collect();
        assert_eq!(shown, [("plan", "1. read"), ("now", "2026-11-22 Sunday 14:06 UTC")]);
    }

    #[test]
    fn the_time_now_is_this_devices_and_names_its_zone() {
        let now = now();
        // 2026-12-17 00:00 UTC.
        assert!(now.unix > 1_797_465_600, "{now:?}");
        // No zone is further than 14 hours from UTC.
        assert!(now.offset.abs() <= 14 * 3600, "{now:?}");
        assert!(now.to_string().contains(" UTC"), "{now}");
    }
}
