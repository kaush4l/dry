//! inference/program.rs: a model that is a program on this computer. It is started as it is, with no shell in
//! between; the prompt goes in on its input, and what it writes on its output is the answer, read as any other.
//!
//! ```text
//!   its file, its arguments ─► a process group of its own, in a new empty folder
//!                                 │ the prompt on its input            what it wrote ─► the answer
//!                                 ▼                                    ended otherwise than well ─► why, in words
//!   nobody waits any more (Stop) ─► the group is told to end, and killed a moment later: with all it started
//! ```
//!
//! What is said to it is only ever on its input: never an argument, which other programs could read, and never a
//! command. It cannot be told how long its answer may be, so that room is only kept free.
//!
//! A picture lies in its folder as a file, and its own way to be shown one (`Program::picture`) names that file.
//! One that has no such way, or that fails with the picture, is asked in words alone.
//!
//! It is waited for as long as it works: only Stop ends it. Something it started that made itself a group of
//! its own is not ended with it.

use crate::Error;
use crate::inference::length::{self, From, Told};
use crate::inference::line::Stand;
use crate::inference::local::{UNSEEN, by};
use crate::inference::session::Held;
use crate::inference::trouble::short;
use crate::inference::{Asked, Inference, Picture};

/// Whether programs can be run where the app is: not in a page, nor on a phone.
pub const CAN_BE_RUN: bool = cfg!(all(unix, not(target_os = "ios")));

/// A program, and what it is given. All of it is its file's and the person's, and nothing the model's.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Program {
    /// The file itself, as it was found: never an alias of a shell's.
    pub file: String,
    /// What it is given, one by one.
    pub arguments: Vec<String>,
    /// What it is given besides, to be shown a picture: `{file}` in it is the picture's file. Nothing here and
    /// in `picture_says`: it is given words alone.
    pub picture: Vec<String>,
    /// What is said to it after the prompt, to be shown a picture, `{file}` as above.
    pub picture_says: String,
    /// What it is given to count the tokens of its input; nothing: it cannot count.
    pub count: Vec<String>,
    /// The variables of this app's that it does not get, and those it is given besides.
    pub without: Vec<String>,
    pub with: Vec<(String, String)>,
    /// Nothing given to it leaves this computer.
    pub stays_here: bool,
    /// Who holds it open in a session, where it can be: then it is asked so (`session.rs`).
    pub held: Option<Held>,
}

impl Program {
    /// What a person calls it: its file's name.
    pub fn name(&self) -> &str {
        self.file.rsplit(['/', '\\']).next().unwrap_or(&self.file)
    }

    fn sees_pictures(&self) -> bool {
        !self.picture.is_empty() || !self.picture_says.is_empty()
    }
}

/// A program as what thinks for whoever stands so in its line.
pub struct ByProgram {
    pub program: Program,
    /// The room that is kept free for an answer.
    pub max_tokens: u32,
    pub told: Told,
    pub stand: Stand,
}

/// How one ended, and what it wrote.
#[cfg_attr(not(all(unix, not(target_os = "ios"))), allow(dead_code))]
struct Ended {
    /// None when a signal ended it.
    code: Option<i32>,
    said: String,
    problem: String,
}

impl Inference for ByProgram {
    fn ask<'a>(&'a self, prompt: &'a str, picture: Option<&'a Picture>) -> Asked<'a, Result<String, Error>> {
        Box::pin(async move {
            if let Some(shown) = picture.filter(|_| self.program.sees_pictures()) {
                let turn = self.stand.turn(self.program.name()).await;
                let ended = run::to_its_end(&self.program, &self.program.arguments, prompt, Some(shown), Some(turn)).await.map_err(Error::Model)?;
                if ended.code == Some(0) {
                    return self.answer(ended).map_err(Error::Model);
                }
            }
            let unseen = picture.map(|_| format!("{prompt}\n\n{UNSEEN}"));
            let turn = self.stand.turn(self.program.name()).await;
            let ended = run::to_its_end(&self.program, &self.program.arguments, unseen.as_deref().unwrap_or(prompt), None, Some(turn)).await.map_err(Error::Model)?;
            self.answer(ended).map_err(Error::Model)
        })
    }

    fn count<'a>(&'a self, text: &'a str) -> Asked<'a, Option<usize>> {
        Box::pin(async move {
            if self.program.count.is_empty() {
                return None;
            }
            let ended = run::to_its_end(&self.program, &self.program.count, text, None, None).await.ok()?;
            ended.said.trim().parse().ok().filter(|_| ended.code == Some(0))
        })
    }

    fn window(&self) -> Option<usize> {
        Some(self.holds().length().tokens)
    }

    fn longest_answer(&self) -> Option<usize> {
        Some(self.max_tokens as usize)
    }

    fn about(&self) -> Vec<(String, String)> {
        let length = self.holds().length();
        vec![
            ("program".into(), self.program.file.clone()),
            ("is given".into(), self.program.arguments.iter().map(|given| if given.is_empty() { "\"\"" } else { given }).collect::<Vec<_>>().join(" ")),
            ("kept free for an answer".into(), format!("{} tokens", self.max_tokens)),
            ("holds".into(), format!("{} tokens, {}", length.tokens, by(length))),
        ]
    }
}

impl ByProgram {
    /// What is known by now of how much it holds.
    fn holds(&self) -> Told {
        Told { says: length::heard(&self.program.file, "").into_iter().chain(self.told.says).min(), ..self.told }
    }

    /// Its answer, or why there is none.
    fn answer(&self, ended: Ended) -> Result<String, String> {
        let name = self.program.name();
        let (said, problem) = (ended.said.trim(), ended.problem.trim());
        // Some say on their output what went wrong.
        let words = short(if problem.is_empty() { said } else { problem });
        let its_words = if words.is_empty() { String::new() } else { format!(" It said: {words}") };
        match ended.code {
            Some(0) if !said.is_empty() => Ok(said.to_string()),
            Some(0) => Err(format!("{name} gave no answer.{its_words}")),
            _ if length::is_too_long(&words) => Err(self.too_long(&words)),
            Some(code) => Err(format!("{name} ended with an error ({code}).{its_words}")),
            None => Err(format!("{name} was ended before it answered.{its_words}")),
        }
    }

    /// Where it names what it holds, it is believed from now on.
    fn too_long(&self, words: &str) -> String {
        let name = self.program.name();
        if let Some(holds) = length::named(words) {
            length::hear(&self.program.file, "", holds);
            return format!("That was too long for {name}: it holds {holds} tokens, which is kept to from now on. Send it again.");
        }
        let length = self.holds().length();
        match length.from {
            From::Nobody => format!("That was too long for {name}, which does not say how much it holds. Set that on the Models page: {} tokens were taken for it.", length.tokens),
            _ => format!("That was too long for {name}: the prompt and its answer together were more than the {} tokens it is said to hold. Send less at once, or use a model that holds more.", length.tokens),
        }
    }
}

/// Where a program can be run.
#[cfg(all(unix, not(target_os = "ios")))]
mod run {
    use std::io::{ErrorKind, Read, Write};
    use std::os::unix::fs::DirBuilderExt as _;
    use std::os::unix::process::CommandExt as _;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid};

    use super::{Ended, Program};
    use crate::inference::Picture;
    use crate::inference::http::on_a_thread;
    use crate::inference::line::Turn;

    /// How often it is looked at while it runs.
    const LOOK: Duration = Duration::from_millis(10);
    /// How long it has to end by itself, once it was told to.
    const TO_END: Duration = Duration::from_secs(1);
    /// Something it started may hold its output open for ever.
    const TO_CLOSE: Duration = Duration::from_secs(1);

    /// Set when nobody waits for the answer any more.
    struct LetGo(Arc<AtomicBool>);

    impl Drop for LetGo {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Relaxed);
        }
    }

    /// Runs it with these arguments and `words` on its input, shown `picture`, on a thread. Its place in the line is given back
    /// when it has ended, not when nobody waits for it any more.
    pub async fn to_its_end(program: &Program, arguments: &[String], words: &str, picture: Option<&Picture>, turn: Option<Turn>) -> Result<Ended, String> {
        let is_let_go = LetGo(Arc::default());
        let (program, arguments, words, looks) = (program.clone(), arguments.to_vec(), words.to_string(), is_let_go.0.clone());
        let picture = picture.cloned();
        let broke = format!("{} could not be asked: it broke off.", program.name());
        let ended = on_a_thread(move || {
            let _turn = turn;
            ran(&program, arguments, words, picture.as_ref(), &looks)
        })
        .await;
        ended.unwrap_or(Err(broke))
    }

    fn ran(program: &Program, mut arguments: Vec<String>, mut words: String, picture: Option<&Picture>, is_let_go: &AtomicBool) -> Result<Ended, String> {
        let name = program.name();
        let not_started = |problem: std::io::Error| match problem.kind() {
            ErrorKind::NotFound => format!("{name} is not on this computer any more: there is nothing at {}.", program.file),
            _ => format!("{name} could not be started: {problem}."),
        };
        let place = Place::new().map_err(|problem| format!("{name} could not be started: no empty folder could be made for it ({problem})."))?;
        if let Some(picture) = picture {
            let file = place.with(picture).map_err(|problem| format!("{name} could not be shown the picture: {problem}."))?;
            arguments.extend(program.picture.iter().map(|argument| argument.replace("{file}", &file)));
            if !program.picture_says.is_empty() {
                words = format!("{words}\n\n{}", program.picture_says.replace("{file}", &file));
            }
        }
        let mut command = Command::new(&program.file);
        command.args(arguments).current_dir(&place.0).process_group(0);
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        // Many are scripts for a program that lies beside them, and an app opened from the Finder has a short PATH.
        let beside = Path::new(&program.file).parent().map(Path::to_path_buf);
        let path = std::env::var_os("PATH").unwrap_or_default();
        if let Ok(path) = std::env::join_paths(beside.into_iter().chain(std::env::split_paths(&path))) {
            command.env("PATH", path);
        }
        program.without.iter().for_each(|variable| {
            command.env_remove(variable);
        });
        command.envs(program.with.iter().map(|(name, value)| (name, value)));
        let mut child = command.spawn().map_err(not_started)?;
        let mut input = child.stdin.take();
        // (Each on a thread of its own: one that writes much before it has read all would wait for ever.)
        std::thread::spawn(move || input.as_mut().map(|input| input.write_all(words.as_bytes())));
        let (said, problem) = (Wrote::by(child.stdout.take()), Wrote::by(child.stderr.take()));
        let mut told_to_end: Option<Instant> = None;
        while !has_ended(&child) {
            if is_let_go.load(Ordering::Relaxed) {
                let since = *told_to_end.get_or_insert_with(|| {
                    signal(&child, Signal::TERM);
                    Instant::now()
                });
                if since.elapsed() > TO_END {
                    signal(&child, Signal::KILL);
                }
            }
            std::thread::sleep(LOOK);
        }
        // What it left running ends with it.
        signal(&child, Signal::KILL);
        let code = child.wait().ok().and_then(|status| status.code());
        Ok(Ended { code, said: said.whole(), problem: problem.whole() })
    }

    /// To it and all it started. Those that have ended hear nothing, which is fine.
    fn signal(child: &Child, signal: Signal) {
        let _ = kill_process_group(Pid::from_child(child), signal);
    }

    /// The system still knows it then, so its number is nobody else's.
    fn has_ended(child: &Child) -> bool {
        let how = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
        !matches!(waitid(WaitId::Pid(Pid::from_child(child)), how), Ok(None))
    }

    /// A new empty folder that only the person can read, gone when the program has ended.
    struct Place(PathBuf);

    impl Place {
        fn new() -> std::io::Result<Place> {
            static MADE: AtomicU64 = AtomicU64::new(0);
            let began = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
            let place = std::env::temp_dir().join(format!("dry-program-{}-{began}-{}", std::process::id(), MADE.fetch_add(1, Ordering::Relaxed)));
            std::fs::DirBuilder::new().mode(0o700).create(&place)?;
            Ok(Place(place))
        }

        /// The picture as a file in it, and that file's whole path.
        fn with(&self, picture: &Picture) -> Result<String, String> {
            let (kind, bytes) = picture.address.strip_prefix("data:image/").and_then(|rest| rest.split_once(";base64,")).ok_or("it is kept in a way that is not known")?;
            let bytes = STANDARD.decode(bytes).map_err(|problem| problem.to_string())?;
            let is_a_word = kind.chars().all(|letter| letter.is_ascii_alphanumeric());
            let file = self.0.join(format!("picture.{}", if is_a_word { kind } else { "png" }));
            std::fs::write(&file, bytes).map_err(|problem| problem.to_string())?;
            Ok(file.to_string_lossy().into_owned())
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// What it writes on one of its two outputs, read as it comes.
    #[derive(Clone, Default)]
    struct Wrote(Arc<Mutex<(Vec<u8>, bool)>>);

    impl Wrote {
        fn by(output: Option<impl Read + Send + 'static>) -> Wrote {
            let wrote = Wrote::default();
            let held = wrote.clone();
            std::thread::spawn(move || {
                let mut bytes = [0; 8192];
                if let Some(mut output) = output {
                    while let Ok(read) = output.read(&mut bytes)
                        && read > 0
                    {
                        held.0.lock().unwrap().0.extend_from_slice(&bytes[..read]);
                    }
                }
                held.0.lock().unwrap().1 = true;
            });
            wrote
        }

        /// All of it, once nobody writes there any more.
        fn whole(&self) -> String {
            let began = Instant::now();
            while !self.0.lock().unwrap().1 && began.elapsed() < TO_CLOSE {
                std::thread::sleep(LOOK);
            }
            String::from_utf8_lossy(&self.0.lock().unwrap().0).into_owned()
        }
    }
}

/// Where none can, it is said.
#[cfg(not(all(unix, not(target_os = "ios"))))]
mod run {
    use super::{Ended, Program};
    use crate::inference::Picture;
    use crate::inference::line::Turn;

    pub async fn to_its_end(program: &Program, _: &[String], _: &str, _: Option<&Picture>, _: Option<Turn>) -> Result<Ended, String> {
        Err(format!("{} is a program: it runs on a computer, not in a web page or on a phone.", program.name()))
    }
}
