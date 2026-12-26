//! desk.rs: the tools that need the app itself. `app` reads and changes what the app is made of and
//! keeps; `screen` looks at what it shows. `files` and `terminal`, in an agent's own folder, are in
//! `folder.rs`; the machine that folder is in, in `machine.rs`.
//!
//! ```text
//! the engine (its own thread, or the page)      the app (the thread its window is drawn on)
//!   app.create(page, notes, …) ──── Request ───►  runs it, or asks the person first
//!            waits             ◄─── Answer ─────  what came of it: words, and perhaps a picture
//! ```
//!
//! A tool here only reads its input and puts the request on the desk. What may be done, and what
//! asks first, is the app's to decide, so no tool here can go round it.

use std::collections::{BTreeMap, BTreeSet};
use std::future::poll_fn;
use std::pin::pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::task::Poll;

use engine::format::block;
use engine::inference::Asked;
use engine::tool::{Artifact, Call, Does, Part, Tool};
use engine::{Said, Store};
use futures_channel::{mpsc, oneshot};
use serde_json::Value;

use crate::env::Env;
use crate::folder::{Looks, Runs};
use crate::machine::{Machine, Machines};

/// What a tool asks of the app.
#[derive(Debug, Clone, PartialEq)]
pub enum Wish {
    /// Every name there is of a kind; with no kind, the kinds.
    List { kind: String },
    Read { kind: String, name: String },
    Create { kind: String, name: String, text: String },
    Update { kind: String, name: String, text: String },
    Delete { kind: String, name: String },
    /// One value of a thing, by its address: `theme/Sea#dark.color-accent`. Without one, its own is taken away.
    Set { address: String, value: Option<String> },
    /// The app's own tools: each on a line, or the ones `about` matches, whole.
    Tools { about: String },
    Call { tool: String, with: Value },
    /// A tool of the person's own (`own.rs`), with what it is given by name. `by`: whose call it is.
    Own { tool: String, with: Value, by: String },
    /// What the window shows now.
    Viewport,
    /// All of a page, however long: the one shown when no name is given; as wide as the window
    /// when no width is.
    WholePage { name: Option<String>, width: Option<f32> },
    /// Something done in the machine the agent works in: the sandbox, or this computer.
    Work(Machine, Work),
    /// Which places the agent has to work in, and another.
    Env(Env),
}

/// What is done in a machine, in an agent's folder: a whole path in that machine's home folder, made
/// when it is not there. A path is from that folder.
#[derive(Debug, Clone, PartialEq)]
pub enum Work {
    /// The folder's entries and those of the folders in it named by `expanded`, and the text of the
    /// files named by `open`. Answered in JSON, as `folder::Look` reads it. A machine that does not run
    /// is started for it only when `needs`, a path in the folder or the folder itself (empty), may be on
    /// its disk and is known nowhere else.
    Look { folder: String, expanded: Vec<String>, open: Vec<String>, needs: Option<String> },
    /// Gets the machine ready, with nothing to do in it yet: the person wants it.
    Wake { folder: String },
    Write { folder: String, path: String, text: String },
    /// Puts `new` in place of `old`, which the file holds once.
    Edit { folder: String, path: String, old: String, new: String },
    /// `by`: the agent whose command it is. When its request is stopped, the app ends what that one
    /// runs and no other's (`Answer::or_let_go`).
    Run { folder: String, command: String, by: String },
    /// Starts a command that goes on by itself, under a name of its own.
    Start { folder: String, name: String, command: String, by: String },
    /// A piece of a file, `most` bytes from `at` on, as base64 text on a line of its own: a picture.
    Piece { folder: String, path: String, at: usize, most: usize },
    /// Every command started so, in the machine this folder is in. Answered in JSON, as `folder::Runs`
    /// reads it.
    Runs { folder: String },
    /// The last lines that one wrote.
    Output { folder: String, name: String },
    Suspend { folder: String, name: String },
    Resume { folder: String, name: String },
    Stop { folder: String, name: String },
    /// Opens what a server started in that folder gives, as near to a browser as the machine can.
    /// This and the next two are answered in JSON, as `preview::Seen` reads it.
    Preview { folder: String, port: Option<u16>, path: Option<String>, width: Option<u32> },
    /// Presses something on the page opened last.
    Press { folder: String, on: Target },
    Fill { folder: String, on: Target, text: String },
    /// The code makes `to`, a copy of this folder (`copy_of`), the same as `from`, another of its copies; none: as the
    /// folder itself. No tool of a model's asks for this and those that follow, and the person is not asked: a copy is
    /// beside the folder, and nothing else can be named here.
    Copy { folder: String, from: Option<String>, to: String },
    /// What was changed between the copies `from` and `to` is changed in the folder too, or in its copy `into`. A file
    /// that is another there than in `from` is kept in the copy `beside` first, and named in the answer. `left`: names of
    /// files and folders that are made anew where they are needed, and are left out wherever they stand.
    TakeIn { folder: String, from: String, to: String, beside: String, into: Option<String>, left: Vec<String> },
    /// What differs between the copies `from` and `to` and the folder, a line for each file: `own` was changed in `to`
    /// alone, `both` in both, and `there` is in the folder as it is in `to`; one line `main` where any was changed in the
    /// folder alone; and `left` for what is left out and is other in `to` than in `from`. The first line says how many
    /// there are, and those `after` so many follow it, as many as a machine says at once.
    Compare { folder: String, from: String, to: String, left: Vec<String>, after: usize },
    /// How much is in the folder, and how much its disk has room for: two numbers, in KB.
    Room { folder: String },
    /// These copies, or the one of this name, are thrown away.
    Remove { folder: String, copy: String },
}

impl Work {
    /// Whose it is, for who ends it when nobody waits for it any more: an agent's command, or the code's work on a copy.
    pub fn whose(&self) -> Option<String> {
        match self {
            Work::Run { by, .. } => Some(by.clone()),
            Work::Copy { folder, to, .. } | Work::TakeIn { folder, to, .. } | Work::Compare { folder, to, .. } => Some(copy_of(folder, to)),
            Work::Remove { folder, copy } => Some(copy_of(folder, copy)),
            Work::Room { folder } => Some(copy_of(folder, "")),
            _ => None,
        }
    }

    /// The agent's folder: where it is done, and in which machine.
    pub fn folder(&self) -> &str {
        match self {
            Work::Look { folder, .. } | Work::Wake { folder } | Work::Write { folder, .. } | Work::Edit { folder, .. } | Work::Run { folder, .. } | Work::Start { folder, .. } => folder,
            Work::Piece { folder, .. } | Work::Runs { folder } | Work::Output { folder, .. } | Work::Suspend { folder, .. } | Work::Resume { folder, .. } | Work::Stop { folder, .. } => folder,
            Work::Preview { folder, .. } | Work::Press { folder, .. } | Work::Fill { folder, .. } => folder,
            Work::Copy { folder, .. } | Work::TakeIn { folder, .. } | Work::Compare { folder, .. } | Work::Room { folder } | Work::Remove { folder, .. } => folder,
        }
    }
}

/// Where a copy of a folder is: beside it, so that nothing done in the folder reaches it.
pub fn copy_of(folder: &str, copy: &str) -> String {
    format!("{folder}.copies/{copy}")
}

/// The folder that this is a copy of; one that is no copy is itself.
pub fn main_of(folder: &str) -> &str {
    folder.split_once(".copies/").map_or(folder, |(main, _)| main)
}

/// The command that does this work with copies, in any machine with a shell, or why there is none. Each can be done
/// again when it was broken off: a copy has its name only once it is whole.
pub fn with_copies(work: &Work) -> Option<Result<String, String>> {
    let is_plain = |copy: &str| !copy.is_empty() && !copy.starts_with(['/', '-']) && copy.split('/').all(|step| !step.is_empty() && step != "." && step != "..");
    let (folder, copies, script): (&String, Vec<&String>, String) = match work {
        Work::Copy { folder, from, to } => (folder, std::iter::once(to).chain(from).collect(), COPY.replace("GONE", GONE)),
        Work::TakeIn { folder, from, to, beside, into, left } => (folder, [from, to, beside].into_iter().chain(into).collect(), all_but(TAKE_IN, left)),
        Work::Compare { folder, from, to, left, after } => (folder, vec![from, to], all_but(&COMPARE.replace("AFTER", &after.to_string()), left)),
        Work::Room { folder } => (folder, Vec::new(), ROOM.to_string()),
        Work::Remove { folder, copy } => (folder, vec![copy], REMOVE.replace("GONE", GONE)),
        _ => return None,
    };
    if let Some(copy) = copies.iter().find(|copy| !is_plain(copy)) {
        return Some(Err(format!("{copy}: this is no name of a copy")));
    }
    // (The folder comes last, where a copy does not stand in its place already.)
    let given = copies.into_iter().map(|copy| copy_of(folder, copy)).chain([folder.clone()]);
    let quoted = |word: &str| format!("'{}'", word.replace('\'', r"'\''"));
    Some(Ok(format!("sh -c {} sh{}", quoted(&script), given.map(|word| format!(" {}", quoted(&word))).collect::<String>())))
}

/// Throws away what follows. One that was let go of a moment ago may still write its last file there: then once more.
const GONE: &str = r#"gone() { rm -rf "$@" 2>/dev/null || { sleep 1; rm -rf "$@"; }; }
gone"#;

/// `$1`: the copy that is made; then what it is made from, else the folder. (`-c`: a Mac's disk copies in no time and
/// no room until one is changed.)
const COPY: &str = r#"set -e
GONE "$1.new" "$1"; mkdir -p "$(dirname "$1")"
cp -cRPp "$2" "$1.new" 2>/dev/null || { rm -rf "$1.new"; cp -RPp "$2" "$1.new"; }
mv "$1.new" "$1""#;

/// What is never taken from one folder into another: how it was kept by git is no text that two can join.
pub(crate) const GIT: &str = ".git";

/// This script, with how two files are compared before it, and what is never listed.
fn all_but(script: &str, left: &[String]) -> String {
    let is_name = |name: &&str| !name.is_empty() && name.chars().all(|letter| letter.is_ascii_alphanumeric() || "._-".contains(letter));
    let names: Vec<String> = [GIT].into_iter().chain(left.iter().map(String::as_str)).filter(is_name).map(|name| format!("-name {name}")).collect();
    SAME.replace("NAMES", &names.join(" -o ")) + script
}

/// `listed`: the files in a folder, `left_in`: what is left out there. `is`: whether a folder has this file, or link, and
/// not only what a link in its path leads to. `same`: whether two folders have the same there, or neither has it.
const SAME: &str = r#"set -e
[ -d "$1" ] && [ -d "$2" ] || { echo "a copy is not there any more"; exit 1; }
listed() { find "$1" \( NAMES \) -prune -o ! -type d -print; }
left_in() { find . \( NAMES \) -prune -print; }
is() {
  [ -L "$1/$2" ] || { [ -e "$1/$2" ] && [ ! -d "$1/$2" ]; } || return 1
  up=$2
  while [ "$up" != "${up%/*}" ]; do up=${up%/*}; [ ! -L "$1/$up" ] || return 1; done
}
same() {
  if ! is "$1" "$3"; then ! is "$2" "$3"; return; fi
  is "$2" "$3" || return 1
  if [ -L "$1/$3" ] || [ -L "$2/$3" ]; then [ -L "$1/$3" ] && [ -L "$2/$3" ] && [ "$(readlink "$1/$3")" = "$(readlink "$2/$3")" ]; return; fi
  if [ -x "$1/$3" ]; then [ -x "$2/$3" ] || return 1; elif [ -x "$2/$3" ]; then return 1; fi
  cmp -s "$1/$3" "$2/$3"
}
"#;

/// `$1`: how it was; `$2`: how it was made in the copy; `$3`: the folder. A file where the other has a folder was changed
/// in both. A machine keeps only the end of what a command says where that is long, so all is written beside the copy
/// first, and comes piece by piece: how many lines there are, and those after the first `AFTER`. (Under a name of its own until it
/// is whole: one that was let go of may still be at its last step.)
const COMPARE: &str = r#"has() { if is "$1" "$2"; then echo 1; else echo 0; fi; }
is_as_kept() {
  if [ ! -d "$1" ] || [ ! -d "$2" ]; then cmp -s "$1" "$2"; return; fi
  case $1 in */.git) for of in HEAD packed-refs refs; do [ ! -e "$1/$of" ] && [ ! -e "$2/$of" ] || diff -rq "$1/$of" "$2/$of" || return 1; done;; *) diff -rq "$1" "$2";; esac
}
if [ AFTER = 0 ] || [ ! -f "$2.compared" ]; then
  {
    { (cd "$1" && listed .); (cd "$2" && listed .); (cd "$3" && listed .); } | sort -u | while IFS= read -r file; do
      if same "$1" "$2" "$file"; then same "$1" "$3" "$file" || echo "main $(has "$3" "$file") $file"
      elif same "$2" "$3" "$file"; then echo "there 1 $file"
      elif same "$1" "$3" "$file"; then echo "own $(has "$2" "$file") $file"
      else echo "both 1 $file"; fi
    done | awk '
      function is_under(file, these) { while (sub("/[^/]*$", "", file)) if (file in these) return file; return "" }
      { how = $1; has = $2; file = substr($0, length(how) + 4) }
      how == "main" { main = file; if (has) theirs[file] }
      how == "own" && has { own[file] }
      how != "main" { print how, file }
      END {
        for (file in own) if ((up = is_under(file, theirs)) != "") both[up]
        for (file in theirs) if (is_under(file, own) != "") both[file]
        for (file in both) print "both", file
        if (main) print "main", main
      }'
    (cd "$2" && left_in) | while IFS= read -r file; do is_as_kept "$1/$file" "$2/$file" > /dev/null 2>&1 || echo "left $file"; done
  } > "$2.compared.$$"
  mv "$2.compared.$$" "$2.compared"
fi
awk 'NR > AFTER && (letters += length($0) + 1) <= 12000 { said = said $0 "\n" } END { print "all", NR; printf "%s", said }' "$2.compared""#;

/// `$1`: the folder.
const ROOM: &str = r#"set -e; mkdir -p "$1"
echo "$(du -sk "$1" | awk '{print $1}') $(df -Pk "$1" | awk 'END {print $4}')""#;

/// `$1`: how it was; `$2`: how it is to be; `$3`: where what is in the way is kept; `$4`: the folder, or the copy, it
/// comes into. What goes is gone first: a folder may come where a file was, and a file where a folder was. What is kept
/// is named at the end, so that it is told of also where this was broken off and is done again. What was kept there
/// before under the same name stays, as `name.before`, `name.before-2` and so on.
const TAKE_IN: &str = r#"aside=$3 into=$4
is_no_folder() { [ -L "$1" ] || { [ -e "$1" ] && [ ! -d "$1" ]; }; }
is_free() { [ ! -e "$1" ] && [ ! -L "$1" ]; }
make_room() {
  if is_free "$aside/$1"; then return; fi
  room=$aside/$1.before count=1
  until is_free "$room"; do count=$((count + 1)); room=$aside/$1.before-$count; done
  mv "$aside/$1" "$room"
}
keep() {
  if is "$aside" "$1" && same "$aside" "$into" "$1"; then return; fi
  way=$1
  while [ "$way" != "${way%/*}" ]; do way=${way%/*}; ! is_no_folder "$aside/$way" || make_room "$way"; done
  mkdir -p "$(dirname "$aside/$1")"; rm -rf "$aside/$1.kept"; cp -RPp "$into/$1" "$aside/$1.kept"
  make_room "$1"; mv "$aside/$1.kept" "$aside/$1"
}
{ (cd "$1" && listed .); (cd "$2" && listed .); } | sort -u | while IFS= read -r file; do
  if same "$1" "$2" "$file" || same "$4" "$2" "$file"; then continue; fi
  if is "$2" "$file"; then echo "put $file"; else echo "gone $file"; fi
done | sort | while IFS= read -r line; do
  file=${line#* }
  if is "$4" "$file"; then same "$4" "$1" "$file" || keep "$file"; fi
  case $line in gone*) if is "$4" "$file"; then rm -f "$4/$file"; fi; continue;; esac
  above=$file
  while [ "$above" != "${above%/*}" ]; do
    above=${above%/*}
    if is_no_folder "$4/$above"; then keep "$above"; rm -f "$4/$above"; fi
  done
  if [ -d "$4/$file" ] && [ ! -L "$4/$file" ]; then
    (cd "$4" && listed "$file") | while IFS= read -r other; do keep "$other"; done
    rm -rf "$4/$file"
  fi
  mkdir -p "$(dirname "$4/$file")"; rm -rf "$4/$file.taken-in"; cp -RPp "$2/$file" "$4/$file.taken-in"
  if [ -L "$4/$file" ]; then rm -f "$4/$file"; fi
  mv -f "$4/$file.taken-in" "$4/$file"
done
if [ -d "$3" ]; then (cd "$3" && listed .) | sort | awk 'NR <= 40 { print } END { if (NR > 40) print "and " NR - 40 " more" }'; fi"#;

const REMOVE: &str = r#"GONE "$1" "$1.new" "$1".compared*; rmdir "$(dirname "$1")" 2>/dev/null; true"#;

/// The command that gives a `Work::Piece` in a machine with a shell, for a path without quotes.
pub fn piece(path: &str, at: usize, most: usize) -> String {
    format!("tail -c +{} '{path}' | head -c {most} | base64 | tr -d '\\n'", at + 1)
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
    /// The commands started in the machine each folder is in, as they last were.
    pub(crate) runs: Arc<Mutex<BTreeMap<(Machine, String), Runs>>>,
    /// The folders that are worked in: only these are looked at before a prompt.
    pub(crate) in_use: Arc<Mutex<BTreeSet<(Machine, String)>>>,
    /// The machines there are, as the app last said.
    machines: Arc<Mutex<Machines>>,
    /// Where the agents are kept, once an engine works here: a new one's folder is written there.
    pub(crate) files: Arc<Mutex<Option<Arc<dyn Store>>>>,
    /// How often an agent went to another place: one that works reads its file again then.
    moves: Arc<AtomicUsize>,
}

/// A desk, and the end the app takes requests from.
pub fn desk() -> (Desk, mpsc::UnboundedReceiver<Request>) {
    let (put, take) = mpsc::unbounded();
    (Desk { put: Some(put), ..Desk::closed() }, take)
}

impl Desk {
    /// A desk with no app behind it: every request is answered so.
    pub fn closed() -> Desk {
        Desk { put: None, looks: Looks::default(), runs: Arc::default(), in_use: Arc::default(), machines: Arc::default(), files: Arc::default(), moves: Arc::default() }
    }

    /// The app says which machines there are. An engine works to its end where it began: the next one
    /// made is told of these.
    pub fn works_in(&self, machines: Machines) {
        *self.machines.lock().unwrap() = machines;
    }

    pub fn machines(&self) -> Machines {
        self.machines.lock().unwrap().clone()
    }

    /// An agent's file names another place since now.
    pub(crate) fn has_moved(&self) {
        self.moves.fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn moves(&self) -> usize {
        self.moves.load(Ordering::Relaxed)
    }

    pub(crate) fn files(&self) -> Option<Arc<dyn Store>> {
        self.files.lock().unwrap().clone()
    }

    pub fn ask(&self, wish: Wish) -> Asked<'static, Result<Said, String>> {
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
        Part::Tool(Tool::new(name, description, args, call))
    }
}

/// The artifact `app`: what the app is made of and keeps, listed, read, made, changed and removed.
pub fn app(desk: &Desk) -> Artifact {
    let parts = vec![
        desk.tool("list", "The names of a kind (page, theme, key, agent, skill, phase and more), and how one is written; or of the records of an object, by its name. Without a kind: every kind.", &["kind?"], |input| Ok(Wish::List { kind: input.trim().to_string() })).that(Does::Looks),
        desk.tool("read", "One thing as its text, e.g. app.read(page, home). Read one of the same kind before you write one: the text you give back has the same form.", &["kind", "name"], |input| {
            let [kind, name] = parts(input, "read(page, home)")?;
            Ok(Wish::Read { kind: kind.text, name: name.text })
        }).that(Does::Looks),
        desk.tool("create", "Makes a new one from its text, e.g. app.create(list, films, text), the text as a block: a list is all of what the person keeps, its page too. A record's text is one `value: words` a line.", &["kind", "name", "text"], |input| {
            let [kind, name, text] = parts(input, "create(page, notes, the text)")?;
            Ok(Wish::Create { kind: kind.text, name: name.text, text: as_file(&text) })
        }),
        desk.tool("update", "Changes one: give its whole new text; of a theme, only the values that change.", &["kind", "name", "text"], |input| {
            let [kind, name, text] = parts(input, "update(page, notes, the text)")?;
            Ok(Wish::Update { kind: kind.text, name: name.text, text: as_file(&text) })
        }),
        desk.tool("delete", "Removes one, e.g. app.delete(page, notes). What the app ships stays.", &["kind", "name"], |input| {
            let [kind, name] = parts(input, "delete(page, notes)")?;
            Ok(Wish::Delete { kind: kind.text, name: name.text })
        }),
        desk.tool("set", "Changes one value and leaves the rest, by its address, e.g. app.set(theme/Sea#dark.color-accent, #112233), app.set(agent/chat#description, Writes letters) or app.set(preference/font, Amarante). Without a value, its own is taken away.", &["address", "value?"], |input| {
            let given = block::parts(input, 2).map_err(|problem| problem.to_string())?;
            let address = given[0].text.trim().to_string();
            if address.is_empty() {
                return Err("write which value, then what it is to be: set(theme/Sea#dark.color-accent, #112233)".to_string());
            }
            Ok(Wish::Set { address, value: given.get(1).map(|value| value.text.trim().to_string()) })
        }),
        desk.tool("tools", "The app's other tools, a line each; with a tool's name or a word, the ones it matches, with their arguments.", &["about?"], |input| Ok(Wish::Tools { about: input.trim().to_string() })).that(Does::Looks),
        desk.tool("call", "Calls one of the app's other tools with its arguments as JSON, e.g. app.call(set_preferences, {\"page\": \"home\"}) shows a page.", &["tool", "arguments?: object"], called),
    ];
    Artifact { name: "app".into(), description: "What the app is made of and keeps. The person is asked before anything is written or removed.".into(), parts, context: Some(Arc::new(|| NOW.read().unwrap_or_else(PoisonError::into_inner).clone())) }
}

/// What the app shows and what the person keeps in it, as it read its state last: a line each, the
/// same for every agent.
static NOW: RwLock<String> = RwLock::new(String::new());

/// The app says it each time it reads its state.
pub fn now(told: String) {
    *NOW.write().unwrap_or_else(PoisonError::into_inner) = told;
}

/// The artifact `screen`: pictures of what the app shows.
pub fn screen(desk: &Desk) -> Artifact {
    let parts = vec![
        desk.tool("viewport", "A picture of what the window shows now, and an outline of it in words.", &[], |_| Ok(Wish::Viewport)).that(Does::Looks),
        desk.tool("page", "A picture of a whole page, however long, and its outline. Without a name, the page shown; with a width in px, as a window that wide shows it: screen.page(home, 390) is a phone.", &["name?", "width?: number"], whole_page).that(Does::Looks),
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
    parts_but(input, None, example)
}

/// The same, where the one at `empty` may be left out between its commas.
pub(crate) fn parts_but<const N: usize>(input: &str, empty: Option<usize>, example: &str) -> Result<[block::Part; N], String> {
    let found = block::parts(input, N).map_err(|problem| problem.to_string())?;
    let is_complete = found.iter().enumerate().all(|(n, part)| part.exact || !part.text.is_empty() || Some(n) == empty);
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

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;

    /// A folder and two copies of it, `from` and `own`, with these files; a name that begins with @ is a link to its text.
    fn folders(test: &str, files: [&[(&str, &str)]; 3]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("dry-copies-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (folder, files) in ["f", "f.copies/a/from", "f.copies/a/own"].into_iter().zip(files) {
            std::fs::create_dir_all(root.join(folder)).unwrap();
            for (name, text) in files {
                let path = root.join(folder).join(name.trim_start_matches('@'));
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                if name.starts_with('@') { std::os::unix::fs::symlink(text, path).unwrap() } else { std::fs::write(path, text).unwrap() }
            }
        }
        root
    }

    fn does(work: &Work) -> String {
        let done = std::process::Command::new("sh").args(["-c", &with_copies(work).unwrap().unwrap()]).output().unwrap();
        assert!(done.status.success(), "{done:?}");
        String::from_utf8(done.stdout).unwrap()
    }

    fn take_in(root: &Path) -> String {
        let folder = root.join("f").to_str().unwrap().to_string();
        does(&Work::TakeIn { folder, from: "a/from".into(), to: "a/own".into(), beside: "a-yours".into(), into: None, left: vec!["target".into()] })
    }

    fn compared(root: &Path, after: usize) -> Vec<String> {
        let folder = root.join("f").to_str().unwrap().to_string();
        does(&Work::Compare { folder, from: "a/from".into(), to: "a/own".into(), left: vec!["target".into()], after }).lines().map(str::to_string).collect()
    }

    /// Each file and link, with its text or where it leads.
    fn all_in(folder: &Path) -> Vec<(String, String)> {
        let found = std::process::Command::new("sh").args(["-c", "cd \"$1\" && find . ! -type d | sort", "sh", folder.to_str().unwrap()]).output().unwrap();
        let text = |name: &str| std::fs::read_link(folder.join(name)).map_or_else(|_| std::fs::read_to_string(folder.join(name)).unwrap(), |to| to.to_str().unwrap().to_string());
        String::from_utf8(found.stdout).unwrap().lines().map(|name| (name.trim_start_matches("./").to_string(), text(name))).collect()
    }

    fn of(files: &[(&str, &str)]) -> Vec<(String, String)> {
        files.iter().map(|(name, text)| (name.trim_start_matches('@').to_string(), text.to_string())).collect()
    }

    #[test]
    fn a_folder_may_come_where_a_file_was_and_a_file_where_a_folder_was() {
        let was: &[(&str, &str)] = &[("data/one", "1"), ("data/two", "2"), ("utils.py", "u"), ("x", "x")];
        let own: &[(&str, &str)] = &[("data", "all"), ("utils.py/a.py", "a"), ("x", "x")];
        let root = folders("swap", [was, was, own]);
        assert_eq!(compared(&root, 0), ["all 5", "own ./data", "own ./data/one", "own ./data/two", "own ./utils.py", "own ./utils.py/a.py"]);
        assert_eq!((take_in(&root), all_in(&root.join("f"))), (String::new(), of(own)));
        assert_eq!((take_in(&root), all_in(&root.join("f"))), (String::new(), of(own)), "and once more");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_file_where_another_has_a_folder_was_changed_in_both_and_what_the_other_has_is_kept() {
        let was: &[(&str, &str)] = &[("data/one", "1"), ("utils", "u")];
        let theirs: &[(&str, &str)] = &[("data/new", "n"), ("data/one", "1"), ("data/target/t", "t"), ("utils", "mine")];
        let own: &[(&str, &str)] = &[("data", "all"), ("utils/a", "a")];
        let root = folders("clash", [theirs, was, own]);
        let said = compared(&root, 0);
        assert!(said.contains(&"both ./data/new".to_string()) && said.contains(&"both ./utils".to_string()), "{said:?}");
        assert_eq!((take_in(&root).as_str(), all_in(&root.join("f"))), ("./data/new\n./utils\n", of(own)));
        assert_eq!(all_in(&root.join("f.copies/a-yours")), of(&[("data/new", "n"), ("utils", "mine")]));
        // Done again, as after it was broken off, it still tells what is kept.
        assert_eq!(take_in(&root), "./data/new\n./utils\n");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The same item is taken in again after the person changed more: what was kept the first time stays.
    #[test]
    fn what_is_kept_beside_takes_nothing_from_what_was_kept_there_before() {
        let root = folders("again", [&[("a", "first"), ("d/x", "x")], &[("a", "1"), ("d/x", "1")], &[("a", "2"), ("d/x", "2")]]);
        let write = |file: &str, text: &str| std::fs::write(root.join(file), text).unwrap();
        assert_eq!(take_in(&root), "./a\n./d/x\n");
        for text in ["second", "third", "third"] {
            write("f/a", text);
            write("f.copies/a/from/a", "2");
            write("f.copies/a/own/a", &format!("not {text}"));
            take_in(&root);
        }
        // Where a folder was kept, a file comes now.
        std::fs::remove_dir_all(root.join("f/d")).unwrap();
        write("f/d", "a file");
        take_in(&root);
        let kept = all_in(&root.join("f.copies/a-yours"));
        assert_eq!(kept, of(&[("a", "third"), ("a.before", "first"), ("a.before-2", "second"), ("d", "a file"), ("d.before/x", "x")]));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_link_to_a_folder_is_changed_as_a_link_and_nothing_is_written_through_it() {
        let was: &[(&str, &str)] = &[("new/f", "new"), ("@now", "old"), ("old/f", "old"), ("@was", "old")];
        let own: &[(&str, &str)] = &[("new/f", "new"), ("@now", "new"), ("old/f", "old"), ("was/f", "mine")];
        let root = folders("link", [was, was, own]);
        assert_eq!(compared(&root, 0), ["all 3", "own ./now", "own ./was", "own ./was/f"]);
        assert_eq!((take_in(&root), all_in(&root.join("f"))), (String::new(), of(own)));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn all_that_was_changed_is_named_piece_by_piece_however_much_it_is() {
        let names: Vec<String> = (0..700).map(|n| format!("a-file-with-a-rather-long-name-of-its-own-{n:04}.txt")).collect();
        let own: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), "x")).collect();
        let root = folders("many", [&[], &[], &own]);
        let mut all = Vec::new();
        while let Some(more) = Some(compared(&root, all.len())).filter(|said| said.len() > 1) {
            assert!(more[0] == "all 700" && more.join("\n").len() < 12100);
            all.extend(more.into_iter().skip(1));
        }
        assert_eq!(all, names.iter().map(|name| format!("own ./{name}")).collect::<Vec<_>>());
        std::fs::remove_dir_all(root).unwrap();
    }

    /// What git keeps is never joined file by file; that something was committed, or built, is said.
    #[test]
    fn what_is_left_out_is_named_where_it_is_new_or_other_and_never_taken_in() {
        let was: &[(&str, &str)] = &[(".git/HEAD", "main"), (".git/index", "1"), (".git/refs/heads/main", "1"), ("target/old", "1"), ("web/target/same", "1")];
        let own: &[(&str, &str)] = &[(".git/HEAD", "main"), (".git/index", "2"), (".git/refs/heads/main", "1"), ("one", "1"), ("target/old", "2"), ("web/target/same", "1")];
        let root = folders("left", [was, was, own]);
        assert_eq!(compared(&root, 0), ["all 2", "own ./one", "left ./target"]);
        std::fs::write(root.join("f.copies/a/own/.git/refs/heads/main"), "2").unwrap();
        assert_eq!(compared(&root, 0).iter().filter(|line| line.starts_with("left")).collect::<Vec<_>>().len(), 2);
        take_in(&root);
        assert_eq!(all_in(&root.join("f")), of(&[was, &[("one", "1")]].concat().into_iter().collect::<std::collections::BTreeMap<_, _>>().into_iter().collect::<Vec<_>>()));
        std::fs::remove_dir_all(root).unwrap();
    }
}
