//! Instances: the one seam between a set of running agents and whatever
//! shows or steers them. A window on the Mac, the server that lets a phone
//! in, and a phone's copy of the Mac's set all speak through `Instances`.
//!
//! ```text
//!   window ──┐                       ┌── Local   (the Mac runs them)
//!            ├──► Instances ◄────────┼── Remote  (a far server runs them)
//!   server ──┘    list / open / act  └── Still   (a fixed set, for tests)
//! ```
//!
//! (Java: `Instances` is an interface. `Local` and `Remote` are classes in
//! the app; `fixture::Still` here is the one only tests and examples use.)
//!
//! Everything here is plain data that travels as JSON. A card for one
//! instance, as a phone receives it:
//!
//! ```json
//! { "id": "i3", "name": "first", "engine": "helper", "folder": "scratch",
//!   "doing": { "state": "working", "tool": "read" },
//!   "last": "I will look.", "asks": null, "turns": 4, "version": 7 }
//! ```
//!
//! | `doing`   | the run waits for                  |
//! |-----------|------------------------------------|
//! | waiting   | the person to say something        |
//! | thinking  | the model's reply                  |
//! | working   | a tool to be done (`tool` names it) |
//! | asking    | the person's yes or no             |
//! | stopped   | the person stopped it              |
//! | failed    | nothing: the host's last try went wrong (`why` says how) |

use crate::engine::wire::Growing;
use crate::engine::{Call, Run, Seen, Turn, Used, Want};
use crate::remote::Problem;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What any set of instances offers a window or a server: look at them, and
/// act on one. Every method answers at once; none waits on a model or a network.
// (Not `Send + Sync` here, unlike the server's `Devices`: a browser page's
// set lives on its one thread and cannot be. Who shares one between threads
// writes `dyn Instances + Send + Sync`.)
pub trait Instances {
    /// Every instance as a card, oldest first.
    fn list(&self) -> Vec<Summary>;
    /// One instance with its run, or `None` when no instance has that id.
    fn open(&self, id: &str) -> Option<Shown>;
    /// Do one thing. `Ok` is what was done, in a sentence. A far server only
    /// sends it: `Ok` then means sent, and a refusal comes back later in
    /// `status().notes`.
    fn act(&self, action: Action) -> Result<String, Problem>;
    /// As `act`, for an action someone in particular did (`Who`), so the
    /// instances can keep who answered a question. A set that keeps
    /// nothing of it does what `act` does, which is what this default does.
    fn act_from(&self, action: Action, who: &Who) -> Result<String, Problem> {
        let _ = who;
        self.act(action)
    }
    /// Grows whenever anything here changes. Read it to know whether to read again.
    fn version(&self) -> u64;
    /// The answer each model is writing now, by the id of its instance: the
    /// same as `Shown.growing`, but without the runs, as it is asked several
    /// times a second. An answer that grows does not grow `version`: no run
    /// has changed. A set whose models are never watched has none.
    fn growing(&self) -> BTreeMap<String, Growing> {
        BTreeMap::new()
    }
    /// The pictures this one's run made, oldest first, without their bytes. A server asks it of those it serves,
    /// where it may read files.
    fn drawn(&self, id: &str) -> Vec<Drawn> {
        let _ = id;
        Vec::new()
    }
    /// One of them, whole.
    fn drawn_one(&self, id: &str, key: &str) -> Option<Drawn> {
        let _ = (id, key);
        None
    }
    /// The texts this one keeps in front of itself, its plan among them, as they are now.
    fn artifacts(&self, id: &str) -> Seen {
        let _ = id;
        Seen::default()
    }
    /// How this set is reached, and what went wrong lately.
    fn status(&self) -> Status;
}

/// A picture that a run wrote in its folder.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Drawn {
    /// Which it is, by what it shows: one that is written over is another.
    pub key: String,
    /// Its file, in the run's folder.
    pub name: String,
    /// When it was written, in milliseconds since 1970.
    pub at: u64,
    /// The file. Empty in a list.
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "crate::machine::bytes")]
    pub bytes: Vec<u8>,
}

/// Who did an action, as the instances keep it beside an answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Who {
    /// The person at the app's own window, or a tool called there.
    Here,
    /// A paired device: its id (`d1`), never given to another device, and
    /// the name it paired with, which may be any words, `here` too.
    Device { id: String, name: String },
}

/// One instance as a card: enough to list it, without its run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    /// Its id, such as `i3`: what every action names.
    pub id: String,
    /// The name the person sees.
    pub name: String,
    /// The engine it runs.
    pub engine: String,
    /// The folder's own name only, never its path: a client is not told
    /// where on the Mac the files are.
    pub folder: String,
    pub doing: Doing,
    /// The last words the person or the model said, at most `MOST_LAST` characters.
    pub last: String,
    /// The call waiting for the person's yes or no, when there is one. Its
    /// `id` is the question's, not the call's: one asking has it and no other
    /// (`call-7~41`), and an answer gives it back.
    pub asks: Option<Call>,
    /// How many turns the run has.
    pub turns: usize,
    /// The tools its engine names that the host running it does not offer
    /// (`terminal` in a browser page). Empty when it has them all. (Added
    /// within protocol 1: a card from an older server reads as empty.)
    #[serde(default)]
    pub lacks: Vec<String>,
    /// Whether a program with tools of its own does the work: then dry's folder limits do not hold it, and its
    /// panel says so. (Added within protocol 1.)
    #[serde(default)]
    pub has_its_own: bool,
    /// The tokens the whole run took so far. (Added within protocol 1.)
    #[serde(default)]
    pub used: Used,
    /// How full the model is with this run, in percent of what it holds.
    /// `None` when the endpoint's file does not say. (Added within protocol 1.)
    #[serde(default)]
    pub full: Option<u64>,
    /// How long its models and tools worked for it, in milliseconds: the
    /// time it waited for the person is not in it. (Added within protocol 1:
    /// a card from an older server reads as 0.)
    #[serde(default)]
    pub took: u64,
    /// Where its run is in its engine's phases, in words: `build (2 of 3)`.
    /// `None` when the engine has no phases. (Added within protocol 1: a
    /// card from an older server reads as in none.)
    #[serde(default)]
    pub phase: Option<String>,
    /// This instance's own count of changes. A client reads the run again
    /// when it grows. It never goes back for an id, even when that id is
    /// removed and used again: a server sends an instance only when its
    /// version differs from the one it sent, so a reused id with a reused
    /// version would never be sent. (A host can take it from the set's own
    /// `version()`, which only grows.)
    pub version: u64,
}

/// What an instance is doing now, from what its run waits for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
// (`tag = "state"`: in JSON the kind is a field, `{"state":"working","tool":"read"}`.)
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Doing {
    /// Waiting for the person to say something.
    Waiting,
    /// The model is asked, and its reply is awaited.
    Thinking,
    /// A tool is being done.
    Working { tool: String },
    /// The person is asked whether a call may run.
    Asking,
    /// The person stopped the run.
    Stopped,
    /// The host's last try went wrong, and the run waits until the person acts.
    Failed { why: String },
}

/// One instance with its whole run: what a page that opens it shows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shown {
    pub instance: Summary,
    pub run: Run,
    /// The model's answer as far as it has come, while it writes one. It is
    /// only shown: the run gets the answer once it is whole. (Added within
    /// protocol 1.)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub growing: Option<Growing>,
}

/// What a new instance is begun with, besides its engine and its first
/// words. Nothing of it: a folder of its own, and as its model's file says.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Begin {
    /// The folder of the person's it works in, on the machine that runs it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// How a program that works with its own tools asks before it does
    /// something: one of the ways its model's file names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// Which of its models such a program asks, as the program names them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub its_model: Option<String>,
}

impl Begin {
    /// One that works in this folder.
    pub fn in_folder(folder: &str) -> Begin {
        Begin { folder: Some(folder.to_string()), ..Begin::default() }
    }

    /// Nothing was chosen: a field left blank is none.
    pub fn is_empty(&self) -> bool {
        [&self.folder, &self.mode, &self.its_model].iter().all(|one| one.as_ref().is_none_or(|text| text.trim().is_empty()))
    }
}

/// One thing a window or a client asks a set of instances to do.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
// (No `tag` here, unlike `Doing`: in JSON the kind wraps the fields,
// `{"say":{"id":"i1","words":"hi"}}`. An action is not sent this way on the
// wire; each kind has its own route.)
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Say something to an instance.
    Say { id: String, words: String },
    /// Stop an instance's run.
    Stop { id: String },
    /// Answer the question an instance asks: may this call run. `call` is
    /// the id of the question the person was shown (`Summary::asks`), so a
    /// yes never reaches another than the one they read.
    Allow { id: String, call: String, yes: bool },
    /// Start a new instance of an engine, with first words when given.
    Start { engine: String, words: Option<String>, begin: Begin },
    /// Try a failed instance again, once what went wrong was put right.
    Again { id: String },
    /// Shorten an instance's run: its model writes notes and carries on
    /// from them.
    Shorten { id: String },
}

/// How a set of instances is reached, and what went wrong lately.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Status {
    pub link: Link,
    /// Sentences for the person, oldest first: refusals and problems.
    pub notes: Vec<String>,
}

/// How a set of instances is reached.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Link {
    /// They run here, in this app.
    Here,
    /// A server is being reached at this address.
    Connecting { to: String },
    /// The server at this address is reached, and its changes arrive.
    Live { to: String },
    /// The connection to the server was lost; it is tried again.
    Lost { to: String, why: String },
    /// The server removed this device: it is not tried again until paired anew.
    Removed { to: String },
}

/// The most characters `Summary.last` holds.
pub const MOST_LAST: usize = 200;

/// What an instance is doing, from what its run waits for (`Agent::want`)
/// and the host's last problem, if any. A problem wins: until the person
/// acts, the run waits for them, whatever `want` says.
pub fn doing(want: &Want, run: &Run, problem: Option<&str>) -> Doing {
    if let Some(why) = problem {
        return Doing::Failed { why: why.to_string() };
    }
    match want {
        Want::Model(_) => Doing::Thinking,
        Want::Tool(call) => Doing::Working { tool: call.name.clone() },
        Want::Person(_) => Doing::Asking,
        // (`if run.stopped`: this line is taken only when the run was stopped;
        // otherwise the next one is.)
        Want::Nothing if run.stopped => Doing::Stopped,
        Want::Nothing => Doing::Waiting,
    }
}

/// The card for one instance. `folder` may be a whole path; only its last
/// part is kept. `version` is the instance's own count of changes, which
/// the host keeps.
pub fn summary(id: &str, name: &str, folder: &str, want: &Want, run: &Run, problem: Option<&str>, version: u64) -> Summary {
    let asks = match want {
        Want::Person(call) => Some(call.clone()),
        _ => None,
    };
    Summary {
        id: id.to_string(),
        name: name.to_string(),
        engine: run.engine.clone(),
        folder: last_part(folder).to_string(),
        doing: doing(want, run, problem),
        last: at_most(last_words(run), MOST_LAST),
        asks,
        turns: run.turns.len(),
        lacks: Vec::new(),
        has_its_own: false,
        used: run.used(),
        full: None,
        took: 0,
        phase: None,
        version,
    }
}

/// The last part of a path: `scratch` from `/Users/me/scratch/`.
fn last_part(path: &str) -> &str {
    let trimmed = path.trim_end_matches(['/', '\\']);
    match trimmed.rsplit_once(['/', '\\']) {
        Some((_, last)) => last,
        None => trimmed,
    }
}

/// The last words the person or the model said, or `""`. What tools gave
/// back is left out: it is for the model, not a line on a card.
fn last_words(run: &Run) -> &str {
    // (`.rev()`: the turns from the newest back.)
    for turn in run.turns.iter().rev() {
        match turn {
            Turn::Person { words } => return words,
            Turn::Model(answer) if !answer.words.trim().is_empty() => return &answer.words,
            _ => {}
        }
    }
    ""
}

/// The text trimmed, cut to at most `most` characters, ending in `…` when cut.
fn at_most(text: &str, most: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= most {
        return text.to_string();
    }
    let start: String = text.chars().take(most.saturating_sub(1)).collect();
    format!("{start}…")
}

/// A fixed set of instances, for tests and examples: other crates' tests
/// and the example server use it too, so it is not only built for tests.
/// It is small, so it is built always rather than behind a switch that
/// would be one more thing to explain.
pub mod fixture {
    use super::{Action, Doing, Drawn, Instances, Link, Shown, Status, Summary, summary};
    use crate::engine::wire::Growing;
    use crate::engine::{Answer, Artifact, Call, Run, Seen, Step, Turn, Want};
    use crate::remote::{Code, Problem};
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::sync::{Mutex, MutexGuard};

    /// A fixed set of instances, for tests and the example server: their
    /// runs never move ("still"). It records every action it is given,
    /// taken or refused, so a test can check what reached it.
    ///
    /// An action is checked the way a real set checks it (an unknown id is
    /// `not_found`, a yes to another call is `stale`), and a taken one grows
    /// the instance's version and the set's, so a server's stream sends it again.
    /// A yes or no is taken once: the question is then answered, so a second
    /// answer to the same call is `stale`. `Start` is refused: a fixed set
    /// starts nothing.
    pub struct Still {
        // (`Mutex`: `act` only borrows `&self`, as every `Instances` method
        // does, so the book is changed through a lock. It also lets a server
        // share one `Still` between threads.)
        book: Mutex<Book>,
    }

    /// What a `Still` holds: plain data.
    #[derive(Clone, Debug, PartialEq)]
    struct Book {
        shown: Vec<Shown>,
        acted: Vec<Action>,
        version: u64,
    }

    impl Still {
        /// A set of these instances, in this order.
        pub fn new(shown: Vec<Shown>) -> Still {
            Still { book: Mutex::new(Book { shown, acted: Vec::new(), version: 1 }) }
        }

        /// The model of this instance has written so far, or is done (`None`).
        pub fn write(&self, id: &str, growing: Option<Growing>) {
            if let Some(shown) = self.book().shown.iter_mut().find(|shown| shown.instance.id == id) {
                shown.growing = growing;
            }
        }

        /// Every action given so far, oldest first, taken or refused.
        pub fn acted(&self) -> Vec<Action> {
            self.book().acted.clone()
        }

        /// The book, through its lock.
        fn book(&self) -> MutexGuard<'_, Book> {
            // (A lock is "poisoned" when a thread stopped while holding it.
            // Nothing here leaves the book half changed, so it is used as it is.)
            self.book.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
        }
    }

    impl Instances for Still {
        fn list(&self) -> Vec<Summary> {
            self.book().shown.iter().map(|shown| shown.instance.clone()).collect()
        }

        fn open(&self, id: &str) -> Option<Shown> {
            self.book().shown.iter().find(|shown| shown.instance.id == id).cloned()
        }

        fn artifacts(&self, _id: &str) -> Seen {
            Seen { artifacts: vec![Artifact { name: "plan".into(), kind: None, about: String::new(), body: "- [ ] one".into() }] }
        }

        /// One picture, of whichever it is asked.
        fn drawn(&self, id: &str) -> Vec<Drawn> {
            self.open(id).map(|_| Drawn { key: "k1".into(), name: "look-1.png".into(), at: 1, bytes: Vec::new() }).into_iter().collect()
        }

        fn drawn_one(&self, id: &str, key: &str) -> Option<Drawn> {
            let bytes = vec![0x89, b'P', b'N', b'G', 0xFF];
            self.drawn(id).into_iter().find(|one| one.key == key).map(|one| Drawn { bytes, ..one })
        }

        fn act(&self, action: Action) -> Result<String, Problem> {
            let mut book = self.book();
            book.acted.push(action.clone());
            let (id, done) = match &action {
                Action::Say { id, .. } => (id, "Said."),
                Action::Stop { id } => (id, "Stopped."),
                Action::Allow { id, .. } => (id, "Allowed."),
                Action::Again { id } => (id, "Tried again."),
                Action::Shorten { id } => (id, "Shortened."),
                Action::Start { .. } => return Err(Problem::new(Code::NotNow, "These instances are fixed: none can be started.")),
            };
            // (`let … else`: take the instance when one has the id; otherwise
            // the `else` part runs, which must leave the function.)
            let Some(shown) = book.shown.iter_mut().find(|shown| &shown.instance.id == id) else {
                return Err(Problem::new(Code::NotFound, format!("No instance has the id {id}.")));
            };
            if let Action::Allow { call, .. } = &action {
                let waiting = match &shown.instance.asks {
                    Some(asked) => asked.id.as_str(),
                    None => "",
                };
                if waiting != call {
                    return Err(Problem::new(Code::Stale, "That question is no longer the one waiting."));
                }
                // The question is answered: it waits no more.
                shown.instance.asks = None;
                shown.instance.doing = Doing::Waiting;
            }
            shown.instance.version += 1;
            book.version += 1;
            Ok(done.to_string())
        }

        fn version(&self) -> u64 {
            self.book().version
        }

        fn growing(&self) -> BTreeMap<String, Growing> {
            let mut answers = BTreeMap::new();
            for shown in &self.book().shown {
                if let Some(growing) = &shown.growing {
                    answers.insert(shown.instance.id.clone(), growing.clone());
                }
            }
            answers
        }

        fn status(&self) -> Status {
            Status { link: Link::Here, notes: Vec::new() }
        }
    }

    /// One instance, `i1`, whose run asks the person whether `shell` may run
    /// `ls`, as the call `call-1`.
    pub fn asking() -> Shown {
        let call = Call { id: "call-1".into(), name: "shell".into(), with: json!({ "command": "ls" }) };
        let mut run = Run::new("helper");
        run.turns.push(Turn::Person { words: "What is in the folder?".into() });
        run.turns.push(Turn::Model(Answer { words: "I will list it.".into(), calls: vec![call.clone()], ..Answer::default() }));
        run.turns.push(Turn::Tool(Step { call: call.clone(), allowed: None, came_back: None, failed: false }));
        let instance = summary("i1", "first", "scratch", &Want::Person(call), &run, None, 1);
        Shown { instance, run, growing: None }
    }
}

#[cfg(test)]
mod tests {
    use super::fixture::{Still, asking};
    use super::*;
    use crate::engine::{Answer, KeyAs, Request};
    use crate::remote::Code;
    use serde_json::json;

    fn call(name: &str) -> Call {
        Call { id: "call-1".into(), name: name.into(), with: json!({}) }
    }

    fn request() -> Request {
        Request { path: "/chat/completions".into(), headers: Vec::new(), key: KeyAs::Bearer, body: json!({}) }
    }

    #[test]
    fn each_want_gives_what_the_instance_is_doing() {
        let run = Run::new("helper");
        assert_eq!(doing(&Want::Model(request()), &run, None), Doing::Thinking);
        assert_eq!(doing(&Want::Tool(call("read")), &run, None), Doing::Working { tool: "read".into() });
        assert_eq!(doing(&Want::Person(call("shell")), &run, None), Doing::Asking);
        assert_eq!(doing(&Want::Nothing, &run, None), Doing::Waiting);
    }

    #[test]
    fn a_stopped_run_that_wants_nothing_is_stopped() {
        let mut run = Run::new("helper");
        run.stop();
        assert_eq!(doing(&Want::Nothing, &run, None), Doing::Stopped);
    }

    #[test]
    fn the_hosts_last_problem_wins_over_what_the_run_wants() {
        let run = Run::new("helper");
        let failed = doing(&Want::Model(request()), &run, Some("The model server is down."));
        assert_eq!(failed, Doing::Failed { why: "The model server is down.".into() });
    }

    #[test]
    fn a_summary_keeps_the_folders_last_name_and_the_last_words_said() {
        let mut run = Run::new("helper");
        run.turns.push(Turn::Person { words: "Hi".into() });
        run.turns.push(Turn::Model(Answer { words: "x".repeat(300), ..Answer::default() }));
        let card = summary("i2", "second", "/Users/me/scratch/", &Want::Nothing, &run, None, 4);
        assert_eq!(card.folder, "scratch");
        assert_eq!(card.engine, "helper");
        assert_eq!(card.turns, 2);
        assert_eq!(card.last.chars().count(), MOST_LAST);
        assert!(card.last.ends_with('…'));
        assert_eq!(card.asks, None);
    }

    #[test]
    fn a_summary_carries_the_call_that_asks() {
        let shown = asking();
        assert_eq!(shown.instance.doing, Doing::Asking);
        assert_eq!(shown.instance.asks.as_ref().map(|asked| asked.id.as_str()), Some("call-1"));
        assert_eq!(shown.instance.last, "I will list it.");
    }

    #[test]
    fn a_summary_reads_back_from_json_unchanged() {
        let card = asking().instance;
        let text = serde_json::to_string(&card).unwrap();
        assert!(text.contains("\"doing\":{\"state\":\"asking\"}"), "{text}");
        assert_eq!(serde_json::from_str::<Summary>(&text).unwrap(), card);
    }

    #[test]
    fn a_card_from_a_server_older_than_phases_reads_as_in_none() {
        let mut card = asking().instance;
        assert_eq!(card.phase, None, "an engine without phases is in none");
        let mut json = serde_json::to_value(&card).unwrap();
        json.as_object_mut().unwrap().remove("phase");
        assert_eq!(serde_json::from_value::<Summary>(json).unwrap(), card);
        card.phase = Some("build (2 of 3)".into());
        let text = serde_json::to_string(&card).unwrap();
        assert_eq!(serde_json::from_str::<Summary>(&text).unwrap(), card);
    }

    #[test]
    fn still_records_every_action_taken_or_refused() {
        let still = Still::new(vec![asking()]);
        let say = Action::Say { id: "i1".into(), words: "hi".into() };
        let nowhere = Action::Stop { id: "i9".into() };
        assert_eq!(still.act(say.clone()), Ok("Said.".into()));
        assert_eq!(still.act(nowhere.clone()).unwrap_err().code, Code::NotFound);
        assert_eq!(still.acted(), [say, nowhere]);
    }

    #[test]
    fn again_reads_back_from_json_unchanged_and_still_takes_it() {
        let again = Action::Again { id: "i1".into() };
        let text = serde_json::to_string(&again).unwrap();
        assert_eq!(serde_json::from_str::<Action>(&text).unwrap(), again);
        assert_eq!(Still::new(vec![asking()]).act(again), Ok("Tried again.".into()));
    }

    #[test]
    fn still_refuses_a_yes_to_a_call_that_is_not_waiting() {
        let still = Still::new(vec![asking()]);
        let wrong = Action::Allow { id: "i1".into(), call: "call-9".into(), yes: true };
        assert_eq!(still.act(wrong).unwrap_err().code, Code::Stale);
        assert_eq!(still.version(), 1);
        let right = Action::Allow { id: "i1".into(), call: "call-1".into(), yes: true };
        assert_eq!(still.act(right), Ok("Allowed.".into()));
        assert_eq!(still.version(), 2);
        assert_eq!(still.open("i1").map(|shown| shown.instance.version), Some(2));
    }

    #[test]
    fn a_second_yes_to_the_same_call_is_stale() {
        let still = Still::new(vec![asking()]);
        let yes = Action::Allow { id: "i1".into(), call: "call-1".into(), yes: true };
        assert_eq!(still.act(yes.clone()), Ok("Allowed.".into()));
        assert_eq!(still.act(yes).unwrap_err().code, Code::Stale);
        assert_eq!(still.open("i1").map(|shown| shown.instance.asks), Some(None));
    }

    #[test]
    fn still_lists_and_opens_what_it_was_given() {
        let still = Still::new(vec![asking()]);
        assert_eq!(still.list(), [asking().instance]);
        assert_eq!(still.open("i1"), Some(asking()));
        assert_eq!(still.open("i2"), None);
        assert_eq!(still.status(), Status { link: Link::Here, notes: Vec::new() });
    }
}
