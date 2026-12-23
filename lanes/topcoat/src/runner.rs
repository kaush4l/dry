//! The runner: one task per instance that is in use, for as long as the kernel runs.
//!
//! It is the only thing that writes the engine's history. Words reach it through its inbox;
//! what it writes goes out on its broadcast, always after it is in the file. So the history
//! is the truth and the runner holds nothing that a restart could lose: what it was doing
//! is read back from the file (`history::unfinished`).
//!
//!   person ──say/stop──► inbox ──► runner ──append──► history file
//!                                      └──broadcast──► every open page (server-sent events)

use std::sync::Arc;

use tokio::sync::{broadcast, mpsc};

use crate::engine::{Engine, Response};
use crate::history::{Entry, Kind};
use crate::kernel::Kernel;

/// A task asks the model at most this many times, then fails: a model that never says it is done.
const MOST_STEPS: usize = 50;

/// What the person can send an engine.
pub enum Command {
    /// Words. While idle they start a task; while it works they steer it.
    Say(String),
    /// Stop the task. An answer the model is still writing is dropped.
    Stop,
}

/// The handle the pages hold: cheap to clone, every clone speaks to the same task.
#[derive(Clone)]
pub struct Runner {
    inbox: mpsc::UnboundedSender<Command>,
    events: broadcast::Sender<Entry>,
}

impl Runner {
    /// Starts the task of instance `name`, made from the template `engine`. `resume`: the history
    /// says a task was going when the kernel stopped.
    pub fn spawn(name: &str, engine: &str, kernel: Arc<Kernel>, resume: bool) -> Runner {
        let (inbox, receiver) = mpsc::unbounded_channel();
        let (events, _) = broadcast::channel(256);
        let actor = Actor { name: name.to_string(), engine: engine.to_string(), kernel, inbox: receiver, events: events.clone() };
        tokio::spawn(actor.run(resume));
        Runner { inbox, events }
    }

    pub fn say(&self, words: &str) {
        let _ = self.inbox.send(Command::Say(words.to_string()));
    }

    pub fn stop(&self) {
        let _ = self.inbox.send(Command::Stop);
    }

    /// Every entry written from now on.
    pub fn subscribe(&self) -> broadcast::Receiver<Entry> {
        self.events.subscribe()
    }
}

struct Actor {
    /// The instance: its history's name.
    name: String,
    /// Its template's name.
    engine: String,
    kernel: Arc<Kernel>,
    inbox: mpsc::UnboundedReceiver<Command>,
    events: broadcast::Sender<Entry>,
}

impl Actor {
    /// Waits for words; each one starts a task, which runs until it is done, stopped or failed.
    async fn run(mut self, resume: bool) {
        if resume {
            self.work().await;
        }
        while let Some(command) = self.inbox.recv().await {
            match command {
                Command::Say(words) => {
                    if self.record(Kind::User, &words).is_ok() {
                        self.work().await;
                    }
                }
                Command::Stop => {} // nothing is going
            }
        }
    }

    /// Writes an entry, then tells whoever listens. Never the other way round.
    fn record(&self, kind: Kind, text: &str) -> Result<Entry, String> {
        let entry = self.kernel.store.append(&self.name, kind, text)?;
        let _ = self.events.send(entry.clone()); // nobody listening is fine
        Ok(entry)
    }

    /// One task: steps until one says it is over.
    async fn work(&mut self) {
        for _ in 0..MOST_STEPS {
            match self.step().await {
                Ok(true) => continue,
                Ok(false) => return,
                Err(why) => {
                    let _ = self.record(Kind::Failed, &why);
                    return;
                }
            }
        }
        let _ = self.record(Kind::Failed, &format!("The task took more than {MOST_STEPS} steps, so it was stopped."));
    }

    /// One step: hear what came in, make the engine from what is kept, ask the model once.
    /// `Ok(true)`: the task goes on.
    async fn step(&mut self) -> Result<bool, String> {
        // Words that came between two steps.
        while let Ok(command) = self.inbox.try_recv() {
            match command {
                Command::Say(words) => _ = self.record(Kind::Steer, &words)?,
                Command::Stop => {
                    self.record(Kind::Stopped, "Stopped between two steps.")?;
                    return Ok(false);
                }
            }
        }

        // Made new for this step, from the template and the history as they are now.
        let template = self.kernel.reader.read(&self.engine)?;
        let engine = Engine::new(template, Response::say_and_done(), self.kernel.inference.clone());
        let prompt = engine.prompt(&self.kernel.store.read(&self.name)?);
        self.record(Kind::Asking, &format!("the model, with {} messages", prompt.len() - 1))?;

        // While the model answers, the inbox is still read: words steer, stop ends it at once.
        let asking = engine.ask(prompt);
        tokio::pin!(asking);
        let mut steered = false;
        let (words, answer) = loop {
            tokio::select! {
                result = &mut asking => break result?,
                command = self.inbox.recv() => match command {
                    Some(Command::Say(words)) => {
                        self.record(Kind::Steer, &words)?;
                        steered = true;
                    }
                    Some(Command::Stop) | None => {
                        self.record(Kind::Stopped, "Stopped while the model was answering; its answer is dropped.")?;
                        return Ok(false);
                    }
                },
            }
        };
        self.record(Kind::Model, &words)?;
        let answer = answer?;
        // Words that came while it answered have not been heard yet: the model must hear them first.
        if answer.done && !steered {
            self.record(Kind::Done, &answer.say)?;
            return Ok(false);
        }
        Ok(true)
    }
}
