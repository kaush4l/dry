//! desk.rs: the tools that need the app itself. `app` reads and changes what the app is made of and
//! keeps; `screen` looks at what it shows. `files` and `terminal`, in an agent's own folder, are in
//! `folder.rs`.
//!
//! ```text
//! the engine (its own thread, or the page)      the app (the thread its window is drawn on)
//!   app.create(page, notes, …) ──── Request ───►  runs it, or asks the person first
//!            waits             ◄─── Answer ─────  what came of it: words, and perhaps a picture
//! ```
//!
//! A tool here only reads its input and puts the request on the desk. What may be done, and what
//! asks first, is the app's to decide, so no tool here can go round it.

use std::collections::BTreeSet;
use std::future::poll_fn;
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::task::Poll;

use engine::format::block;
use engine::inference::Asked;
use engine::tool::{Artifact, Call, Part, Tool};
use engine::{Said, Store};
use futures_channel::{mpsc, oneshot};
use serde_json::Value;

use crate::folder::{Looks, Run};

/// What a tool asks of the app.
#[derive(Debug, Clone, PartialEq)]
pub enum Wish {
    /// Every name there is of a kind; with no kind, the kinds.
    List { kind: String },
    Read { kind: String, name: String },
    Create { kind: String, name: String, text: String },
    Update { kind: String, name: String, text: String },
    Delete { kind: String, name: String },
    /// The app's own tools: each on a line, or the ones `about` matches, whole.
    Tools { about: String },
    Call { tool: String, with: Value },
    /// What the window shows now.
    Viewport,
    /// All of a page, however long: the one shown when no name is given; as wide as the window
    /// when no width is.
    WholePage { name: Option<String>, width: Option<f32> },
    /// Something done in an instance, the Linux machine the person types into too.
    Instance(Work),
}

/// What is done in an instance, in an agent's folder: `/home/user/dev/builder`, made when it is not
/// there. A path is from that folder.
#[derive(Debug, Clone, PartialEq)]
pub enum Work {
    /// The folder's entries and those of the folders in it named by `expanded`, and the text of the
    /// files named by `open`. Answered in JSON, as `folder::Look` reads it.
    Look { folder: String, expanded: Vec<String>, open: Vec<String> },
    Write { folder: String, path: String, text: String },
    /// Puts `new` in place of `old`, which the file holds once.
    Edit { folder: String, path: String, old: String, new: String },
    /// `by`: the agent whose command it is. When its request is stopped, the app ends what that one
    /// runs and no other's (`Answer::or_let_go`).
    Run { folder: String, command: String, by: String },
    /// Starts a command that goes on by itself, under a name of its own.
    Start { folder: String, name: String, command: String },
    /// Every command started so. Answered in JSON, as `folder::Runs` reads it.
    Runs,
    /// The last lines that one wrote.
    Output { name: String },
    Suspend { name: String },
    Resume { name: String },
    Stop { name: String },
    /// Opens what a server in the machine gives, as a browser would. This and the next two are
    /// answered in JSON, as `preview::Seen` reads it.
    Preview { port: Option<u16>, path: Option<String>, width: Option<u32> },
    /// Presses something on the page opened last.
    Press { on: Target },
    Fill { on: Target, text: String },
}

/// Something on a page.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// A CSS selector: `#add`.
    Selector(String),
    /// Its own words, or its label's.
    Words(String),
}

/// A wish, and where its answer goes.
pub struct Request {
    pub wish: Wish,
    pub answer: Answer,
}

/// Takes the one answer. Let go without one, the tool hears that the app did not answer.
pub struct Answer(oneshot::Sender<Result<Said, String>>);

impl Answer {
    /// Nobody waits for it any more: the person stopped the request.
    pub fn is_let_go(&self) -> bool {
        self.0.is_canceled()
    }

    /// What `work` gives, or nothing once nobody waits for this answer any more: then the work is let
    /// go of, and what it began elsewhere can be ended. Work that nobody waits for is not begun.
    pub async fn or_let_go<T>(&mut self, work: impl Future<Output = T>) -> Option<T> {
        if self.is_let_go() {
            return None;
        }
        let mut work = pin!(work);
        poll_fn(|cx| match work.as_mut().poll(cx) {
            Poll::Ready(came) => Poll::Ready(Some(came)),
            Poll::Pending => self.0.poll_canceled(cx).map(|()| None),
        })
        .await
    }

    pub fn give(self, said: Result<Said, String>) {
        // Nobody waits any more when the request was let go: then there is no one to tell.
        let _ = self.0.send(said);
    }
}

/// Where the tools put their requests. The app takes them from the other end.
#[derive(Clone)]
pub struct Desk {
    put: Option<mpsc::UnboundedSender<Request>>,
    /// How each agent's folder was when it was last looked at.
    pub(crate) looks: Looks,
    /// The commands started in the machine, as they last were.
    pub(crate) runs: Arc<Mutex<Vec<Run>>>,
    /// The folders that are worked in: only these are looked at before a prompt.
    pub(crate) in_use: Arc<Mutex<BTreeSet<String>>>,
    /// Where the agents are kept, once an engine works here: a new one's folder is written there.
    pub(crate) files: Arc<Mutex<Option<Arc<dyn Store>>>>,
}

/// A desk, and the end the app takes requests from.
pub fn desk() -> (Desk, mpsc::UnboundedReceiver<Request>) {
    let (put, take) = mpsc::unbounded();
    (Desk { put: Some(put), ..Desk::closed() }, take)
}

impl Desk {
    /// A desk with no app behind it: every request is answered so.
    pub fn closed() -> Desk {
        Desk { put: None, looks: Looks::default(), runs: Arc::default(), in_use: Arc::default(), files: Arc::default() }
    }

    pub(crate) fn files(&self) -> Option<Arc<dyn Store>> {
        self.files.lock().unwrap().clone()
    }

    pub(crate) fn ask(&self, wish: Wish) -> Asked<'static, Result<Said, String>> {
        let (answer, waited) = oneshot::channel();
        let put = self.put.as_ref().is_some_and(|desk| desk.unbounded_send(Request { wish, answer: Answer(answer) }).is_ok());
        Box::pin(async move {
            if !put {
                return Err("no app is open behind this chat".to_string());
            }
            waited.await.unwrap_or_else(|_| Err("the app let this go without an answer".to_string()))
        })
    }

    /// A tool whose input is read as a wish; one that cannot be read is an error, and nothing is asked.
    fn tool(&self, name: &str, description: &str, args: &[&str], read: fn(&str) -> Result<Wish, String>) -> Part {
        let desk = self.clone();
        let call: Call = Arc::new(move |input| match read(input) {
            Ok(wish) => desk.ask(wish),
            Err(why) => Box::pin(async move { Err(why) }),
        });
        Part::Tool(Tool { name: name.into(), description: description.into(), args: args.iter().map(|arg| arg.to_string()).collect(), call })
    }
}

/// The artifact `app`: what the app is made of and keeps, listed, read, made, changed and removed.
pub fn app(desk: &Desk) -> Artifact {
    let parts = vec![
        desk.tool("list", "The names of a kind: page, component, object, pet, theme, key, element, or an object's own name for its records. Without a kind: every kind.", &["kind"], |input| Ok(Wish::List { kind: input.trim().to_string() })),
        desk.tool("read", "One thing as its text, e.g. read(page, home). Read one of the same kind before you write one: the text you give back has the same form.", &["kind", "name"], |input| {
            let [kind, name] = parts(input, "read(page, home)")?;
            Ok(Wish::Read { kind: kind.text, name: name.text })
        }),
        desk.tool("create", "Makes a new one from its text, e.g. create(page, notes, text), the text as a block. A record's text is one `value: words` a line.", &["kind", "name", "text"], |input| {
            let [kind, name, text] = parts(input, "create(page, notes, the text)")?;
            Ok(Wish::Create { kind: kind.text, name: name.text, text: as_file(&text) })
        }),
        desk.tool("update", "Changes one: give its whole new text; of a theme, only the values that change.", &["kind", "name", "text"], |input| {
            let [kind, name, text] = parts(input, "update(page, notes, the text)")?;
            Ok(Wish::Update { kind: kind.text, name: name.text, text: as_file(&text) })
        }),
        desk.tool("delete", "Removes one, e.g. delete(page, notes). What the app ships stays.", &["kind", "name"], |input| {
            let [kind, name] = parts(input, "delete(page, notes)")?;
            Ok(Wish::Delete { kind: kind.text, name: name.text })
        }),
        desk.tool("tools", "The app's other tools, a line each; with a tool's name or a word, the ones it matches, with their arguments.", &["about"], |input| Ok(Wish::Tools { about: input.trim().to_string() })),
        desk.tool("call", "Calls one of the app's other tools with its arguments as JSON, e.g. call(set_preferences, {\"page\": \"home\"}) shows a page.", &["tool", "arguments"], called),
    ];
    Artifact { name: "app".into(), description: "What the app is made of and keeps. The person is asked before anything is written or removed.".into(), parts, context: None }
}

/// The artifact `screen`: pictures of what the app shows.
pub fn screen(desk: &Desk) -> Artifact {
    let parts = vec![
        desk.tool("viewport", "A picture of what the window shows now, and an outline of it in words.", &[], |_| Ok(Wish::Viewport)),
        desk.tool("page", "A picture of a whole page, however long, and its outline. Without a name, the page shown; with a width in px, as a window that wide shows it: page(home, 390) is a phone.", &["name", "width"], whole_page),
    ];
    Artifact { name: "screen".into(), description: "Looks at the app: you see the picture with your next prompt.".into(), parts, context: None }
}

fn called(input: &str) -> Result<Wish, String> {
    let given = block::parts(input, 2).map_err(|problem| problem.to_string())?;
    let tool = given[0].text.replace('-', "_");
    let with = given.get(1).map_or("", |with| with.text.trim());
    let with = if with.is_empty() { "{}" } else { with };
    let with: Value = serde_json::from_str(with).map_err(|problem| format!("the arguments are not JSON: {problem}. Write call(tool, {{\"name\": \"value\"}})"))?;
    if !with.is_object() {
        return Err("the arguments are a JSON object: {\"name\": \"value\"}".to_string());
    }
    Ok(Wish::Call { tool, with })
}

fn whole_page(input: &str) -> Result<Wish, String> {
    let given: Vec<&str> = input.split(',').map(unquoted).filter(|part| !part.is_empty()).collect();
    let width_of = |text: &str| text.trim_end_matches("px").trim().parse::<f32>().ok();
    let (name, width) = match given.as_slice() {
        [] => (None, None),
        // One alone is a width when it is a number: no page is named by one.
        [one] => width_of(one).map_or((Some(one.to_string()), None), |width| (None, Some(width))),
        [name, width] => (Some(name.to_string()), Some(width_of(width).ok_or_else(|| format!("{width}: a width is a number of px, e.g. page(home, 390)"))?)),
        _ => return Err("write a page's name, then a width: page(home, 390)".to_string()),
    };
    match width.filter(|width| !(MOST_NARROW..=MOST_WIDE).contains(width)) {
        Some(width) => Err(format!("{width}: a width is from {MOST_NARROW} to {MOST_WIDE} px")),
        None => Ok(Wish::WholePage { name, width }),
    }
}

/// The widths a page is drawn at for a picture: the narrowest phone, and a wide screen.
const MOST_NARROW: f32 = 320.;
const MOST_WIDE: f32 = 2560.;

/// The input's parts, the last one whole: a text may have commas of its own. One may be empty only
/// when it was written so, as a block or in quotes.
pub(crate) fn parts<const N: usize>(input: &str, example: &str) -> Result<[block::Part; N], String> {
    let found = block::parts(input, N).map_err(|problem| problem.to_string())?;
    let is_complete = found.iter().all(|part| part.exact || !part.text.is_empty());
    let found = if is_complete { found } else { Vec::new() };
    found.try_into().map_err(|_| format!("write it with {N} parts: {example}"))
}

/// Without the quotes a model may put round a part.
pub(crate) fn unquoted(part: &str) -> &str {
    let part = part.trim_matches([' ', '\t', '\n', '\r']);
    part.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')).unwrap_or(part)
}

/// A text as a file has it: its last line ends as the others do.
pub(crate) fn as_file(text: &block::Part) -> String {
    let lines = text.lines();
    if lines.is_empty() { lines } else { format!("{}\n", lines.trim_end()) }
}
