//! trial.rs: the same ten tasks for the super agent and for agents of the Chat page, with the model on this
//! machine, each counted the same way. It takes hours, so it runs only when asked for:
//!
//! ```text
//! TRIAL_OUT=/tmp/ten TRIAL_WHO=super TRIAL_ONLY=4,9 cargo test -p dry the_ten_tasks -- --ignored --nocapture
//!
//! TRIAL_WHO               super, or an agent of the Chat page: builder, lead, chat
//! TRIAL_ONLY              the numbers of some tasks; all ten without it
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
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use chat::quest::work::{Hands, Rest};
use chat::quest::{self, asks, depth::{Record, markdown}};
use chat::stand_in::StandIn;
use chat::{Choices, Settings, Stop, Themes, Wish};
use engine::inference::{Asked, Makes, Picture};
use engine::{Error, Inference};

use super::talk::{NO_PICTURE, glimmer};
use super::{Came, in_store};
use crate::store::Database;
use crate::{canvas, genui};

const TASKS: [&str; 10] = [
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
];
/// The task that changes a program, and the program.
const CHANGES: usize = 8;
const PROGRAM: [(&str, &str); 2] = [
    ("words.py", "\"\"\"Counts the words of a file: python3 words.py notes.txt\"\"\"\nimport sys\n\n\ndef words(text):\n    return len(text.split())\n\n\ndef main(args):\n    if len(args) != 1:\n        print(\"use: python3 words.py FILE\")\n        return 2\n    with open(args[0], encoding=\"utf-8\") as file:\n        print(words(file.read()))\n    return 0\n\n\nif __name__ == \"__main__\":\n    sys.exit(main(sys.argv[1:]))\n"),
    ("test_words.py", "import unittest\n\nfrom words import words\n\n\nclass Words(unittest.TestCase):\n    def test_counts(self):\n        self.assertEqual(words(\"one two\\nthree\"), 3)\n\n    def test_empty(self):\n        self.assertEqual(words(\"\"), 0)\n\n\nif __name__ == \"__main__\":\n    unittest.main()\n"),
];

#[derive(Default)]
struct Counts {
    calls: usize,
    words: usize,
    longest: usize,
    steps: String,
}

/// The model on this machine, with all that is sent to it counted and written down.
struct Counted {
    model: Arc<dyn Inference>,
    counts: Arc<Mutex<Counts>>,
}

impl Inference for Counted {
    fn ask<'a>(&'a self, prompt: &'a str, picture: Option<&'a Picture>) -> Asked<'a, Result<String, Error>> {
        Box::pin(async move {
            let answer = self.model.ask(prompt, picture).await;
            let mut counts = self.counts.lock().unwrap();
            let words = prompt.split_whitespace().count();
            (counts.calls, counts.words, counts.longest) = (counts.calls + 1, counts.words + words, counts.longest.max(words));
            let said = answer.as_ref().map_or_else(ToString::to_string, Clone::clone);
            let n = counts.calls;
            write!(counts.steps, "\n════ prompt {n}\n{prompt}\n──── answer\n{said}\n").unwrap();
            answer
        })
    }

    fn count<'a>(&'a self, text: &'a str) -> Asked<'a, Option<usize>> {
        self.model.count(text)
    }

    fn window(&self) -> Option<usize> {
        self.model.window()
    }

    fn makes(&self) -> Makes {
        self.model.makes()
    }

    fn about(&self) -> Vec<(String, String)> {
        self.model.about()
    }

    fn asked_as(&self, model: &str, reasoning: Option<&str>) -> Option<Arc<dyn Inference>> {
        Some(Arc::new(Counted { model: self.model.asked_as(model, reasoning)?, counts: self.counts.clone() }))
    }
}

fn counted(settings: &Settings, counts: &Arc<Mutex<Counts>>) -> Arc<dyn Inference> {
    Arc::new(Counted { model: chat::inference(settings), counts: counts.clone() })
}

/// What was asked of the app, and how often the person was.
#[derive(Default)]
struct OfTheApp {
    asked: usize,
    told: String,
}

fn does(store: &Database, wish: &Wish, app: &Mutex<OfTheApp>) -> Result<String, String> {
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
fn outline(store: &Database, wish: &Wish) -> String {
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
    let who = std::env::var("TRIAL_WHO").unwrap_or_else(|_| "super".to_string());
    let only: Vec<usize> = std::env::var("TRIAL_ONLY").map_or_else(|_| (1..=10).collect(), |only| only.split(',').map(|n| n.trim().parse().unwrap()).collect());
    std::fs::create_dir_all(&out).unwrap();
    for n in only {
        let line = one(&who, n, &out);
        println!("{line}");
        writeln!(File::options().create(true).append(true).open(out.join("counts.tsv")).unwrap(), "{line}").unwrap();
    }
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
    let folder = if who == "super" { "quests".to_string() } else { format!("dev/{who}") };
    if n == CHANGES {
        let there = if who == "super" { made_before(&files) } else { folder.clone() };
        std::fs::create_dir_all(machine.folder(&there)).unwrap();
        PROGRAM.iter().for_each(|(name, text)| std::fs::write(machine.folder(&there).join(name), text).unwrap());
    }
    let began = Instant::now();
    let (told, asked, nudges) = if who == "super" {
        let heard = counts.clone();
        let pause = Arc::new(|| -> Asked<'static, ()> { Box::pin(async { std::thread::sleep(std::time::Duration::from_secs(5)) }) });
        let hands = Hands { asking: Arc::new(move |chosen, _| counted(&chosen.settings, &heard)), desk: machine.desk.clone(), ..Hands::new(files.clone(), tools, Choices::only(glimmer()), pause) }.led();
        quested(&files, &hands, task)
    } else {
        let sent = pollster::block_on(chat::send(&files, &tools, counted(&glimmer(), &counts), who, task, &Stop::default()));
        drop(tools); // it holds the desk, and the machine ends once nobody does
        (format!("{:?}", sent.reply), 0, String::new())
    };
    let seconds = began.elapsed().as_secs();
    let _ = Command::new("cp").arg("-R").args([machine.folder(&folder).join("."), place.join("files")]).status();
    std::fs::write(place.join("told.md"), told).unwrap();
    std::fs::write(place.join("app.md"), &app.lock().unwrap().told).unwrap();
    let counts = counts.lock().unwrap();
    std::fs::write(place.join("steps.md"), &counts.steps).unwrap();
    machine.end();
    format!("{who}\t{n}\tcalls {}\twords {}\tlongest {}\tseconds {seconds}\tasked {}\tnudges {nudges}", counts.calls, counts.words, counts.longest, asked + app.lock().unwrap().asked)
}

/// The quest that made the program which is to be changed.
fn made_before(files: &Arc<dyn engine::Store>) -> String {
    let before = quest::give(files, "Make words.py, a Python script that prints how many words a file has.", &[]).unwrap();
    quest::change(files, &before.name, |quest| Ok(quest.told = Some(quest::depth::Told::answered("words.py prints how many words a file has.")))).unwrap();
    quest::end(files, &before.name).unwrap();
    before.folder()
}

fn quested(files: &Arc<dyn engine::Store>, hands: &Hands, task: &str) -> (String, usize, String) {
    let name = quest::give(files, task, &[]).unwrap().name;
    let mut asked = 0;
    let rest = loop {
        match pollster::block_on(hands.go(&name)) {
            // A person who takes what is advised; one that asks for ever is no use to them.
            Ok(Rest::NeedsYou) if asked < 9 => {
                let (_, n, question) = asks::needs_you(files).into_iter().find(|(quest, ..)| *quest == name).unwrap();
                asks::Waiting::default().answer(files, &name, n, question.advises).unwrap();
                asked += 1;
            }
            rest => break rest,
        }
    };
    let record = Record::read(files, &name).unwrap();
    let nudges: Vec<String> = record.quest.nudges.iter().map(|nudge| format!("{:?} by {:?} helped {:?}", nudge.sign, nudge.by, nudge.helped)).collect();
    (format!("{rest:?}\n\n{}\n\n════ DEEP DIVE\n\n{}", markdown(&record.dive()), markdown(&record.deep_dive())), asked, format!("{} {}", nudges.len(), nudges.join("; ")))
}
