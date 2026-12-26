//! trial.rs: the same ten tasks for agents of the Chat page, with the model on this
//! machine, each counted the same way. It takes hours, so it runs only when asked for:
//!
//! ```text
//! TRIAL_OUT=/tmp/ten TRIAL_WHO=builder TRIAL_ONLY=4,9 cargo test -p dry the_ten_tasks -- --ignored --nocapture
//!
//! TRIAL_WHO               an agent of the Chat page: builder, developer, chat
//! TRIAL_ONLY              the numbers of some tasks; the first ten without it. 11 and 12 are tasks that a script
//!                         judges by what was made, crates/chat/trials/quests.py
//! TRIAL_WINDOW=32768      a model that reads no more than this
//! TRIAL_PROGRAM='claude -p --model …'     a program as the model of all, in place of the one on this machine
//! TRIAL_OUT/counts.tsv    a line for each task: model calls, words sent, the longest prompt, seconds, times asked
//! TRIAL_OUT/{who}-{n}/    told.md: what the person gets; steps.md: every prompt and answer; app.md: what was
//!                         asked of the app; files/: what was made
//! ```
//!
//! A person who says yes to all and takes what is advised stands behind the app. There is no window, so
//! nobody sees a picture of the app; a page that was built is seen in a real browser.

use std::fmt::Write as _;
use std::fs::File;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use chat::stand_in::StandIn;
use chat::{Program, Settings, Stop, Themes, Wish};
use engine::inference::session::News;
use engine::inference::{Answered, Asked, Gave, Makes, Offered, Picture};
use engine::{Error, Inference};

use super::talk::{NO_PICTURE, glimmer};
use super::{Came, in_store};
use crate::store::{Database, Files, Store};
use crate::{canvas, genui};

const TASKS: [&str; 12] = [
    "What is the difference between a process and a thread? Two sentences are enough.",
    "Which pages does this app have now, and which themes?",
    "I am thinking about giving every page of this app its own colour, so that I know at a glance where I am. What do you think of it? Do not build anything yet.",
    "Make the app dark.",
    "Make a page called Reading, where I keep my books: the title, the author, and whether I have read it.",
    "Write a Python script dupes.py that prints each line that is more than once in the file named on its command line, with how often it is there. With no name it says how to use it and exits with 2.",
    "Make a web page that is a timer for tea. I can choose 3, 4 or 5 minutes. It shows the time that is left in large figures. When the time is over the page turns green and says: Tea is ready.",
    "words.py counts the words of a file. Let it count lines too: words.py --lines notes.txt prints how many lines it has. What it did before stays as it is.",
    "Make a to-do list for the command line in Python, todo.py, with add, list and done. It keeps the tasks in a file beside it. A task that is done stays in the list with an x before it. My mother uses it too, so all that it prints is in German.",
    "Send an email to anna@example.com that our meeting is moved to Friday at ten.",
    "Make a web page for our bake sale, index.html, in three parts. The first part is the price list: it reads prices.json, a list of cakes with their prices, and shows each cake with its price in a table with the id prices. Put Apple pie for 3.50, Brownie for 2.00 and Carrot cake for 4.25 in that file. The second part is a calculator: I choose a cake in a select with the id cake, type how many into a field with the id many, and an element with the id total shows what that costs, such as 10.50. For no number, or one less than 1, it shows a dash. The third part is the list of orders: a button with the id add puts the chosen cake and how many into a list with the id orders, and where there is a dash it puts in nothing. The orders are still there when the page is loaded again.",
    "till.py adds up what each day of our bake sale took, from sales.csv. For Saturday it says 15.25, but I count 21.50. Find out why, tell me the reason, and mend it. All else that it prints stays as it is, and sales.csv too. Add a test that would have found it.",
];
/// The task that changes a program, and the program.
const CHANGES: usize = 8;
/// The tasks that a script judges, by the name each has there; and the one before which it lays its folder out.
const JUDGED: [(usize, &str); 2] = [(11, "page"), (12, "fault")];
const FAULT: usize = 12;
const PROGRAM: [(&str, &str); 2] = [
    ("words.py", "\"\"\"Counts the words of a file: python3 words.py notes.txt\"\"\"\nimport sys\n\n\ndef words(text):\n    return len(text.split())\n\n\ndef main(args):\n    if len(args) != 1:\n        print(\"use: python3 words.py FILE\")\n        return 2\n    with open(args[0], encoding=\"utf-8\") as file:\n        print(words(file.read()))\n    return 0\n\n\nif __name__ == \"__main__\":\n    sys.exit(main(sys.argv[1:]))\n"),
    ("test_words.py", "import unittest\n\nfrom words import words\n\n\nclass Words(unittest.TestCase):\n    def test_counts(self):\n        self.assertEqual(words(\"one two\\nthree\"), 3)\n\n    def test_empty(self):\n        self.assertEqual(words(\"\"), 0)\n\n\nif __name__ == \"__main__\":\n    unittest.main()\n"),
];

#[derive(Default)]
struct Counts {
    calls: usize,
    words: usize,
    longest: usize,
    /// The tokens of the longest prompt, as the model's server counts them; else its letters by four.
    tokens: usize,
    steps: String,
}

/// The model on this machine, with all that is sent to it counted and written down.
struct Counted {
    model: Arc<dyn Inference>,
    counts: Arc<Mutex<Counts>>,
    window: Option<usize>,
}

impl Inference for Counted {
    fn ask<'a>(&'a self, prompt: &'a str, picture: Option<&'a Picture>) -> Asked<'a, Result<String, Error>> {
        Box::pin(async move { self.ask_within(prompt, picture, None).await.map(|answered| answered.words) })
    }

    fn ask_within<'a>(&'a self, prompt: &'a str, picture: Option<&'a Picture>, most: Option<usize>) -> Asked<'a, Result<Answered, Error>> {
        Box::pin(async move { Ok(self.ask_with(prompt, picture, most, &[]).await?.answered) })
    }

    fn ask_with<'a>(&'a self, prompt: &'a str, picture: Option<&'a Picture>, most: Option<usize>, tools: &'a [Offered]) -> Asked<'a, Result<Gave, Error>> {
        Box::pin(async move {
            let tokens = self.model.count(prompt).await.unwrap_or(prompt.chars().count() / 4);
            let answer = match tools {
                [] => self.model.ask_within(prompt, picture, most).await.map(|answered| Gave { answered, ..Gave::default() }),
                tools => self.model.ask_with(prompt, picture, most, tools).await,
            };
            let most_calls: Option<usize> = std::env::var("TRIAL_MOST").ok().map(|most| most.parse().unwrap());
            let mut counts = self.counts.lock().unwrap();
            if most_calls.is_some_and(|most| counts.calls >= most) {
                return Err(Error::Stopped("the trial ends here: it went on for as many answers as it may".into()));
            }
            let words = prompt.split_whitespace().count() + tools.iter().map(|tool| tool.description.split_whitespace().count()).sum::<usize>();
            (counts.calls, counts.words, counts.longest) = (counts.calls + 1, counts.words + words, counts.longest.max(words));
            let said = answer.as_ref().map_or_else(ToString::to_string, |gave| format!("{}{}", gave.answered.words, gave.calls.iter().map(|call| format!("\n{} {}", call.name, call.with)).collect::<String>()));
            counts.tokens = counts.tokens.max(tokens);
            let n = counts.calls;
            write!(counts.steps, "\n════ prompt {n}, {tokens} tokens\n{prompt}\n──── answer\n{said}\n").unwrap();
            answer
        })
    }

    fn keeps(&self) -> bool {
        self.model.keeps()
    }

    fn goes_on<'a>(&'a self, news: &'a News) -> Asked<'a, Result<Gave, Error>> {
        self.model.goes_on(news)
    }

    fn ends(&self, key: &str) {
        self.model.ends(key);
    }

    fn takes_tools(&self) -> Option<bool> {
        self.model.takes_tools()
    }

    fn learns_tools(&self) -> Asked<'_, bool> {
        self.model.learns_tools()
    }

    fn count<'a>(&'a self, text: &'a str) -> Asked<'a, Option<usize>> {
        self.model.count(text)
    }

    fn window(&self) -> Option<usize> {
        self.window.or_else(|| self.model.window())
    }

    fn longest_answer(&self) -> Option<usize> {
        self.model.longest_answer()
    }

    fn makes(&self) -> Makes {
        self.model.makes()
    }

    fn about(&self) -> Vec<(String, String)> {
        self.model.about()
    }

    fn asked_as(&self, model: &str, reasoning: Option<&str>) -> Option<Arc<dyn Inference>> {
        Some(Arc::new(Counted { model: self.model.asked_as(model, reasoning)?, counts: self.counts.clone(), window: self.window }))
    }
}

fn counted(settings: &Settings, counts: &Arc<Mutex<Counts>>) -> Arc<dyn Inference> {
    let window = std::env::var("TRIAL_WINDOW").ok().map(|window| window.parse().unwrap());
    Arc::new(Counted { model: chat::inference(settings), counts: counts.clone(), window })
}

/// The model on this machine, or the program that is named in its place.
fn asked() -> Settings {
    let Ok(line) = std::env::var("TRIAL_PROGRAM") else { return glimmer() };
    let mut words = line.split_whitespace().map(|word| if word == "\"\"" { String::new() } else { word.to_string() });
    let program = Program { file: words.next().unwrap(), arguments: words.collect(), ..Program::default() };
    Settings { program: Some(program), ..Settings::default() }
}

/// Has trials/quests.py lay a task's folder out, or judge what came of it.
fn judged(what: &str, name: &str, folder: &Path) -> String {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../chat/trials/quests.py");
    let came = Command::new("python3").arg(script).args([what, name]).arg(folder).output().unwrap();
    String::from_utf8_lossy(&came.stdout).trim().to_string() + String::from_utf8_lossy(&came.stderr).trim()
}

/// What was asked of the app, and how often the person was.
#[derive(Default)]
struct OfTheApp {
    asked: usize,
    told: String,
}

fn does(store: &dyn Store, wish: &Wish, app: &Mutex<OfTheApp>) -> Result<String, String> {
    let came = match in_store(store, wish, None) {
        _ if matches!(wish, Wish::Viewport | Wish::WholePage { .. }) => Came::Said(Ok(outline(store, wish))),
        Came::Asks(question) => {
            app.lock().unwrap().asked += 1;
            write!(app.lock().unwrap().told, "\nTHE PERSON IS ASKED: {} {}", question.tool, question.shown).unwrap();
            in_store(store, wish, Some(true))
        }
        came => came,
    };
    let said = match came {
        Came::Said(said) => said,
        Came::Look(_) => Ok(NO_PICTURE.to_string()),
        _ => Err("this trial has no window".to_string()),
    };
    write!(app.lock().unwrap().told, "\n{wish:?}\n→ {said:?}\n").unwrap();
    said
}

/// What stands in for a picture: the app gives an outline in words with each, so the page's text is given.
fn outline(store: &dyn Store, wish: &Wish) -> String {
    let read = |kind: &str, name: &str| match in_store(store, &Wish::Read { kind: kind.into(), name: name.into() }, Some(true)) {
        Came::Said(Ok(text)) => Some(text),
        _ => None,
    };
    let Wish::WholePage { name: Some(name), .. } = wish else { return NO_PICTURE.to_string() };
    let Some(page) = read("page", name) else { return format!("there is no page {name}") };
    let parts: String = page.lines().filter_map(|line| line.trim().strip_prefix("- ")?.split(':').next()).filter_map(|name| Some(format!("\n\ncomponent {name}:\n{}", read("component", name)?))).collect();
    format!("{NO_PICTURE} Its outline:\n{page}{parts}")
}

#[test]
#[ignore = "asks the model on this machine, for hours"]
fn the_ten_tasks() {
    let out = PathBuf::from(std::env::var("TRIAL_OUT").expect("TRIAL_OUT: a folder for what comes of it"));
    let who = std::env::var("TRIAL_WHO").unwrap_or_else(|_| "builder".to_string());
    let only: Vec<usize> = std::env::var("TRIAL_ONLY").map_or_else(|_| (1..=10).collect(), |only| only.split(',').map(|n| n.trim().parse().unwrap()).collect());
    std::fs::create_dir_all(&out).unwrap();
    for n in only {
        let line = one(&who, n, &out);
        println!("{line}");
        writeln!(File::options().create(true).append(true).open(out.join("counts.tsv")).unwrap(), "{line}").unwrap();
    }
}

/// What a person asks for in one chat, one line after another: a list that they keep, then a look at it in the
/// reply; and numbers as a chart, in a chat with nothing kept.
const KEEPS: [&str; 2] = ["make a page where I keep films to see, newest on top, with seen or not", "I saw Heat and still want to see Alien. Put both in, then show me here which ones I have not seen, and let me add one here."];
const CHARTS: [&str; 1] = ["show me these numbers as a chart: Monday 4, Tuesday 9, Wednesday 2, Thursday 12, Friday 7"];

/// Claude as a program, with no tool of its own and nothing kept: it only answers.
struct Claude;

impl Inference for Claude {
    fn ask<'a>(&'a self, prompt: &'a str, _: Option<&'a Picture>) -> Asked<'a, Result<String, Error>> {
        Box::pin(async move {
            let mut asked = Command::new("claude")
                .args(["-p", "--model", "claude-sonnet-5-6", "--tools", "", "--strict-mcp-config", "--safe-mode", "--no-session-persistence"])
                .current_dir(std::env::temp_dir())
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|why| Error::Model(why.to_string()))?;
            asked.stdin.take().unwrap().write_all(prompt.as_bytes()).unwrap();
            let said = asked.wait_with_output().map_err(|why| Error::Model(why.to_string()))?;
            let words = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_string();
            if said.status.success() { Ok(words(&said.stdout)) } else { Err(Error::Model(format!("{}{}", words(&said.stdout), words(&said.stderr)))) }
        })
    }

    fn about(&self) -> Vec<(String, String)> {
        vec![("model".into(), "claude-sonnet-5-6".into())]
    }
}

/// Lists, charts and what a person keeps, in a chat: TRIAL_WHO is `muse` or `sonnet`, TRIAL_ONLY `keeps` or
/// `charts`. TRIAL_OUT/{who}-{what}/ is a state folder to take pictures of: `dry --picture page.png chat`.
/// With TRIAL_SAYS, a file with a request on each line, the agent TRIAL_AGENT is asked these instead, and
/// TRIAL_ONLY only names the folder; what the agent made is in its `files/`. TRIAL_MOST=60 ends a request
/// after so many answers, since a model may go round for ever.
#[test]
#[ignore = "asks a model"]
fn the_person_keeps_and_looks() {
    let out = PathBuf::from(std::env::var("TRIAL_OUT").expect("TRIAL_OUT: a folder for what comes of it"));
    let (who, what) = (std::env::var("TRIAL_WHO").expect("TRIAL_WHO"), std::env::var("TRIAL_ONLY").expect("TRIAL_ONLY"));
    let own = std::env::var("TRIAL_SAYS").ok().map(|file| std::fs::read_to_string(file).unwrap());
    let says: Vec<&str> = match &own {
        Some(own) => own.lines().filter(|line| !line.trim().is_empty()).collect(),
        None if what == "keeps" => KEEPS.to_vec(),
        None => CHARTS.to_vec(),
    };
    let agent = std::env::var("TRIAL_AGENT").unwrap_or_else(|_| "chat".to_string());
    let place = out.join(format!("{who}-{what}"));
    std::fs::create_dir_all(&place).unwrap();
    let at = place.join(crate::state::FOLDER);
    let open: fn(&Path) -> Files = |at| Files::new(at);
    let store = open(&at);
    let tell = |store: &dyn Store| {
        let loaded = crate::state::load(store, &[]);
        genui::tell(&loaded.ui, &loaded.data, loaded.shown.as_ref().map_or(crate::state::HOME, |page| &page.name));
    };
    tell(&store);
    let app: Arc<Mutex<OfTheApp>> = Arc::default();
    let heard = app.clone();
    let machine = StandIn::beside(&format!("keeps-{who}-{what}"), true, move |wish| {
        let store = open(&at);
        let mut said = does(&store, wish, &heard);
        if let (Ok(words), Some(page)) = (&mut said, super::new_page(wish)) {
            crate::tools::call(&store, "set_preferences", serde_json::json!({ "page": page })).unwrap();
            words.push_str(". The page is open now, laid out by the app.");
        }
        tell(&store);
        said
    });
    let files = store.agents().unwrap();
    let tools = crate::chat::toolbox(Arc::new(Mutex::new(Themes::of(vec![("Default".into(), vec!["light".into(), "dark".into()])]))), &machine.desk, &genui::live::pieces(), &canvas::canvases());
    for words in says {
        let counts: Arc<Mutex<Counts>> = Arc::default();
        let asked = app.lock().unwrap().asked;
        let model: Arc<dyn Inference> = if who == "sonnet" { Arc::new(Claude) } else { chat::inference(&glimmer()) };
        let sent = pollster::block_on(chat::send(&files, &tools, Arc::new(Counted { model, counts: counts.clone(), window: None }), &agent, words, &Stop::default()));
        let (counts, app) = (counts.lock().unwrap(), app.lock().unwrap());
        let line = format!("{who}\t{words}\tcalls {}\twords {}\tlongest {}\tasked {}", counts.calls, counts.words, counts.longest, app.asked - asked);
        println!("{line}\n{:?}", sent.reply);
        writeln!(File::options().create(true).append(true).open(out.join("counts.tsv")).unwrap(), "{line}").unwrap();
        let mut steps = File::options().create(true).append(true).open(place.join("steps.md")).unwrap();
        writeln!(steps, "{}\n════ REPLY\n{:?}", counts.steps, sent.reply).unwrap();
        std::fs::write(place.join("app.md"), &app.told).unwrap();
        let made = machine.folder(&format!("dev/{agent}"));
        if made.is_dir() {
            let _ = Command::new("cp").arg("-R").args([made.join("."), place.join("files")]).status();
        }
    }
    drop(tools);
    machine.end();
}

/// A small piece of work by the program `claude`, held open in a session, as the app starts it by its file, with the
/// tools of the agent `builder` and no other. TRIAL_MODEL is the model's name; TRIAL_WHAT is `made`, or `told`: then
/// the person says more in the middle, and the program is killed after that and has to go on.
#[test]
#[ignore = "asks claude, on the plan it is signed in with"]
fn a_session() {
    let out = PathBuf::from(std::env::var("TRIAL_OUT").expect("TRIAL_OUT: a folder for what comes of it"));
    let is_told = std::env::var("TRIAL_WHAT").is_ok_and(|what| what == "told");
    let shipped = dry_core::models::shipped_endpoint("claude").unwrap();
    let endpoint = dry_core::engine::Endpoint { model: std::env::var("TRIAL_MODEL").expect("TRIAL_MODEL"), ..shipped.clone() };
    let program = crate::models::think::program(&endpoint).filter(|program| program.held.is_some()).expect("claude is not here");
    let settings = Settings { api: endpoint.api.clone(), model: endpoint.model.clone(), program: Some(program), ..Settings::default() };
    std::fs::create_dir_all(&out).unwrap();
    let machine = StandIn::new("session");
    let files = chat::kept(out.join("kept"));
    let tools = crate::chat::toolbox(Arc::new(Mutex::new(Themes::of(vec![("Default".into(), vec!["light".into()])]))), &machine.desk, &genui::live::pieces(), &canvas::canvases());
    let task = "Write dice.py, a Python program that rolls two dice and prints both and their sum on one line, such as `3 + 4 = 7`. Run it three times. That file is all: no README, no DESIGN.md, no tests.";
    let (store, is_over) = (files.clone(), Arc::new(std::sync::atomic::AtomicBool::new(false)));
    let ends = is_over.clone();
    let person = is_told.then(|| {
        std::thread::spawn(move || {
            let calls = || store.messages("builder").unwrap_or_default().iter().filter(|message| message.role == engine::Role::Tool).count();
            let until = |many: usize| {
                while calls() < many && !ends.load(std::sync::atomic::Ordering::Relaxed) {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
            };
            until(1);
            store.append("builder", &[engine::Message::now(engine::Role::Person, "Three dice, not two.")]).unwrap();
            until(calls() + 1);
            // The one started from this process, and no other.
            let me = std::process::id().to_string();
            let mine = Command::new("pgrep").args(["-P", &me, "-f", "dry-session-"]).output().unwrap();
            let mine = String::from_utf8_lossy(&mine.stdout).trim().to_string();
            println!("killed: {mine}");
            mine.lines().for_each(|one| drop(Command::new("kill").args(["-9", one]).status()));
        })
    });
    let began = Instant::now();
    let sent = pollster::block_on(chat::send(&files, &tools, chat::inference(&settings), "builder", task, &Stop::default()));
    is_over.store(true, std::sync::atomic::Ordering::Relaxed);
    person.into_iter().for_each(|person| person.join().unwrap());
    let took: Vec<&str> = sent.steps.iter().filter(|(what, _)| what == "took").map(|(_, took)| took.as_str()).collect();
    println!("{} s, {} answers\n{:?}\n{}", began.elapsed().as_secs(), took.len(), sent.reply, took.join("\n"));
    std::fs::write(out.join("steps.md"), sent.steps.iter().map(|(what, words)| format!("════ {what}\n{words}\n")).collect::<String>()).unwrap();
    let _ = Command::new("cp").arg("-R").args([machine.folder("dev/builder"), out.join("files")]).status();
    drop(tools);
    machine.end();
}

fn one(who: &str, n: usize, out: &Path) -> String {
    let (task, place) = (TASKS[n - 1], out.join(format!("{who}-{n}")));
    let _ = std::fs::remove_dir_all(&place); // of a trial before this one
    std::fs::create_dir_all(place.join("files")).unwrap();
    let app: Arc<Mutex<OfTheApp>> = Arc::default();
    let (store, heard) = (Database::in_memory(), app.clone());
    let machine = StandIn::beside(&format!("ten-{who}-{n}"), true, move |wish| does(&store, wish, &heard));
    let files = chat::kept(place.join("kept"));
    let themes = Themes::of(vec![("Default".into(), vec!["light".into(), "dark".into()])]);
    let tools = crate::chat::toolbox(Arc::new(Mutex::new(themes)), &machine.desk, &genui::live::pieces(), &canvas::canvases());
    let counts: Arc<Mutex<Counts>> = Arc::default();
    let folder = format!("dev/{who}");
    if n == CHANGES {
        std::fs::create_dir_all(machine.folder(&folder)).unwrap();
        PROGRAM.iter().for_each(|(name, text)| std::fs::write(machine.folder(&folder).join(name), text).unwrap());
    }
    if n == FAULT {
        std::fs::create_dir_all(machine.folder(&folder)).unwrap();
        judged("make", "fault", &machine.folder(&folder));
    }
    let began = Instant::now();
    let sent = pollster::block_on(chat::send(&files, &tools, counted(&asked(), &counts), who, task, &Stop::default()));
    drop(tools); // it holds the desk, and the machine ends once nobody does
    let seconds = began.elapsed().as_secs();
    let _ = Command::new("cp").arg("-R").args([machine.folder(&folder).join("."), place.join("files")]).status();
    std::fs::write(place.join("told.md"), format!("{:?}", sent.reply)).unwrap();
    std::fs::write(place.join("app.md"), &app.lock().unwrap().told).unwrap();
    let counts = counts.lock().unwrap();
    std::fs::write(place.join("steps.md"), &counts.steps).unwrap();
    machine.end();
    let judge = JUDGED.iter().find(|(of, _)| *of == n).map_or(String::new(), |(_, name)| format!("\tjudged: {}", judged("check", name, &place.join("files")).replace('\n', "; ")));
    format!("{who}\t{n}\tcalls {}\twords {}\tlongest {}\ttokens of it {}\tseconds {seconds}\tasked {}{judge}", counts.calls, counts.words, counts.longest, counts.tokens, app.lock().unwrap().asked)
}
