//! The kernel: what lives as long as the process. Made once in `main`, shared by every request.
//!
//! It holds the expensive or long-lived parts (readers, the model client), one runner per
//! instance in use, and the look every page shows. It holds no instance's state: that is in the
//! history files. An instance is one run of an engine's template: `helper-2` is the second
//! instance of `helper`, kept in `history/helper-2.md`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use tokio::sync::watch;

use crate::history::{HistoryStore, unfinished};
use crate::inference::Inference;
use crate::look::Look;
use crate::runner::Runner;
use crate::template::PromptReader;

pub struct Kernel {
    pub reader: Box<dyn PromptReader>,
    pub store: Box<dyn HistoryStore>,
    pub inference: Arc<dyn Inference>,
    /// Where the preferences are kept.
    pub state: PathBuf,
    runners: Mutex<HashMap<String, Runner>>,
    /// The look every page shows; a change reaches every open page.
    look: watch::Sender<Look>,
    /// Becomes true when the process is told to stop: every open event stream then ends,
    /// else the server would wait for them forever (they never end by themselves).
    closing: watch::Sender<bool>,
}

/// The engine an instance id was made from: `helper-2` → `helper`.
pub fn engine_of(id: &str) -> Option<&str> {
    let (engine, number) = id.rsplit_once('-')?;
    (!engine.is_empty() && number.parse::<u32>().is_ok()).then_some(engine)
}

impl Kernel {
    pub fn new(reader: Box<dyn PromptReader>, store: Box<dyn HistoryStore>, inference: Arc<dyn Inference>, state: PathBuf) -> Arc<Kernel> {
        let look = watch::Sender::new(Look::read(&state));
        let closing = watch::Sender::new(false);
        Arc::new(Kernel { reader, store, inference, state, runners: Mutex::new(HashMap::new()), look, closing })
    }

    pub fn close(&self) {
        self.closing.send_replace(true);
    }

    pub fn closing(&self) -> watch::Receiver<bool> {
        self.closing.subscribe()
    }

    pub fn look(&self) -> Look {
        self.look.borrow().clone()
    }

    /// Every look from now on, the current one first.
    pub fn looks(&self) -> watch::Receiver<Look> {
        self.look.subscribe()
    }

    /// Keeps the new look, then shows it on every open page.
    pub fn set_look(&self, look: Look) -> Result<(), String> {
        let look = look.checked();
        look.write(&self.state)?;
        self.look.send_replace(look);
        Ok(())
    }

    /// Makes a new instance of engine `engine`, and gives back its id.
    pub fn new_instance(&self, engine: &str) -> Result<String, String> {
        self.reader.read(engine)?;
        // Under the lock, so two clicks at once make two instances.
        let _runners = self.runners.lock().unwrap();
        let most = self.instances()?.iter().filter(|id| engine_of(id) == Some(engine)).filter_map(|id| id.rsplit_once('-')?.1.parse::<u32>().ok()).max();
        let id = format!("{engine}-{}", most.unwrap_or(0) + 1);
        self.store.create(&id)?;
        Ok(id)
    }

    /// Every instance there is, by id.
    pub fn instances(&self) -> Result<Vec<String>, String> {
        Ok(self.store.names()?.into_iter().filter(|id| engine_of(id).is_some()).collect())
    }

    /// The runner of instance `id`, started the first time it is asked for. An instance that was
    /// never made, or whose engine has no template, is an error: the id comes from a URL.
    pub fn runner(self: &Arc<Self>, id: &str) -> Result<Runner, String> {
        let engine = engine_of(id).ok_or_else(|| format!("{id}: not an instance"))?;
        self.reader.read(engine)?;
        if !self.instances()?.iter().any(|known| known == id) {
            return Err(format!("{id}: no such instance"));
        }
        let mut runners = self.runners.lock().unwrap();
        let runner = runners.entry(id.to_string()).or_insert_with(|| Runner::spawn(id, engine, self.clone(), false));
        Ok(runner.clone())
    }

    /// At start: every instance whose history ends in a task that never ended goes on with it.
    /// Gives back their ids.
    pub fn resume(self: &Arc<Self>) -> Result<Vec<String>, String> {
        let mut resumed = Vec::new();
        for id in self.instances()? {
            let Some(engine) = engine_of(&id) else { continue };
            if self.reader.read(engine).is_ok() && unfinished(&self.store.read(&id)?) {
                let runner = Runner::spawn(&id, engine, self.clone(), true);
                self.runners.lock().unwrap().insert(id.clone(), runner);
                resumed.push(id);
            }
        }
        Ok(resumed)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_instance_id_names_its_engine() {
        assert_eq!(super::engine_of("helper-2"), Some("helper"));
        assert_eq!(super::engine_of("chat-with-me-10"), Some("chat-with-me"));
        assert_eq!(super::engine_of("helper"), None);
        assert_eq!(super::engine_of("-3"), None);
    }

    use std::time::Duration;

    use super::*;
    use crate::history::{Kind, MarkdownHistory};
    use crate::inference::Scripted;
    use crate::template::MarkdownReader;

    /// A kernel over a fresh folder with one engine, `counter`, and this model.
    fn kernel(folder: &std::path::Path, model: Arc<Scripted>) -> Arc<Kernel> {
        std::fs::create_dir_all(folder.join("engines")).unwrap();
        std::fs::write(folder.join("engines/counter.md"), "Counts.\n\n## instructions\nCount to the end.\n").unwrap();
        Kernel::new(
            Box::new(MarkdownReader { folder: folder.join("engines") }),
            Box::new(MarkdownHistory { folder: folder.join("history") }),
            model,
            folder.join("state"),
        )
    }

    fn kinds(k: &Kernel) -> Vec<&'static str> {
        k.store.read("counter-1").unwrap().iter().map(|e| e.kind.as_str()).collect()
    }

    /// Waits until the history ends with `kind`, or fails after 5 s.
    async fn until_last(k: &Kernel, kind: Kind) {
        for _ in 0..500 {
            if k.store.read("counter-1").unwrap().last().is_some_and(|e| e.kind == kind) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("never ended with {}: {:?}", kind.as_str(), kinds(k));
    }

    #[tokio::test]
    async fn a_long_task_runs_until_the_model_is_done() {
        let folder = tempfile::tempdir().unwrap();
        let k = kernel(folder.path(), Arc::new(Scripted::counting(3, 0)));
        let id = k.new_instance("counter").unwrap();
        assert_eq!(id, "counter-1");
        let runner = k.runner(&id).unwrap();
        let mut live = runner.subscribe();
        runner.say("count");
        until_last(&k, Kind::Done).await;
        let first = live.recv().await.unwrap();
        assert_eq!((first.seq, first.kind), (1, Kind::User), "what is told was written first");
        assert_eq!(kinds(&k), ["user", "asking", "model", "asking", "model", "asking", "model", "done"]);
        assert!(k.runner("nobody").is_err() && k.runner("counter-9").is_err());
        assert_eq!(k.new_instance("counter").unwrap(), "counter-2", "a second instance, with a history of its own");
        assert!(k.store.read("counter-2").unwrap().is_empty());
    }

    #[tokio::test]
    async fn words_while_it_works_steer_the_next_step() {
        let folder = tempfile::tempdir().unwrap();
        let model = Arc::new(Scripted::counting(3, 150));
        let k = kernel(folder.path(), model.clone());
        let id = k.new_instance("counter").unwrap();
        assert_eq!(id, "counter-1");
        let runner = k.runner(&id).unwrap();
        runner.say("count");
        tokio::time::sleep(Duration::from_millis(50)).await; // the model is answering 1
        runner.say("count in tens");
        until_last(&k, Kind::Done).await;
        let prompts = model.prompts.lock().unwrap();
        assert!(!prompts[0].iter().any(|m| m.content.contains("tens")), "the first ask was already sent");
        assert!(prompts[1].iter().any(|m| m.content == "(while you work) count in tens"));
    }

    #[tokio::test]
    async fn stop_ends_the_task_while_the_model_answers() {
        let folder = tempfile::tempdir().unwrap();
        let k = kernel(folder.path(), Arc::new(Scripted::counting(8, 300)));
        let id = k.new_instance("counter").unwrap();
        assert_eq!(id, "counter-1");
        let runner = k.runner(&id).unwrap();
        runner.say("count");
        tokio::time::sleep(Duration::from_millis(50)).await;
        runner.stop();
        until_last(&k, Kind::Stopped).await;
        tokio::time::sleep(Duration::from_millis(400)).await; // the dropped answer arrives, and is not written
        assert_eq!(kinds(&k), ["user", "asking", "stopped"]);
    }

    #[tokio::test]
    async fn a_restart_goes_on_from_the_history() {
        let folder = tempfile::tempdir().unwrap();
        // The process ended after the model said 1 of 3: the file is all that is left.
        let store = MarkdownHistory { folder: folder.path().join("history") };
        store.append("counter-1", Kind::User, "count to 3").unwrap();
        store.append("counter-1", Kind::Asking, "the model, with 1 messages").unwrap();
        store.append("counter-1", Kind::Model, r#"{"say": "1", "done": "no"}"#).unwrap();

        let model = Arc::new(Scripted::new(&[r#"{"say": "2", "done": "no"}"#, r#"{"say": "3", "done": "yes"}"#], 0));
        let k = kernel(folder.path(), model.clone());
        assert_eq!(k.resume().unwrap(), vec!["counter-1"]);
        until_last(&k, Kind::Done).await;
        let first_ask = &model.prompts.lock().unwrap()[0];
        assert!(first_ask.iter().any(|m| m.content.contains("\"say\": \"1\"")), "it remembered from the file");
        assert_eq!(k.resume().unwrap(), Vec::<String>::new(), "nothing left to go on with");
    }
}
