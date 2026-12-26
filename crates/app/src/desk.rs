//! desk.rs: the app's side of the chat's tools (`chat::desk`): what each wish means here.
//!
//! ```text
//!   app.create(page, notes, …) ─► save ─────┐
//!   app.set(theme/Sea#…, …)    ─► set ──────┼─► tools/model.rs: may a model? must the person be asked?
//!   app.delete(projects, one)  ─► remove ───┘        ├─ said ──► the words
//!   app.call(set_preferences, …) ───────────►        └─ asks ──► the chat shows it, with Allow and Refuse
//!   terminal.run(sh hello.sh) ──────────────────────► what is to be done where the agent works (`sessions/work.rs`)
//!   any of the four changes, by a chat or a quest ───► the app is theirs to change, or they wait (`desk/turn.rs`)
//!   env.create(two, sandbox) ───────────────────────► another place to work in (`sessions/work/environments.rs`)
//!   screen.page(home, 390) ─────────────────────────► the picture to take (`picture.rs`)
//! ```
//!
//! Every change goes through the app's own tools, and through the one door a model's call of them
//! has. So nothing the person keeps to themself can be reached by a chat, and nothing is written
//! before they have said yes.

pub mod turn;
#[cfg(all(test, not(target_family = "wasm")))]
mod talk;
#[cfg(all(test, unix))]
mod trial;

use chat::env::Env;
use chat::{Answer, Machine, Wish, Work};
use dry_core::ui::Source;
use dry_core::engine::Heard;
use engine::Said;
use gpui::{AnyWindowHandle, App, AsyncApp};
use serde_json::{Value, json};

use crate::sessions::work as sessions;
use crate::store::Store;
use crate::tools::may::Marks;
use crate::tools::{model, own};
use crate::{kinds, picture, view};
use turn::Who;

/// What came of a wish.
pub enum Came {
    Said(Result<String, String>),
    /// The person is to be asked; the same wish is run again with their answer.
    Asks(Question),
    /// A picture is to be taken.
    Look(Shot),
    /// Something is to be done where the agent works (`sessions/work.rs`).
    Work(Machine, Work),
    /// Of the places it has to work in (`sessions/work/environments.rs`).
    Env(Env),
    /// A tool of the person's own is to run (`tools/own.rs`), for whoever this is.
    Own(own::Ready, String),
}

impl Came {
    /// A tool of the person's own that may run; else what they are to be shown first, in words.
    #[cfg(all(unix, not(target_os = "ios")))]
    pub fn into_ready(self) -> Result<Result<own::Ready, String>, String> {
        match self {
            Came::Own(ready, _) => Ok(Ok(ready)),
            Came::Asks(question) => {
                let runs = question.shown["it runs"].as_str().or(question.shown["it starts"].as_str()).unwrap_or_default();
                let with = &question.shown["with"]["with"];
                Ok(Err(if with.is_null() || with == &json!({}) { runs.to_string() } else { format!("{runs}\n{with}") }))
            }
            Came::Said(Err(why)) => Err(why),
            _ => Err("this is no tool of the person's own".to_string()),
        }
    }
}

/// What the person is shown before something is done.
#[derive(Clone, Default, PartialEq)]
pub struct Question {
    pub tool: String,
    /// What would change, and what the tool is called with.
    pub shown: Value,
    /// The mark of all it would change (`Trial::mark`), of which they are shown the first lines; empty where
    /// all there is to know is shown.
    pub mark: String,
}

/// The picture asked for.
#[derive(Clone, Debug, PartialEq)]
pub enum Shot {
    Viewport,
    WholePage { name: Option<String>, width: Option<f32> },
}

/// Do a wish, or say what stands before it. `allowed`: what the person answered about it.
pub fn run(wish: &Wish, allowed: Option<bool>, cx: &mut App) -> Came {
    if let Wish::Work(machine, work) = wish {
        return Came::Work(*machine, work.clone());
    }
    if let Wish::Env(env) = wish {
        return Came::Env(env.clone());
    }
    if let Some((with, by)) = own_of(wish) {
        return crate::with_store(cx, |store| of_the_persons(store, with, by, allowed)).unwrap_or_else(|problem| Came::Said(Err(problem)));
    }
    let shot = match wish {
        Wish::Viewport => Some(Shot::Viewport),
        Wish::WholePage { name, width } => Some(Shot::WholePage { name: name.clone(), width: *width }),
        _ => None,
    };
    if let Some(shot) = shot {
        return look(shot, allowed, cx);
    }
    let came = crate::with_store(cx, |store| in_store(store, wish, allowed)).unwrap_or_else(|problem| Came::Said(Err(problem)));
    // What a tool wrote is shown at once, so a picture taken next shows it.
    if let (Came::Said(Ok(_)), Some(tool)) = (&came, writes(wish)) {
        if kinds::gives_rights(&tool.0, &tool.1) {
            cx.set_global(crate::chat::ink::Changed);
        }
        if let Err(problem) = crate::show_change(&tool, cx) {
            return Came::Said(Err(format!("done, but not shown: {problem}")));
        }
    }
    came
}

/// What a wish for a tool of the person's own gives it, and whose it is, by whichever way it is called.
fn own_of(wish: &Wish) -> Option<(Value, String)> {
    match wish {
        Wish::Own { tool, with, by } => Some((json!({ "tool": tool, "with": with }), by.clone())),
        Wish::Call { tool, with } if dry_core::ui::keys::as_called(tool.trim()) == own::RUN => Some((with.clone(), "a chat".to_string())),
        _ => None,
    }
}

/// One of the person's own tools, to run where it holds nobody up; or what stands before it.
pub(crate) fn of_the_persons(store: &dyn Store, with: Value, by: String, allowed: Option<bool>) -> Came {
    match model::may_run(store, with, allowed) {
        Ok(Ok(ready)) => Came::Own(ready, by),
        Ok(Err(call)) => Came::Asks(Question { tool: call.name, shown: call.with, mark: call.id }),
        Err(why) => Came::Said(Err(why)),
    }
}

/// Runs it on a thread of its own, and ends it when nobody waits for the answer any more.
pub(crate) async fn runs(ready: own::Ready, by: String, answer: &mut Answer) -> Result<String, String> {
    /// Sets it when it is let go of, before the end or after it.
    struct Ends(model::Until);
    impl Drop for Ends {
        fn drop(&mut self) {
            self.0.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }
    let ends = Ends(Default::default());
    let (tell, told) = futures_channel::oneshot::channel();
    let until = ends.0.clone();
    #[cfg(target_family = "wasm")]
    let _ = tell.send(ready.run(&by, &until));
    #[cfg(not(target_family = "wasm"))]
    std::thread::spawn(move || tell.send(ready.run(&by, &until)));
    let came = answer.or_let_go(told).await.ok_or("the person stopped the request")?;
    came.unwrap_or_else(|_| Err("it ended with no answer".to_string()))
}

/// Do a wish the person said yes to, as it was `shown` to them: when it would do something else by now, be it
/// in a line they were not shown, they are asked anew.
fn agreed(wish: &Wish, shown: &Question, cx: &mut App) -> Came {
    match run(wish, None, cx) {
        Came::Asks(now) if now == *shown => run(wish, Some(true), cx),
        came => came,
    }
}

/// Do a wish to its end: `run` it, ask the person where it needs them, and go where it leads. `ask` shows
/// them the question and waits. One that changes the app is done in `who`'s turn (`turn.rs`); a first change
/// is asked about without it, and asked anew without it, so that a question nobody answers holds up nobody else.
pub async fn fulfil(wish: &Wish, who: &Who, answer: &mut Answer, ask: impl AsyncFn(Question, &mut AsyncApp) -> bool, window: Option<AnyWindowHandle>, cx: &mut AsyncApp) -> Result<Said, String> {
    let stopped = || "the person stopped the request".to_string();
    let mut changes = cx.update(|cx| would_change(wish, cx));
    let (mut is_new, mut waited) = (false, None);
    if changes.is_some() {
        (is_new, waited) = in_turn(wish, &changes, who, answer, cx).await?;
    }
    let mut came = cx.update(|cx| run(wish, None, cx));
    while let Came::Asks(question) = came {
        if is_new {
            cx.update(|cx| turn::give_back(who, cx));
        }
        came = match answer.or_let_go(ask(question.clone(), cx)).await.ok_or_else(stopped)? {
            true => {
                if is_new {
                    waited = in_turn(wish, &changes, who, answer, cx).await?.1.or(waited);
                    // (Asked anew, this is what they are shown then, and what is held against the next wait.)
                    changes = cx.update(|cx| would_change(wish, cx));
                }
                cx.update(|cx| agreed(wish, &question, cx))
            }
            false => Came::Said(Err("The person said no to this call.".to_string())),
        };
    }
    if is_new && (changes.is_none() || matches!(came, Came::Said(Err(_)))) {
        cx.update(|cx| turn::give_back(who, cx));
    }
    if let (Came::Said(Ok(words)), Some(page)) = (&mut came, new_page(wish).filter(|_| matches!(who, Who::Chat { .. }))) {
        let open = Wish::Call { tool: "set_preferences".to_string(), with: json!({ "page": page }) };
        // (Where the person wants to be asked before a page is opened, it is not.)
        if let Came::Said(Ok(_)) = cx.update(|cx| run(&open, None, cx)) {
            words.push_str(". The page is open now, laid out by the app.");
        }
    }
    let and_waited = |words: String| match &waited {
        Some(other) => format!("{words}\n(This waited until {other} was done changing the app.)"),
        None => words,
    };
    match came {
        Came::Said(said) => said.map(and_waited).map(Said::from),
        Came::Look(shot) => match window {
            Some(window) => picture::take(shot, window, cx).await,
            None => Err("no window of the app is open, so there is no picture of it".to_string()),
        },
        Came::Work(machine, work) => sessions::does(machine, &work, who.whose(), answer, ask, cx).await.map(Said::from),
        Came::Env(env) => answer.or_let_go(sessions::environments::does(&env, ask, cx)).await.unwrap_or_else(|| Err(stopped())).map(Said::from),
        Came::Own(ready, by) => runs(ready, by, answer).await.map(and_waited).map(Said::from),
        Came::Asks(_) => Err("the person was asked, and it asks again".to_string()),
    }
}

/// The page a chat opens by itself once it is made: the one the app wrote for a new list.
fn new_page(wish: &Wish) -> Option<&str> {
    match wish {
        Wish::Create { kind, name, .. } if kinds::named(kind).0.name == "list" => Some(name.trim()),
        _ => None,
    }
}

/// The mark of what a wish would change of the app, as it is now; none for one that changes nothing.
fn would_change(wish: &Wish, cx: &App) -> Option<String> {
    let change = |store: &dyn Store| called(store, wish).ok().and_then(|(tool, with)| model::would_change(store, &tool, with));
    crate::with_store(cx, change).ok().flatten()
}

/// Wait until the app is `who`'s to change: whether it was not before, and whom they waited for. An error
/// when what this would change is other than it was: written now, it would take back what the other did.
async fn in_turn(wish: &Wish, changes: &Option<String>, who: &Who, answer: &mut Answer, cx: &mut AsyncApp) -> Result<(bool, Option<String>), String> {
    let taken = answer.or_let_go(turn::take(who, cx)).await.ok_or("the person stopped the request")?;
    match taken.waited {
        Some(other) if cx.update(|cx| would_change(wish, cx)) != *changes => {
            Err(format!("nothing was done: while this waited, {other} changed the same thing. It is your turn now: read it again, then change it as it is."))
        }
        waited => Ok((taken.is_new, waited)),
    }
}

/// The tool a wish may write with, and what it is given; none for one that only reads.
fn writes(wish: &Wish) -> Option<(String, Value)> {
    match wish {
        Wish::Call { tool, with } => Some((tool.clone(), with.clone())),
        Wish::Set { address, value } => Some(("set".to_string(), json!({ "address": address, "value": value }))),
        Wish::Create { kind, .. } | Wish::Update { kind, .. } => Some(("save".to_string(), json!({ "kind": kind }))),
        Wish::Delete { kind, .. } => Some(("remove".to_string(), json!({ "kind": kind }))),
        _ => None,
    }
}

/// What the person would be asked about this; none where nobody is asked.
#[cfg(all(test, not(target_family = "wasm")))]
pub fn asked_in(store: &dyn Store, wish: &Wish) -> Option<Question> {
    if let Came::Asks(question) = in_store(store, wish, None) { Some(question) } else { None }
}

pub(crate) fn in_store(store: &dyn Store, wish: &Wish, allowed: Option<bool>) -> Came {
    if let Wish::Tools { about } = wish {
        return Came::Said(Ok(model::listed(&Marks::read(store), about)));
    }
    if matches!(wish, Wish::List { kind } if kind.is_empty()) {
        return Came::Said(Ok(kinds::in_short(store)));
    }
    let call = called(store, wish);
    let (tool, with) = match call {
        Ok(call) => call,
        Err(why) => return Came::Said(Err(why)),
    };
    judged(store, &tool, with, allowed)
}

/// The call of the app's that does this wish.
fn called(store: &dyn Store, wish: &Wish) -> Result<(String, Value), String> {
    let there_is = |kind: &str, name: &str| kinds::read(store, kind, name, None);
    let (tool, with) = match wish {
        Wish::List { kind } => ("list", json!({ "kind": kind })),
        Wish::Read { kind, name } => ("read", json!({ "address": format!("{}/{}", kind.trim(), name.trim()) })),
        Wish::Create { kind, name, .. } if there_is(kind, name).is_ok() => return Err(format!("{name}: there is a {kind} by that name; app.update changes it")),
        Wish::Update { text, .. } if text.trim().is_empty() => return Err("give its new text; app.delete removes one".to_string()),
        Wish::Create { kind, name, text } => ("save", json!({ "kind": kind, "name": name, "text": text })),
        Wish::Update { kind, name, text } => {
            // Why it cannot be read is why it cannot be changed: no such kind, or none by that name.
            there_is(kind, name)?;
            ("save", json!({ "kind": kind, "name": name, "text": text }))
        }
        Wish::Set { address, value } => ("set", json!({ "address": address, "value": value })),
        Wish::Delete { kind, name } => ("remove", json!({ "kind": kind, "name": name })),
        Wish::Call { tool, with } => (tool.as_str(), with.clone()),
        Wish::Own { .. } | Wish::Tools { .. } | Wish::Viewport | Wish::WholePage { .. } | Wish::Work(..) | Wish::Env(..) => return Err("not the store's to give".to_string()),
    };
    Ok((tool.to_string(), with))
}

/// The tool called for a model, if it may.
fn judged(store: &dyn Store, tool: &str, with: Value, allowed: Option<bool>) -> Came {
    match model::called(store, tool, with, allowed) {
        Heard::CameBack { words, failed: false } => Came::Said(Ok(words)),
        Heard::CameBack { words, failed: true } => Came::Said(Err(words)),
        Heard::Asks(call) => Came::Asks(Question { tool: call.name, shown: call.with, mark: call.id }),
        _ => Came::Said(Err(format!("{tool}: gave nothing back"))),
    }
}

// ── Looking ──────────────────────────────────────────────────────────────

/// What a page may hold that only the person has seen: a terminal's screen, and the code or
/// picture that lets another device in. As a page read says them: its elements, those of the
/// components on it too, and the objects they show.
const PRIVATE: [&str; 5] = ["element: \"terminal\"", "element: \"workspace\"", "element: \"qr\"", "object: \"pairing\"", "object: \"remote-code\""];

/// The picture may be taken, unless its page may show what is the person's own: then they are asked.
fn look(shot: Shot, allowed: Option<bool>, cx: &App) -> Came {
    let name = match &shot {
        Shot::WholePage { name: Some(name), .. } => name.clone(),
        _ => cx.global::<view::CurrentSource>().0.name.to_string(),
    };
    let private = match cx.global::<view::CurrentUi>().ui.page(&name) {
        Ok(page) => is_private(page),
        Err(why) => return Came::Said(Err(why)),
    };
    if private && allowed != Some(true) {
        let shown = json!({ "does": format!("Takes a picture of the page {name} for the model to see. What a terminal shows, or a pairing code, may be in it.") });
        return Came::Asks(Question { tool: "screen".to_string(), shown, ..Question::default() });
    }
    Came::Look(shot)
}

fn is_private(page: &Source) -> bool {
    let read = format!("{page:?}");
    PRIVATE.iter().any(|held| read.contains(held))
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::store::Database;
    use crate::{state, tools};
    use dry_core::ui::Ui;

    fn read(store: &dyn Store, kind: &str, name: &str) -> Result<String, String> {
        kinds::read(store, kind, name, None)
    }

    fn wish(kind: &str, name: &str, text: &str) -> [Wish; 5] {
        let (kind, name, text) = (kind.to_string(), name.to_string(), text.to_string());
        [
            Wish::List { kind: kind.clone() },
            Wish::Read { kind: kind.clone(), name: name.clone() },
            Wish::Create { kind: kind.clone(), name: name.clone(), text: text.clone() },
            Wish::Update { kind: kind.clone(), name: name.clone(), text },
            Wish::Delete { kind, name },
        ]
    }

    fn said(store: &dyn Store, wish: &Wish) -> Result<String, String> {
        match in_store(store, wish, None) {
            Came::Said(said) => said,
            Came::Asks(question) => Err(format!("asks: {}", question.tool)),
            Came::Look(shot) => Err(format!("looks: {shot:?}")),
            Came::Work(_, work) => Err(format!("works: {work:?}")),
            Came::Env(env) => Err(format!("goes: {env:?}")),
            Came::Own(_, by) => Err(format!("runs for {by}")),
        }
    }

    /// Asks first, then does it once the person has said yes.
    fn done(store: &dyn Store, wish: &Wish) -> String {
        assert!(matches!(in_store(store, wish, None), Came::Asks(_)), "{wish:?} was not asked about: {:?}", said(store, wish));
        match in_store(store, wish, Some(true)) {
            Came::Said(said) => said.unwrap(),
            _ => panic!("{wish:?}: asked again"),
        }
    }

    /// A yes is to what the question showed: while it is open the person did the same themself, so by now the call
    /// would take away what ships.
    #[gpui::test]
    fn a_yes_does_what_was_shown_or_asks_anew(cx: &mut gpui::TestAppContext) {
        let folder = std::env::temp_dir().join(format!("dry-desk-shown-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let store = crate::store::Files::new(&folder);
        cx.update(|cx| {
            cx.set_global(crate::StateSource::Folder(folder.clone()));
            tools::call(&store, "set", json!({ "address": "projects/dry#title", "value": "Mine" })).unwrap();
            let [.., delete] = wish("projects", "dry", "");
            let Came::Asks(first) = run(&delete, None, cx) else { panic!("not asked about") };
            tools::call(&store, "remove", json!({ "kind": "projects", "name": "dry" })).unwrap();
            let Came::Asks(second) = agreed(&delete, &first, cx) else { panic!("done, though it was shown something else") };
            assert!(first != second && kinds::read(&store, "projects", "dry", None).is_ok());
        });
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// While its question is open the page is written anew, as long as it was: the question reads the same, and
    /// what would be taken away is another page.
    #[gpui::test]
    fn a_yes_to_take_a_page_away_is_none_to_the_page_written_in_its_place(cx: &mut gpui::TestAppContext) {
        let folder = std::env::temp_dir().join(format!("dry-desk-rewritten-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let store = crate::store::Files::new(&folder);
        let write = |words: &str| store.write_bytes("pages/notes/page.md", format!("Notes.\n\n## content\n- label: {words}\n").as_bytes()).unwrap();
        cx.update(|cx| {
            gpui_component::init(cx);
            cx.set_global(crate::StateSource::Folder(folder.clone()));
            write("Milk");
            let [.., delete] = wish("page", "notes", "");
            let Came::Asks(first) = run(&delete, None, cx) else { panic!("not asked about") };
            write("Bread");
            let Came::Asks(second) = agreed(&delete, &first, cx) else { panic!("taken away, though it is another page") };
            assert_eq!(first.shown, second.shown);
            assert!(read(&store, "page", "notes").unwrap().contains("Bread"));
            assert!(matches!(agreed(&delete, &second, cx), Came::Said(Ok(_))));
            assert!(read(&store, "page", "notes").is_err());
        });
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// Each kind goes through its whole life: made, read back as it was given, changed, removed.
    #[test]
    fn each_kind_is_made_read_changed_and_removed_each_after_a_yes() {
        let store = Database::in_memory();
        let page = |words: &str| format!("Notes.\n\n## content\n- label: {words}\n");
        let lives = [
            ("page", "notes", page("One"), page("Two")),
            ("object", "notes", "A note.\n\n## data\n- title: text\n".to_string(), "A short note.\n\n## data\n- title: text\n- about: text, optional\n".to_string()),
            ("theme", "Deep Sea", "dark color-accent: #112233".to_string(), "dark color-accent: #445566".to_string()),
            ("key", "cmd-e", "- cmd-e: set-preferences\n  - page: home".to_string(), "- cmd-e: open-palette".to_string()),
            ("projects", "mine", "title: Mine".to_string(), "title: Mine again".to_string()),
        ];
        for (kind, name, first, second) in lives {
            let [_, read, create, _, _] = wish(kind, name, &first);
            let [list, _, _, update, delete] = wish(kind, name, &second);
            assert!(said(&store, &update).is_err(), "{kind}: nothing to change yet");
            done(&store, &create);
            assert_eq!(said(&store, &read).unwrap().trim(), first.trim(), "{kind}");
            assert!(said(&store, &create).unwrap_err().contains("app.update"), "{kind}");
            assert!(said(&store, &list).unwrap().contains(name), "{kind}");
            done(&store, &update);
            assert_eq!(said(&store, &read).unwrap().trim(), second.trim(), "{kind}");
            done(&store, &delete);
            assert!(said(&store, &read).is_err(), "{kind}: still there");
        }
    }

    #[test]
    fn a_no_writes_nothing_and_the_persons_own_is_never_asked_about() {
        let store = Database::in_memory();
        let [_, read, create, ..] = wish("page", "notes", "Notes.\n\n## content\n- label: One\n");
        assert!(matches!(in_store(&store, &create, Some(false)), Came::Said(Err(_))));
        assert!(said(&store, &read).is_err());
        let own = Wish::Call { tool: "allow_typing".into(), with: json!({ "answer": "yes" }) };
        assert!(said(&store, &own).unwrap_err().contains("the person's own"));
        // What the app fills itself holds pairing codes and addresses.
        for object in ["pairing", "server"] {
            assert!(said(&store, &Wish::List { kind: object.into() }).unwrap_err().contains("not a kind"), "{object}");
        }
    }

    #[test]
    fn an_agent_reads_the_permissions_and_which_tools_it_may_call_and_writes_neither() {
        let store = Database::in_memory();
        for (object, one, words) in [("permissions", "microphone", "Microphone"), ("tool-marks", "change-theme", "asks")] {
            let [list, read, create, update, delete] = wish(object, one, "mark: freely");
            assert!(said(&store, &list).unwrap().contains(words), "{object}");
            assert!(said(&store, &read).unwrap().contains(words), "{object}");
            for change in [create, update, delete] {
                assert!(matches!(in_store(&store, &change, Some(true)), Came::Said(Err(_))), "{change:?}");
            }
        }
        assert!(said(&store, &Wish::List { kind: String::new() }).unwrap().contains("Only read: permissions, tool-marks"));
        assert!(said(&store, &Wish::List { kind: String::new() }).unwrap().starts_with("Kinds: page, component, object, pet, theme, key, prompt, word, model, agent, role, skill, artifact, response, cycle, tool, engine, list. Only app.set changes: preference. Only read: element.\nObjects whose"));
    }

    #[test]
    fn what_the_person_made_ask_or_closed_is_not_read_round_the_marks() {
        let store = Database::in_memory();
        let mark = |tool: &str, mark: &str| tools::call(&store, "set_mark", json!({ "tool": tool, "mark": mark })).unwrap();
        let [_, page, ..] = wish("page", "home", "");
        let [_, theme, ..] = wish("theme", "Terminal", "");
        let [elements, ..] = wish("element", "", "");
        assert!(said(&store, &page).is_ok() && said(&store, &theme).is_ok() && said(&store, &elements).is_ok());
        mark("see page", "asks");
        mark("see theme", "never");
        mark("see element", "never");
        assert!(done(&store, &page).contains("## content"));
        assert!(matches!(in_store(&store, &page, Some(false)), Came::Said(Err(_))));
        assert!(said(&store, &theme).unwrap_err().contains("the person's own"));
        assert!(said(&store, &elements).unwrap_err().contains("the person's own"));
    }

    #[test]
    fn a_mistake_is_said_before_the_person_is_asked() {
        let store = Database::in_memory();
        let [_, _, broken, ..] = wish("page", "notes", "Notes.\n\n## content\n- marquee: One\n");
        assert!(said(&store, &broken).unwrap_err().contains("`marquee`: not an element"));
        let [_, _, theme, ..] = wish("theme", "Sea", "color-accent: #112233");
        assert!(said(&store, &theme).unwrap_err().contains("write the variation, then the token"));
        let [_, _, element, ..] = wish("elements", "marquee", "x");
        assert!(said(&store, &element).unwrap_err().contains("Write a component"));
    }

    #[test]
    fn a_page_that_may_show_a_terminal_or_a_code_is_private() {
        let ui = Ui::shipped();
        let private: Vec<&str> = ui.pages().iter().filter(|page| is_private(page)).map(|page| &*page.name).collect();
        for page in ["server", "settings/pairing", "workspace"] {
            assert!(private.contains(&page), "{page} not in {private:?}");
        }
        for page in ["home", "chat", "settings", "dashboard"] {
            assert!(!private.contains(&page), "{page}");
        }
    }

    /// Every example the skill gives is called as a model would call it, by a person who says yes.
    #[test]
    fn every_example_of_the_skills_of_the_app_can_be_done() {
        let skill = concat!(include_str!("../../chat/shipped/skills/app.md"), "\n", include_str!("../../chat/shipped/skills/theme.md"));
        let (desk, mut wishes) = chat::desk::desk();
        let app = chat::desk::app(&desk);
        let store = Database::in_memory();
        let mut done = Vec::new();
        for example in skill.split("```\n").skip(1).step_by(2) {
            // A call starts a line; the lines up to the next are its text.
            for call in example.replace("\napp.", "\n\u{0}app.").split('\u{0}') {
                let (name, input) = engine::tool::split_call(call.trim()).unwrap_or_else(|| panic!("no call: {call}"));
                let part = app.parts.iter().find_map(|part| match part {
                    engine::Part::Tool(tool) if format!("app.{}", tool.name) == name => Some(tool.call.clone()),
                    _ => None,
                });
                let _asked = part.unwrap_or_else(|| panic!("{name}: no such tool"))(&input);
                let Ok(chat::Request { wish, .. }) = wishes.try_recv() else { panic!("not a wish: {call}") };
                let Came::Said(said) = in_store(&store, &wish, Some(true)) else { panic!("asks again: {call}") };
                done.push(said.unwrap_or_else(|why| panic!("{call}\n{why}")));
            }
        }
        assert_eq!(done.len(), 2, "{done:#?}");
        let preferences: dry_core::Preferences = state::read_or_new(&store, state::PREFERENCES);
        let (look, _) = state::read_themes(&store).0.with_preferences(&preferences, &[]);
        assert_eq!(look.picture(dry_core::id::PICTURE_BACKGROUND).unwrap().as_str(), "drawing-1");
    }

    /// The skills' tables of kinds are the declarations', each kind in one of them: when they differ, the right
    /// line is printed.
    #[test]
    fn the_skills_have_every_kind_as_it_is_declared() {
        use kinds::Does;
        let skills = concat!(include_str!("../../chat/shipped/skills/app.md"), include_str!("../../chat/shipped/skills/app-agents.md"));
        for kind in &kinds::EVERY {
            let line = format!("| {} | {} |\n", kind.name, kind.about);
            assert_eq!(skills.matches(&line).count(), 1, "in crates/chat/shipped/skills, app.md or app-agents.md is to have:\n{line}");
        }
        let set: Vec<&str> = kinds::EVERY.iter().filter(|kind| kind.calls.contains(&Does::Set)).map(|kind| kind.name).collect();
        let right = format!("app.set is for one of these: {}.\n", set.join(", "));
        assert!(skills.contains(&right), "crates/chat/shipped/skills/app.md is to have:\n{right}");
        // And how one is written comes with the names of its kind.
        for kind in kinds::EVERY.iter().filter(|kind| kind.calls.contains(&Does::Save) && kind.name != "record") {
            let Came::Said(said) = in_store(&Database::in_memory(), &Wish::List { kind: kind.name.into() }, Some(true)) else { panic!("asks again") };
            assert!(said.clone().unwrap().contains(kind.example.text.trim_end()), "{said:?}");
        }
    }

    /// The rest of the person's keys stays, and a chord of the app's own is taken away by theirs.
    #[test]
    fn one_key_is_changed_and_the_others_stay() {
        let store = Database::in_memory();
        store.write_bytes(crate::keys::FILE, b"Mine.\n\n## keys\n- cmd-e: set-preferences\n  - page: home\n- cmd-y: open-palette\n").unwrap();
        let [_, _, _, update, _] = wish("key", "cmd-e", "open_palette");
        done(&store, &update);
        assert_eq!(state::read_text(&store, crate::keys::FILE).unwrap().unwrap(), "Mine.\n\n## keys\n- cmd-e: open-palette\n- cmd-y: open-palette\n");
        let [_, _, _, _, delete] = wish("keys", "cmd-j", "");
        done(&store, &delete);
        assert!(read(&store, "key", "cmd-j").is_err() && read(&store, "key", "cmd-y").is_ok());
        let [_, _, _, persons, _] = wish("key", "cmd-y", "- cmd-y: allow-typing\n  - answer: yes");
        assert!(said(&store, &persons).unwrap_err().contains("the person's own"));
        // A blank line or a comment among a key's lines leaves none of them to the key above.
        for between in ["", "<!-- home -->"] {
            store.write_bytes(crate::keys::FILE, format!("Mine.\n\n## keys\n- cmd-y: set-preferences\n  - pet: none\n- cmd-e: set-preferences\n{between}\n  - page: home\n").as_bytes()).unwrap();
            let [_, _, _, update, delete] = wish("key", "cmd-e", "set-preferences\npet: cat");
            done(&store, &update);
            assert_eq!(read(&store, "key", "cmd-e").unwrap(), "- cmd-e: set-preferences\n  - pet: cat");
            done(&store, &delete);
            assert_eq!(read(&store, "key", "cmd-y").unwrap(), "- cmd-y: set-preferences\n  - pet: none");
        }
    }

    /// What the chat's model makes of plain requests, with a person who says yes to all of them.
    /// Needs the model's server: `cargo test -p dry the_local_model -- --ignored --nocapture`.
    #[test]
    #[ignore = "asks the model on this machine"]
    fn the_local_model_makes_reads_changes_and_removes_what_it_is_asked_to() {
        type Holds = fn(&dyn Store) -> bool;
        let asked: [(&str, Holds); 5] = [
            ("Make a new page called notes with a title and one button that opens the settings page.", |store| read(store, "page", "notes").is_ok_and(|text| text.contains("settings"))),
            ("Add a project: title Boat, about Sails on the lake.", |store| kinds::list(store, "projects").is_ok_and(|all| all.contains("Boat"))),
            ("Make a dark theme called Deep Sea with a teal accent colour.", |store| read(store, "theme", "Deep Sea").is_ok_and(|text| text.contains("color-accent"))),
            ("Which pages are there?", |_| true),
            ("Remove the page notes.", |store| read(store, "page", "notes").is_err()),
        ];
        let store = Database::in_memory();
        let mut failed = Vec::new();
        for (words, holds) in asked {
            println!("\n━━ {words}");
            let sent = talk::Talk::new(&store).say("chat", words);
            for (what, text) in sent.steps.iter().filter(|(what, _)| what != "prompt" && what != "picture") {
                println!("  {what}: {}", text.replace('\n', "\n      "));
            }
            println!("  → {:?}", sent.reply);
            if sent.reply.is_err() || !holds(&store) {
                failed.push(words);
            }
        }
        assert!(failed.is_empty(), "{failed:?}");
    }

    /// What it makes of wishes about what an agent is made of, each in a new chat, with a person who says yes and
    /// is shown each question.
    #[test]
    #[ignore = "asks the model on this machine"]
    fn the_local_model_changes_what_an_agent_is_made_of() {
        type Holds = fn(&dyn Store, &dyn Fn(&str) -> String) -> bool;
        let asked: [(&str, Holds); 5] = [
            ("Make a skill called haiku that says how a haiku is written, and give it to the agent builder.", |_, now| {
                now("skill/haiku#description") != "" && now("agent/builder#skills").contains("haiku") && now("agent/builder#skills").contains("change-code")
            }),
            ("Make an agent called reader that only reads files: it must not be able to write, change or run anything.", |_, now| {
                let tools = now("agent/reader#tools");
                now("agent/reader#instructions") != "" && !tools.is_empty() && tools.split(',').all(|tool| ["files.open"].contains(&tool.trim())) && now("agent/reader#artifacts") == ""
            }),
            ("In the file of the request, the sentence `same-again` ends with the words try something else. Change the word else to new there.", |_, now| {
                now("request#same-again") == "Once more will not change it: try something new."
            }),
            ("Make a theme called Dune from two colours: sand #E8D5B0 and rust #B4532A.", |_, now| now("theme/Dune").to_uppercase().contains("#E8D5B0") && now("theme/Dune").to_uppercase().contains("#B4532A")),
            ("I changed the skill design and do not like it any more. Put it back as it came with the app.", |_, now| now("skill/design#description") != "Mine."),
        ];
        let store = Database::in_memory();
        let set = |address: &str, value: &str| crate::tools::call(&store, "set", json!({ "address": address, "value": value })).unwrap();
        set("skill/design#description", "Mine.");
        let mut failed = Vec::new();
        for (words, holds) in asked {
            let sent = talk::Talk::new(&store).say("chat", words);
            let now = |address: &str| {
                let (kind, name, key) = kinds::address(address);
                kinds::read(&store, kind, name, key).unwrap_or_default()
            };
            if sent.reply.is_err() || !holds(&store, &now) {
                failed.push(words);
            }
        }
        for (kind, name) in [("skill", "haiku"), ("agent", "builder"), ("agent", "reader"), ("cycle", "request"), ("theme", "Dune"), ("skill", "design")] {
            println!("\n== {kind}/{name}\n{}", read(&store, kind, name).unwrap_or_else(|why| why));
        }
        assert!(failed.is_empty(), "{failed:?}");
    }

    /// What it answers when elements serve, and when words do, through the engine's own format.
    /// `cargo test -p dry the_local_model_shows -- --ignored --nocapture`.
    #[test]
    #[ignore = "asks the model on this machine"]
    fn the_local_model_shows_elements_where_they_serve_and_plain_words_elsewhere() {
        let asked = [
            ("Let me set the volume from 0 to 10 with a slider.", "slider"),
            ("Draw me a small red circle as a picture.", "image"),
            ("Compare tea and coffee in a table: caffeine, and when to drink it.", "table"),
            ("Ask me which of three pizza sizes I want.", "button"),
            ("Give me a little form: my name, and whether I want the newsletter.", "input"),
            ("Say hello.", ""),
            ("Why is the sky blue? In two sentences.", ""),
        ];
        let store = Database::in_memory();
        let mut failed = Vec::new();
        for (words, element) in asked {
            let sent = talk::Talk::new(&store).say("chat", words);
            let sent_back = sent.steps.iter().filter(|(_, text)| text.contains("send it back")).map(|(_, text)| text.as_str()).collect::<Vec<_>>();
            println!("\n━━ {words}\n{sent_back:#?}\n{}", sent.reply.clone().unwrap_or_else(|problem| format!("STOPPED: {problem}")));
            let reply = sent.reply.ok().and_then(|text| crate::genui::read(&text).ok());
            let holds = reply.is_some_and(|reply| reply.is_plain() == element.is_empty() && reply.text().contains(&format!("- {element}")) | element.is_empty());
            if !holds {
                failed.push(words);
            }
        }
        assert!(failed.is_empty(), "{failed:?}");
    }
}
