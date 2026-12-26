//! The browser's worker: does the one slow thing an instance's run waits
//! for, and gives back what came of it, as `instances/worker.rs` does on
//! the desktop. It only does: what to do is decided in `instances::jobs`,
//! and what to make of the answer in `instances::heard`, the same code on
//! both.
//!
//! | the run waits for | on the desktop (`OnThisMachine`)         | in a browser (`InPage`) |
//! |-------------------|------------------------------------------|-----------------------|
//! | the model         | HTTP, on a background thread             | the page's `fetch`, awaited (`fetch.rs`) |
//! | its artifacts, shown to the model at each ask (`instances/seeing.rs`) | read from the folder on disk | read from the folder kept in the store |
//! | a file tool, `artifact` | in the folder on disk, `folders/<id>` | in the folder kept as one document, `folders/<id>/files.json`, in the store |
//! | a command (`run-command`), a list (`list-files`) | on this machine, in that folder; a command after asking | in the instance's own Linux kernel (`kernel.rs`), nobody asked |
//! | the terminal      | a shell in that folder, after asking     | absent, and the model is told so |
//! | the app's own tools (`app-tools`, `app-call`, `app.<tool>`) | the app's tool table, by each tool's mark (`tools/model.rs`) | the same |
//!
//! The tools are one set on both (the core's tool table); the mode of the
//! instance says where they take effect: native there, embedded here.
//!
//! The folder is read from the store before a tool runs, and written back
//! after when the tool changed it; the store is saved with everything else
//! once the step is heard (`running.rs`).
//!
//! (Java: the desktop's `OnThisMachine` implements the `Worker` interface,
//! whose `work` blocks until the answer is there. A page cannot block, so
//! `InPage` has a `work` the caller awaits instead, and no interface.)

use std::rc::Rc;

use dry_core::engine::{Call, Folder, Heard, InMemory, MemoryFolder, Remembering, Want, declaration};

use web_sys::AbortSignal;

use super::{fetch, kernel};
use crate::instances::{Instance, Job, before, folder, growing, seeing};
use crate::store::{Saved, Store};

/// The document that holds an instance's folder, inside `folders/<id>`.
const FILES: &str = "files.json";

/// The browser's worker: the model is asked with `fetch`, and the tools
/// work on each instance's folder kept in the store.
pub struct InPage {
    pub store: Rc<Saved>,
}

impl InPage {
    /// Do one job. `Ok` is what the run should hear; `Err` is why nothing
    /// came back, in a sentence. `stop` cuts off a model call. A file tool
    /// is done before anything could stop it.
    pub async fn work(&self, job: &Job, stop: &AbortSignal) -> Result<Heard, String> {
        match &job.waits_for {
            Want::Model(plain) => {
                // What is sent is decided here, just before it goes: the plain
                // request, or the one that ends with the instance's artifacts
                // as its kept folder has them now.
                let request = seeing::asked(self.store.as_ref(), job, plain)?;
                let reply = fetch::send(&job.agent.endpoint, &request, stop, &mut |so_far| growing::keep(&job.id, so_far)).await?;
                Ok(Heard::Replied { status: reply.status, body: reply.body })
            }
            // A call of the app's own tools: the app does it, by the tool's
            // mark, asking the person first where it asks (`tools/model.rs`),
            // exactly as on a computer.
            Want::Tool(call) if dry_core::engine::app::is_one(&call.name) => match crate::tools::model::work(self.store.as_ref(), &job.agent, &job.run, call, &job.id, &Default::default()) {
                Some(heard) => Ok(heard),
                None => self.tool(&job.id, call),
            },
            Want::Tool(call) if kernel::does(&call.name) => self.in_kernel(&job.id, call, stop).await,
            Want::Tool(call) => self.tool(&job.id, call),
            Want::Person(_) | Want::Nothing => Err(format!("{}: the run waits for the person, so there is nothing to do in the background", job.id)),
        }
    }

    /// Run a tool that needs only files on the instance's kept folder (a
    /// file tool, or `artifact`), and keep the folder again when the tool
    /// changed it. The tools are the tool table's, so one added there that
    /// the kernel does not do is done here. What a file was before its first
    /// change is kept first (`instances/before.rs`).
    fn tool(&self, id: &str, call: &Call) -> Result<Heard, String> {
        let store = self.store.as_ref();
        let as_kept = kept_folder(store, id)?;
        let mut files = as_kept.clone();
        let mut originals = InMemory { known: before::known(store, id)?, ..InMemory::default() };
        let came = declaration::toolbox(crate::host::MODE).run(call, &mut Remembering::new(&mut files, &mut originals));
        for (path, original) in &originals.new {
            before::keep(store, id, path, original)?;
        }
        if files != as_kept {
            let bytes = serde_json::to_vec_pretty(&files).map_err(|problem| format!("{id}: its folder could not be written as JSON: {problem}"))?;
            store.write_bytes(&files_document(id), &bytes)?;
        }
        Ok(came)
    }
}

/// An instance's folder as kept in the store; empty before its first file.
impl InPage {
    /// A tool the instance's kernel does (`kernel.rs`): the kept folder
    /// goes into the kernel, and comes back as the tool left it. When the
    /// kernel cannot be reached, the model is told, and the run goes on.
    async fn in_kernel(&self, id: &str, call: &Call, stop: &AbortSignal) -> Result<Heard, String> {
        let store = self.store.as_ref();
        let as_kept = kept_folder(store, id)?;
        let (came, files) = match kernel::run(id, &as_kept, call, stop).await {
            Ok(came) => came,
            Err(why) => return Ok(Heard::CameBack { words: why, failed: true }),
        };
        if files != as_kept {
            let bytes = serde_json::to_vec_pretty(&files).map_err(|problem| format!("{id}: its folder could not be written as JSON: {problem}"))?;
            store.write_bytes(&files_document(id), &bytes)?;
        }
        Ok(came)
    }
}

pub fn kept_folder(store: &dyn Store, id: &str) -> Result<MemoryFolder, String> {
    let document = files_document(id);
    let Some(bytes) = store.read_bytes(&document)? else {
        return Ok(MemoryFolder::default());
    };
    serde_json::from_slice(&bytes).map_err(|problem| format!("{document}: {problem}"))
}

/// The folder of an instance, for a reader who needs only its files.
pub fn files_of(store: &dyn Store, instance: &Instance) -> Result<Box<dyn Folder>, String> {
    Ok(Box::new(kept_folder(store, &instance.id)?))
}

/// As `files_of`, for one who only looks (`instances/seeing.rs`). Always
/// some folder here: one kept in the store is made by nobody, and an
/// instance with no file yet has an empty one. (The desktop's may be `None`.)
pub fn files_to_look_at(store: &dyn Store, instance: &Instance) -> Result<Option<Box<dyn Folder>>, String> {
    files_of(store, instance).map(Some)
}

/// Where an instance's folder is kept: `folders/helper-1/files.json`.
fn files_document(id: &str) -> String {
    format!("{}/{FILES}", folder(id))
}

// Tests in a real browser (headless Chrome, `cargo test-browser`).
#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::offered;
    use crate::instances::{ENGINE, read, start};
    use crate::store::Database;
    use serde_json::json;
    use wasm_bindgen_test::wasm_bindgen_test;
    use web_sys::AbortController;

    /// A stop nobody sets.
    fn no_stop() -> AbortSignal {
        AbortController::new().unwrap().signal()
    }

    /// A page whose store has the endpoint `local` and one instance, `helper-1`.
    fn page() -> InPage {
        let store = Saved::new(Database::in_memory());
        store.write_bytes("models/local.md", b"Here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:1/v1\n- model: small\n").unwrap();
        start(&store, ENGINE, None, &offered()).unwrap();
        InPage { store: Rc::new(store) }
    }

    fn job(page: &InPage, waits_for: Want) -> Job {
        let whole = read(page.store.as_ref(), "helper-1").unwrap();
        Job { id: "helper-1".into(), agent: whole.instance.agent.unwrap(), run: whole.run, waits_for }
    }

    #[wasm_bindgen_test]
    async fn a_file_written_by_a_tool_is_kept_in_the_store() {
        let page = page();
        let write = Call { id: "a".into(), name: "write".into(), with: json!({ "path": "hello.txt", "text": "hello" }) };
        let came = page.work(&job(&page, Want::Tool(write)), &no_stop()).await;
        assert!(matches!(came, Ok(Heard::CameBack { failed: false, .. })), "{came:?}");
        let files = kept_folder(page.store.as_ref(), "helper-1").unwrap();
        assert_eq!(files.files.get("hello.txt").map(String::as_str), Some("hello"));
        // It was not there before, and that is kept.
        assert_eq!(before::known(page.store.as_ref(), "helper-1").unwrap(), ["hello.txt"]);
    }

    #[wasm_bindgen_test]
    fn a_page_offers_the_tool_tables_tools_for_a_kernel_of_its_own_and_none_asks() {
        use dry_core::engine::declaration;
        use dry_core::machine::Mode;
        let cards = offered();
        assert_eq!(cards, declaration::cards(Mode::Embedded));
        let names: Vec<&str> = cards.iter().map(|card| card.name.as_str()).collect();
        assert_eq!(names, ["read", "write", "edit", "list-files", "run-command", "artifact", "app-tools", "app-call"]);
        assert!(cards.iter().all(|card| !card.asks), "a kernel of its own reaches nothing outside, so nobody is asked");
        assert!(kernel::does("list-files") && kernel::does("run-command") && !kernel::does("read"));
        // An instance started in a page is embedded, and lacks only the terminal.
        let page = page();
        let whole = read(page.store.as_ref(), "helper-1").unwrap();
        assert_eq!(whole.instance.mode, Mode::Embedded);
        assert_eq!(whole.shown().instance.lacks, ["terminal"]);
    }

    #[wasm_bindgen_test]
    async fn an_artifact_made_by_the_tool_is_kept_in_the_instances_folder() {
        let page = page();
        let make = Call { id: "a".into(), name: "artifact".into(), with: json!({ "name": "plan", "text": "1. read" }) };
        let came = page.work(&job(&page, Want::Tool(make)), &no_stop()).await;
        assert_eq!(came, Ok(Heard::CameBack { words: "Saved the artifact plan (7 characters).".into(), failed: false }));
        let files = kept_folder(page.store.as_ref(), "helper-1").unwrap();
        assert_eq!(files.files.get("artifacts/plan.md").map(String::as_str), Some("1. read"));
    }

    /// Step 3 in a page: the artifact tool keeps the text in the store's
    /// folder, and the model is asked with it, the request written by the
    /// sealed file the browser runs. What the run waits for stays plain.
    #[wasm_bindgen_test]
    async fn the_model_is_asked_with_the_artifacts_kept_in_the_pages_store() {
        use crate::instances::{Steer, all, jobs, steer};
        let page = page();
        let store = page.store.as_ref();
        for (name, text) in [("plan", "1. read\n2. answer"), ("now", "kind: clock")] {
            let make = Call { id: "a".into(), name: "artifact".into(), with: json!({ "name": name, "text": text }) };
            let came = page.work(&job(&page, Want::Tool(make)), &no_stop()).await;
            assert!(matches!(came, Ok(Heard::CameBack { failed: false, .. })), "{came:?}");
        }
        steer(store, "helper-1", Steer::Say("What is step two?".into()), &offered()).unwrap();
        let asks = jobs(&all(store, &mut Vec::new()), &[]).start.remove(0);
        let Want::Model(plain) = &asks.waits_for else { panic!("{:?}", asks.waits_for) };
        assert!(!plain.body.to_string().contains("Your artifacts now"), "what the run waits for is the plain request");

        let sent = seeing::asked(store, &asks, plain).unwrap();
        let last = sent.body["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap().to_string();
        let shown = "What is step two?\n\nYour artifacts now:\n\n### plan (17 characters)\n\n1. read\n2. answer\n\n### now — the date and time now\n\n20";
        assert!(last.starts_with(shown), "{last}");
        assert!(last.contains(" UTC"), "the browser's clock names its zone: {last}");
        // With no artifact the request is the plain one, as before there were any.
        let remove = Call { id: "a".into(), name: "artifact".into(), with: json!({ "name": "plan", "text": "" }) };
        page.work(&job(&page, Want::Tool(remove.clone())), &no_stop()).await.unwrap();
        let remove = Call { with: json!({ "name": "now", "text": "" }), ..remove };
        page.work(&job(&page, Want::Tool(remove)), &no_stop()).await.unwrap();
        assert_eq!(seeing::asked(store, &asks, plain).as_ref(), Ok(plain));
    }

    /// Step 4 in a page: the open instance's artifacts are among what the
    /// page shows, read from the folder kept in the store.
    #[wasm_bindgen_test]
    async fn the_open_instances_artifacts_are_shown_from_the_pages_store() {
        let page = page();
        let store = page.store.as_ref();
        crate::tools::call(store, "set_preferences", json!({ "page": "instance", "instance": "helper-1" })).unwrap();
        assert!(crate::state::load(store, &[]).data.records("artifacts").is_empty(), "none yet");
        let make = Call { id: "a".into(), name: "artifact".into(), with: json!({ "name": "plan", "text": "- [ ] read" }) };
        page.work(&job(&page, Want::Tool(make)), &no_stop()).await.unwrap();
        let loaded = crate::state::load(store, &[]);
        let cards = loaded.data.records("artifacts");
        assert_eq!((cards.len(), &*cards[0].words("name"), &*cards[0].words("shows")), (1, "plan", "- [ ] read"));
        assert!(loaded.looking.is_some(), "and they are looked at again while its run goes on");
    }

    /// The app's own tools in a page, by the same marks as on a computer:
    /// one of the person's is refused, one that writes a file asks, an open
    /// one runs. What differs is only what a session is here: a shell in a
    /// Linux machine of its own, so starting one asks nobody, exactly as
    /// `run-command` asks nobody in a page.
    #[wasm_bindgen_test]
    async fn the_apps_tools_follow_the_same_marks_in_a_page_and_a_session_here_starts_with_no_question() {
        use dry_core::engine::Run;
        let page = page();
        let store = page.store.as_ref();
        let agent = start(store, "designer", None, &offered()).unwrap().instance.agent.unwrap();
        assert_eq!(agent.cards.iter().map(|card| card.name.as_str()).collect::<Vec<&str>>(), ["app-tools", "app-call"]);
        // One call a model makes, as the page's runner hands it to the worker.
        let made = |tool: &str, with: serde_json::Value| {
            let call = json!({ "id": "a", "type": "function", "function": { "name": "app-call", "arguments": json!({ "tool": tool, "with": with }).to_string() } });
            let reply = Heard::Replied { status: 200, body: json!({ "choices": [{ "finish_reason": "stop", "message": { "content": "", "tool_calls": [call] } }] }).to_string() };
            let run = agent.hear(&agent.hear(&Run::new("designer"), Heard::Said("Go".into())).unwrap(), reply).unwrap();
            let Want::Tool(call) = agent.want(&run) else { panic!("{:?}", agent.want(&run)) };
            Job { id: "designer-2".into(), agent: agent.clone(), run, waits_for: Want::Tool(call) }
        };
        let refused = page.work(&made("allow_typing", json!({ "answer": "yes" })), &no_stop()).await;
        assert!(matches!(&refused, Ok(Heard::CameBack { words, failed: true }) if words.starts_with("allow_typing: not called. It is the person's own to do")), "{refused:?}");
        let asked = page.work(&made("save_theme", json!({ "name": "Forest" })), &no_stop()).await;
        assert!(matches!(&asked, Ok(Heard::Asks(shown)) if shown.name == "save_theme" && shown.with["changes"][0] == "themes/forest/theme: new, 1 line"), "{asked:?}");
        assert!(crate::state::read_theme(store, "forest").is_none(), "nothing is kept before the yes");
        let ran = page.work(&made("set_preferences", json!({ "variation": "dark" })), &no_stop()).await;
        assert!(matches!(&ran, Ok(Heard::CameBack { words, failed: false }) if words.starts_with("showing dashboard in Default, dark")), "{ran:?}");
        // A session here is a shell in a Linux machine of its own: no question.
        let started = page.work(&made("start_session", json!({ "kind": "shell" })), &no_stop()).await;
        assert!(matches!(&started, Ok(Heard::CameBack { words, failed: false }) if words.starts_with("shell-1: its terminal opens")), "{started:?}");
        assert_eq!(crate::sessions::read(store, "shell-1").unwrap().mode, dry_core::machine::Mode::Embedded);
        // Stopping it still asks: that ends something.
        let stops = page.work(&made("stop_session", json!({ "id": "shell-1" })), &no_stop()).await;
        assert!(matches!(&stops, Ok(Heard::Asks(shown)) if shown.name == "stop_session"), "{stops:?}");
    }

    /// A yes in a page too is to the whole of what would be taken away, not to how many lines it has.
    #[wasm_bindgen_test]
    async fn a_yes_in_a_page_is_none_to_what_was_written_since() {
        use dry_core::engine::Run;
        let page = page();
        let store = page.store.as_ref();
        let agent = start(store, "designer", None, &offered()).unwrap().instance.agent.unwrap();
        let write = |words: &str| store.write_bytes("pages/notes/page.md", format!("## content\n- label: {words}\n").as_bytes()).unwrap();
        write("Milk");
        let call = json!({ "id": "a", "type": "function", "function": { "name": "app-call", "arguments": json!({ "tool": "remove", "with": { "kind": "page", "name": "notes" } }).to_string() } });
        let reply = Heard::Replied { status: 200, body: json!({ "choices": [{ "finish_reason": "stop", "message": { "content": "", "tool_calls": [call] } }] }).to_string() };
        let mut run = agent.hear(&agent.hear(&Run::new("designer"), Heard::Said("Go".into())).unwrap(), reply).unwrap();
        let does = |run: &Run| Job { id: "designer-2".into(), agent: agent.clone(), run: run.clone(), waits_for: agent.want(run) };
        let asked = page.work(&does(&run), &no_stop()).await.unwrap();
        run = agent.hear(&agent.hear(&run, asked).unwrap(), Heard::Allowed(true)).unwrap();
        write("Bread");
        let anew = page.work(&does(&run), &no_stop()).await.unwrap();
        assert!(matches!(anew, Heard::Asks(_)) && store.read_bytes("pages/notes/page.md").unwrap().is_some(), "{anew:?}");
        run = agent.hear(&agent.hear(&run, anew).unwrap(), Heard::Allowed(true)).unwrap();
        let done = page.work(&does(&run), &no_stop()).await.unwrap();
        assert!(matches!(done, Heard::CameBack { failed: false, .. }) && store.read_bytes("pages/notes/page.md").unwrap().is_none(), "{done:?}");
    }

    #[wasm_bindgen_test]
    async fn the_terminal_is_not_a_tool_of_a_page() {
        let page = page();
        let command = Call { id: "a".into(), name: "terminal".into(), with: json!({ "command": "ls" }) };
        let came = page.work(&job(&page, Want::Tool(command)), &no_stop()).await;
        assert_eq!(came, Ok(Heard::CameBack { words: "This host has no tool named terminal.".into(), failed: true }));
    }
}
