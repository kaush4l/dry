//! The app's side: a plug that runs, and is asked one thing at a time.

use std::io::{BufReader, BufWriter};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::{Frame, Options, Words, read, write};

/// The longest a model may take to be read into memory, and to say anything while it works.
const LOADS: Duration = Duration::from_secs(120);
const WORKS: Duration = Duration::from_secs(60);
/// How long it may take to end by itself.
const ENDS: Duration = Duration::from_secs(5);

/// Why it did not do what it was asked.
#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    /// The model said so, and can be asked again.
    Failed(String),
    /// The program is of no use any more: it ended, wrote what is no message, or hangs.
    Gone(String),
}

impl Problem {
    pub fn why(&self) -> &str {
        match self {
            Problem::Failed(why) | Problem::Gone(why) => why,
        }
    }
}

/// A plug that is ready. Dropped, it ends, and its memory is free.
pub struct Program {
    child: Child,
    /// None: its input was closed.
    to: Option<BufWriter<ChildStdin>>,
    from: Receiver<Result<Frame, String>>,
    rate: usize,
    /// The number of the last `say`.
    last: u64,
}

impl Program {
    /// Run it, the program first and then its arguments, and wait until its model is loaded.
    pub fn start(words: &[String]) -> Result<Program, Problem> {
        let [program, arguments @ ..] = words else { return Err(Problem::Gone("no program is named".into())) };
        // (What it writes for people goes where the app's own notes go.)
        let mut child = Command::new(program).args(arguments).arg("serve").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn().map_err(|why| Problem::Gone(format!("{program}: {why}")))?;
        let (tell, from) = channel();
        let (to, out) = (child.stdin.take().map(BufWriter::new), child.stdout.take());
        std::thread::spawn(move || {
            let Some(mut out) = out.map(BufReader::new) else { return };
            loop {
                let frame = match read(&mut out) {
                    Ok(Some(frame)) => Ok(frame),
                    Ok(None) => return,
                    Err(why) => Err(why.to_string()),
                };
                let is_last = frame.is_err();
                if tell.send(frame).is_err() || is_last {
                    return;
                }
            }
        });
        let mut program = Program { child, to, from, rate: 0, last: 0 };
        let ready = program.next(LOADS)?;
        program.rate = ready.says["rate"].as_u64().filter(|rate| ready.says["is"] == "ready" && (1_000..=192_000).contains(rate)).ok_or_else(|| Problem::Gone(format!("it is not ready, but said {}", ready.says)))? as usize;
        Ok(program)
    }

    /// Samples a second: of the sound it takes, or gives.
    pub fn rate(&self) -> usize {
        self.rate
    }

    /// Someone begins to speak.
    pub fn begin(&mut self, options: &Options) -> Result<(), Problem> {
        self.ask(json!({ "do": "begin", "options": options }), &[])
    }

    /// New sound; gives the words that came until now, and does not wait for more.
    pub fn sound(&mut self, sound: &[f32]) -> Result<Vec<Words>, Problem> {
        if !sound.is_empty() {
            self.ask(json!({ "do": "sound" }), sound)?;
        }
        let mut came = Vec::new();
        while let Ok(frame) = self.from.try_recv() {
            came.extend(words(&heard(frame)?));
        }
        Ok(came)
    }

    /// Nothing more is said: the last words.
    pub fn end(&mut self) -> Result<Vec<Words>, Problem> {
        self.ask(json!({ "do": "end" }), &[])?;
        let mut came = Vec::new();
        loop {
            let frame = self.next(WORKS)?;
            if frame.says["is"] == "done" {
                return Ok(came);
            }
            came.extend(words(&frame));
        }
    }

    /// Say this: `give` has each piece of its sound as soon as it is made, and says whether more is wanted.
    pub fn say(&mut self, words: &str, options: &Options, give: &mut dyn FnMut(Vec<f32>) -> bool) -> Result<(), Problem> {
        self.last += 1;
        let number = self.last;
        self.ask(json!({ "do": "say", "n": number, "words": words, "options": options }), &[])?;
        let mut is_wanted = true;
        loop {
            let frame = self.next(WORKS)?;
            if frame.says["is"] == "done" {
                return Ok(());
            }
            if is_wanted && !frame.sound.is_empty() && !give(frame.sound) {
                is_wanted = false;
                self.ask(json!({ "do": "stop", "n": number }), &[])?;
            }
        }
    }

    fn ask(&mut self, says: Value, sound: &[f32]) -> Result<(), Problem> {
        let to = self.to.as_mut().ok_or_else(|| Problem::Gone("it was ended".into()))?;
        // (Why it is gone was perhaps said before it went.)
        write(to, says, sound).map_err(|why| self.next(Duration::ZERO).err().unwrap_or_else(|| Problem::Gone(why.to_string())))
    }

    fn next(&mut self, longest: Duration) -> Result<Frame, Problem> {
        match self.from.recv_timeout(longest) {
            Ok(frame) => heard(frame),
            Err(RecvTimeoutError::Timeout) => Err(Problem::Gone(format!("it said nothing for {} seconds", longest.as_secs()))),
            Err(RecvTimeoutError::Disconnected) => Err(Problem::Gone("it ended by itself".into())),
        }
    }
}

fn heard(frame: Result<Frame, String>) -> Result<Frame, Problem> {
    let frame = frame.map_err(|why| Problem::Gone(format!("it wrote {why}")))?;
    if frame.says["is"] == "failed" {
        return Err(Problem::Failed(frame.says["why"].as_str().unwrap_or("it did not say why").to_string()));
    }
    Ok(frame)
}

fn words(frame: &Frame) -> Option<Words> {
    let says = &frame.says;
    (says["is"] == "words").then(|| Words { words: says["words"].as_str().unwrap_or_default().to_string(), is_final: says["final"] == true })
}

impl Drop for Program {
    /// The end of its input asks it to end; one that does not is ended.
    fn drop(&mut self) {
        self.to = None;
        let asked = Instant::now();
        while asked.elapsed() < ENDS {
            if !matches!(self.child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
