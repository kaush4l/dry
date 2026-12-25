//! The model's side: what `main` of its program calls.
//!
//! | run as | |
//! |---|---|
//! | `your-program … about` | writes its model file, with the line that runs it, to be kept as `models/<name>.md` |
//! | `your-program … serve` | loads the model, says `ready`, and does what it is asked until its input ends |
//!
//! | it is asked | it answers |
//! |---|---|
//! | `{"do":"begin","options":{…}}`, `{"do":"sound","bytes":n}` | `{"is":"words","words":"…","final":false}`, as they come |
//! | `{"do":"end"}` | the last words, then `{"is":"done"}` |
//! | `{"do":"say","n":1,"words":"…","options":{…}}` | `{"is":"sound","bytes":n}`, as it is made, then `{"is":"done"}` |
//! | `{"do":"stop","n":1}` | nothing: `say` 1 ends early |
//! | (anything that fails) | `{"is":"failed","why":"…"}`, in place of `done` |

use std::io::{self, BufReader, Stdout};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};

use serde_json::{Value, json};

use crate::{Frame, Listens, Options, Speaks, Words, read, write};

/// Be a program that listens. `about` is its model file without the line `program`, `rate` the samples a second it
/// takes, and `load` reads the model: only when it is used.
pub fn listens<M: Listens>(about: &str, rate: usize, load: impl FnOnce() -> Result<M, String>) -> ExitCode {
    run(about, rate, load, |model, asked, out| {
        let mut waits = None;
        while let Some(Frame { says, mut sound }) = waits.take().or_else(|| asked.orders.recv().ok()) {
            let mut lost = Ok(());
            let mut tell = |words: Words| lost = write(out, json!({ "is": "words", "words": words.words, "final": words.is_final }), &[]);
            let done = match says["do"].as_str() {
                Some("begin") => model.begin(&options(&says)),
                Some("sound") => {
                    // What came while it worked is taken together.
                    while let Ok(next) = asked.orders.try_recv() {
                        if next.says["do"] != "sound" {
                            waits = Some(next);
                            break;
                        }
                        sound.extend(next.sound);
                    }
                    model.take(&sound, &mut tell)
                }
                Some("end") => model.end(&mut tell),
                _ => Err(format!("one that listens is not asked to {}", says["do"])),
            };
            lost?;
            match done {
                Ok(()) if says["do"] == "end" => write(out, json!({ "is": "done" }), &[])?,
                Ok(()) => {}
                Err(why) => write(out, json!({ "is": "failed", "why": why }), &[])?,
            }
        }
        Ok(())
    })
}

/// Be a program that speaks, at `rate` samples a second.
pub fn speaks<M: Speaks>(about: &str, rate: usize, load: impl FnOnce() -> Result<M, String>) -> ExitCode {
    run(about, rate, load, |model, asked, out| {
        while let Ok(Frame { says, .. }) = asked.orders.recv() {
            let number = says["n"].as_u64().unwrap_or(0);
            let mut lost = Ok(());
            let mut give = |sound: &[f32]| {
                if !sound.is_empty() && lost.is_ok() {
                    lost = write(out, json!({ "is": "sound" }), sound);
                }
                lost.is_ok() && asked.stopped.load(Ordering::Acquire) < number
            };
            let done = match says["do"].as_str() {
                Some("say") => model.say(says["words"].as_str().unwrap_or_default(), &options(&says), &mut give),
                _ => Err(format!("one that speaks is not asked to {}", says["do"])),
            };
            lost?;
            write(out, done.map_or_else(|why| json!({ "is": "failed", "why": why }), |()| json!({ "is": "done" })), &[])?;
        }
        Ok(())
    })
}

fn options(says: &Value) -> Options {
    says["options"].as_object().cloned().unwrap_or_default()
}

/// What it is asked, read beside the work, so that a stop is seen in the middle of it.
struct Asked {
    orders: Receiver<Frame>,
    /// Every `say` up to this one is wanted no more.
    stopped: Arc<AtomicU64>,
}

fn run<M>(about: &str, rate: usize, load: impl FnOnce() -> Result<M, String>, works: impl FnOnce(&mut M, &Asked, &mut Stdout) -> io::Result<()>) -> ExitCode {
    let mut arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.pop().as_deref() {
        Some("about") => {
            print!("{}", with_program(about, &arguments));
            ExitCode::SUCCESS
        }
        Some("serve") => serve(rate, load, works),
        _ => {
            eprintln!("about: writes the model file, to be kept as models/<name>.md\nserve: what the app runs");
            ExitCode::FAILURE
        }
    }
}

fn serve<M>(rate: usize, load: impl FnOnce() -> Result<M, String>, works: impl FnOnce(&mut M, &Asked, &mut Stdout) -> io::Result<()>) -> ExitCode {
    let mut out = io::stdout();
    let mut model = match load() {
        Ok(model) => model,
        Err(why) => {
            let _ = write(&mut out, json!({ "is": "failed", "why": why }), &[]);
            return ExitCode::FAILURE;
        }
    };
    let stopped = Arc::new(AtomicU64::new(0));
    let (tell, orders) = channel();
    let stops = stopped.clone();
    std::thread::spawn(move || {
        let mut from = BufReader::new(io::stdin());
        while let Ok(Some(frame)) = read(&mut from) {
            if frame.says["do"] == "stop" {
                stops.fetch_max(frame.says["n"].as_u64().unwrap_or(0), Ordering::AcqRel);
            } else if tell.send(frame).is_err() {
                return;
            }
        }
        // The app is gone, and wants nothing that was asked.
        stops.store(u64::MAX, Ordering::Release);
    });
    let went = write(&mut out, json!({ "is": "ready", "rate": rate }), &[]).and_then(|()| works(&mut model, &Asked { orders, stopped }, &mut out));
    if went.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

/// The model file with the line that runs this very program.
fn with_program(about: &str, arguments: &[String]) -> String {
    let own = std::env::current_exe().map(|path| path.to_string_lossy().into_owned()).unwrap_or_default();
    let words = std::iter::once(&own).chain(arguments).map(|word| if word.contains(char::is_whitespace) { format!("\"{word}\"") } else { word.clone() });
    let line = words.collect::<Vec<_>>().join(" ");
    about.replacen("- runs: plug\n", &format!("- runs: plug\n- program: {line}\n"), 1)
}
