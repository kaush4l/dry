//! scenes.rs: tasks as they were in a day of real work, each with all that is kept of it: what its models
//! said and did, and how it was judged. They are what the map and the pages beside it are
//! looked at with (`docs/loops/design.md`).

use chat::job::rounds::{self, Rounds};
use chat::job::{self, Item};
use chat::quest::asks;
use chat::quest::how::How;
use chat::quest::watch::Sign;
use chat::quest::{self, Nudge, Turn};
use chat::Wish;
use engine::{Called, Error, Format, Message, Role as Said, Toon};

use super::{Files, ago, called, roles};
use std::sync::Arc;

type Kept = Result<(), Error>;

pub const FILMS: &str = "Films to see page";
pub const FAHRENHEIT: &str = "Fahrenheit to Celsius Converter";
pub const PRIMES: &str = "Faster Primes";
pub const THINGS: &str = "Three Small Unrelated Things";
pub const TODO: &str = "To-do list in German";
pub const ANNA: &str = "Site for Anna's bakery";
pub const CHESS: &str = "Shortest Chess Printer";
const CLOCK: &str = include_str!("clock.html");

/// One answer of a model, so many minutes ago.
#[derive(Clone, Default)]
struct Act {
    ago: i64,
    said: &'static str,
    calls: Vec<Called>,
    reply: Option<&'static str>,
}

fn act(ago: i64, said: &'static str, calls: Vec<Called>) -> Act {
    Act { ago, said, calls, ..Act::default() }
}

fn ran(command: &str, came: &str) -> Called {
    Called::new("terminal.run", command, Ok(format!("{came}\n[exit 0]")))
}

fn wrote(file: &str, text: &str) -> Called {
    Called::new("files.write", &format!("{file}, <<<\n{text}\n>>>"), Ok(format!("wrote {file}, {} bytes", text.len())))
}

fn opened(what: &str, name: &str) -> Called {
    Called::new(&format!("{what}.open"), name, Ok("opened".into()))
}

/// One who worked on an item, with all that is kept of it.
struct Worked<'a> {
    quest: &'a str,
    job: &'a str,
    item: usize,
    role: &'a str,
    is_trying: bool,
    began: i64,
    /// So many minutes ago it was over, and how; none: it goes on.
    ended: Option<(i64, String)>,
    given: &'a str,
    acts: Vec<Act>,
}

impl Worked<'_> {
    fn keep(self, files: &Arc<dyn Files>) -> Kept {
        let n = quest::quest(files, self.quest)?.turns.len() + 1;
        let chat = if self.job.is_empty() { format!("{}.{n}", self.quest) } else { format!("{}.{}.{n}", self.job, self.item) };
        let mut messages = vec![Message { role: Said::Person, words: self.given.to_string(), at: ago(self.began) }];
        for act in &self.acts {
            let calls = act.calls.iter().map(|call| format!("{}({})", call.name, call.input)).chain(act.reply.map(|reply| format!("reply({reply})"))).collect();
            messages.push(Message { role: Said::Model, words: Toon.write(&vec![("think".into(), vec![act.said.to_string()]), ("act".into(), calls)]), at: ago(act.ago) });
            messages.extend(act.calls.iter().map(|call| Message { role: Said::Tool, words: call.write(), at: ago(act.ago) }));
        }
        files.append(&chat, &messages)?;
        let calls = self.acts.len() as u32;
        let turn = Turn {
            job: self.job.into(),
            item: self.item,
            is_trying: self.is_trying,
            role: self.role.into(),
            model: "local".into(),
            why: chat::which::ONE_MODEL.into(),
            chat,
            began: ago(self.began),
            ended: self.ended.as_ref().map(|(at, _)| ago(*at)),
            came: self.ended.map(|(_, came)| came).unwrap_or_default(),
            calls,
            sent: 17_700 * u64::from(calls),
            seconds: 60 * self.began.unsigned_abs() as u32 / 4,
            ..Turn::default()
        };
        quest::change(files, self.quest, |quest| Ok(quest.turns.push(turn)))
    }
}

/// What most have: who works on it now, with nothing said yet.
fn worked<'a>(quest: &'a str, job: &'a str, item: usize, role: &'a str) -> Worked<'a> {
    Worked { quest, job, item, role, is_trying: role == "tester", began: 3, ended: None, given: "Do this item, and hand it in.", acts: Vec::new() }
}

/// It was given, called so, and divided by the super agent, so many minutes ago.
fn given(files: &Arc<dyn Files>, wants: &str, name: &str, items: Vec<Item>, began: i64) -> Result<(String, String), Error> {
    let quest = quest::give(files, wants, &[])?.name;
    called(files, &quest, name)?;
    quest::change(files, &quest, |quest| Ok(quest.began = ago(began)))?;
    let list = items.iter().map(|item| format!("- item: {}\n  - by: {}\n  - done when: {}", item.what, item.role, item.done_when)).collect::<Vec<_>>().join("\n");
    let start = Called::new("job.start", &format!("\n{list}\n- called: {name}"), Ok(format!("started, with {}", items.len())));
    let lead = Act { ago: began - 2, said: "I give this out as it was said, and say of each part when it is done.", calls: vec![start], ..Act::default() };
    Worked { began, ended: Some((began - 3, How::Decided.with(""))), given: wants, acts: vec![lead], ..worked(&quest, "", 0, "super-agent") }.keep(files)?;
    // (Every sentence of what they said is what each item is for.)
    let from: Vec<usize> = (1..=job::sentences(wants).len()).collect();
    let items = items.into_iter().map(|item| Item { from: from.clone(), ..item }).collect();
    let job = job::start(files, &quest, wants, items, &[], &roles())?.name;
    Ok((quest, job))
}

fn item(what: &str, role: &str, needs: &[usize], when: &str) -> Item {
    Item::new(what, &[1], role, needs, when)
}

/// This item is worked on now.
fn begins(files: &Arc<dyn Files>, job: &str, n: usize) -> Kept {
    job::change(files, job, |job| job.begin(n)).map(|_| ())
}

/// A page of the app: it waits for the model, or for a yes.
pub fn films(files: &Arc<dyn Files>, needs_you: bool) -> Kept {
    let role = chat::roles::Role { name: "app".into(), description: String::new(), calls: Vec::new(), missing: None };
    let wants = "Make a page in this app where I keep films to see, with a title and whether I saw it.";
    let quest = quest::give(files, wants, &[])?.name;
    called(files, &quest, FILMS)?;
    quest::change(files, &quest, |quest| Ok(quest.began = ago(64)))?;
    let one = item("A page Films to see", "app", &[], "a film can be added, and is there after a new start");
    let job = job::start(files, &quest, wants, vec![one], &[], &[role].into_iter().chain(roles()).collect::<Vec<_>>())?.name;
    begins(files, &job, 1)?;
    Worked { began: 6, acts: vec![act(5, "I look at how a page of this app is written.", vec![opened("skills", "app-change")])], ..worked(&quest, &job, 1, "app") }.keep(files)?;
    if needs_you {
        let text = "# Films to see\n\n## content\n- form: films\n- film-line: films";
        let thing = asks::thing(&Wish::Create { kind: "page".into(), name: "films-to-see".into(), text: text.into() }).expect("a new page is asked about");
        let question = asks::of_work(files, &quest, Some((job, 1)), thing)?;
        quest::change(files, &quest, |quest| Ok(quest.questions.push(question)))?;
    }
    Ok(())
}

/// A small page that is made; or made again, since the person sent it back; or done.
pub fn fahrenheit(files: &Arc<dyn Files>, how: Fahrenheit) -> Kept {
    let one = item("A page that turns Fahrenheit into Celsius", "builder", &[], "typing 212 shows 100");
    let (quest, job) = given(files, "Make a page where I type degrees in Fahrenheit and see them in Celsius.", FAHRENHEIT, vec![one], 40)?;
    let made = |began: i64| Worked { began, ended: Some((began - 4, How::HandedIn.with(""))), acts: vec![Act { reply: Some("index.html turns what is typed into Celsius."), ..act(began - 4, "It is small enough for one file.", vec![wrote("index.html", "<input id=\"f\">\n<output id=\"c\"></output>")]) }], ..worked(&quest, &job, 1, "builder") };
    if how == Fahrenheit::Made {
        begins(files, &job, 1)?;
        return worked(&quest, &job, 1, "builder").keep(files);
    }
    made(34).keep(files)?;
    let showed = Called::new("preview.type", "212", Ok("The page shows 100.".into()));
    Worked { began: 29, ended: Some((27, How::Right.with(""))), acts: vec![Act { reply: Some("It is right."), ..act(28, "I type 212 and look.", vec![showed.clone()]) }], ..worked(&quest, &job, 1, "tester") }.keep(files)?;
    job::change(files, &job, |job| {
        job.begin(1)?;
        job.did(1, "builder", "index.html turns what is typed into Celsius.")?;
        job.right(1, "tester", "I typed 212, and it showed 100.", std::slice::from_ref(&showed))?;
        job.end("A page turns Fahrenheit into Celsius while you type.")
    })?;
    let told = quest::depth::Told { nutshell: "The page turns Fahrenheit into Celsius while you type. Somebody else typed 212 and saw 100 [1.1].".into(), ..Default::default() };
    quest::change(files, &quest, |quest| {
        (quest.told, quest.ended) = (Some(told), Some(ago(26)));
        Ok(())
    })?;
    if how == Fahrenheit::SentBack {
        quest::send_back(files, &quest, "1.1", "Write the unit behind it")?;
        let job = format!("{quest}-2");
        begins(files, &job, 1)?;
        Worked { began: 2, ..worked(&quest, &job, 1, "builder") }.keep(files)?;
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
pub enum Fahrenheit {
    Made,
    SentBack,
    Done,
}

/// It goes round by round: the best is the second, and the fourth waits for the model.
pub fn primes(files: &Arc<dyn Files>) -> Kept {
    let mut one = item("primes.py is as fast as it can be", "builder", &[], "it prints the same primes as before, and faster");
    one.rounds = Some(Rounds::of("ms for the primes up to 200,000"));
    let items = rounds::with_measures(vec![one], 1).map_err(Error::Machine)?;
    let (quest, job) = given(files, "Make primes.py faster. It must print the same primes.", PRIMES, items, 62)?;
    let measure = ran("sh measure/run.sh", "319");
    super::right(files, &job, 1, "It runs primes.py three times and prints the middle.", "It gave 319, and 318 the second time.", &measure)?;
    job::change(files, &job, |job| job.measure_is(2, [("measure/run.sh".to_string(), "python3 measure/time.py".to_string())].into()))?;
    let each = [(319., ""), (46.4, "Only odd numbers are looked at."), (22.7, "What is no prime is crossed out in one go."), (25.7, "The numbers are kept as bits.")];
    for (round, (number, did)) in each.into_iter().enumerate() {
        let at = 40 - 9 * round as i64;
        if round > 0 {
            job::change(files, &job, |job| {
                job.round_is_there(2, 2, 3)?;
                job.begin(2)?;
                job.did(2, "builder", did)
            })?;
            Worked { began: at + 5, ended: Some((at + 1, How::HandedIn.with(""))), acts: vec![Act { reply: Some(did), ..act(at + 2, did, vec![ran("python3 primes.py", "17984 primes")]) }], ..worked(&quest, &job, 2, "builder") }.keep(files)?;
        }
        job::change(files, &job, |job| job.measured(2, Ok(vec![number, number, number]), &ago(at), 2))?;
    }
    job::change(files, &job, |job| {
        job.round_is_there(2, 2, 3)?;
        job.begin(2)
    })?;
    worked(&quest, &job, 2, "builder").keep(files)
}

/// Three things that need nothing of each other: one is seen and good, one is made, and one comes after it.
pub fn things(files: &Arc<dyn Files>) -> Kept {
    let wants = "Three small things that have nothing to do with each other: a Python program that rolls two dice, a web page that shows the time in big digits, and a text file with ten names for a cat.";
    let items = vec![
        item("Create roll_two_dice.py, a Python program that rolls two dice", "builder", &[], "Running python3 roll_two_dice.py with no arguments prints two dice values, each a whole number from 1 to 6 inclusive; repeated runs can show different values"),
        item("Create big_clock.html, a web page that shows the time in big digits", "builder", &[], "Opening big_clock.html shows the current time in digits at least 64px tall; the shown time updates every second without reloading the page"),
        item("Create cat_names.txt, a text file with ten names for a cat", "builder", &[2], "cat_names.txt has ten different names, a line each"),
    ];
    let (quest, job) = given(files, wants, THINGS, items, 61)?;
    let dice = "import random\n\nprint(random.randint(1, 6), random.randint(1, 6))";
    Worked { began: 50, ended: Some((44, How::HandedIn.with(""))), acts: vec![act(47, "One line is enough for this.", vec![wrote("roll_two_dice.py", dice)]), Act { reply: Some("roll_two_dice.py prints two numbers from 1 to 6."), ..act(44, "It is run once.", vec![ran("python3 roll_two_dice.py", "3 5")]) }], ..worked(&quest, &job, 1, "builder") }.keep(files)?;
    let rolls = "5 2\n4 4\n3 5\n1 6\n6 3\n2 6\n5 2\n4 6\n1 2\n6 1\n5 6\n3 3\n2 4\n1 1\n6 6\n4 1\n5 3\n2 2\n3 6\n6 4";
    let rolled = ran("cp roll_two_dice.py /tmp/roll_two_dice.py && for i in $(seq 1 20); do python3 /tmp/roll_two_dice.py; done", rolls);
    let saw = "Running python3 roll_two_dice.py with no arguments prints two dice values, each 1 to 6 inclusive, and repeated runs can differ. I copied roll_two_dice.py to /tmp and ran it 20 times; every run printed exactly two whole numbers in range, with many different pairs across runs.";
    let tried = vec![act(43, "I look at what is there first.", vec![opened("files", "roll_two_dice.py"), opened("files", "README.md"), opened("skills", "developer")]), act(42, "Trying the dice program as specified: copying it to /tmp and running repeated trials to check range and variation.", vec![rolled.clone()]), Act { reply: Some("right"), ..act(42, "All twenty are in range.", Vec::new()) }];
    Worked { began: 44, ended: Some((42, How::Right.with(""))), acts: tried, ..worked(&quest, &job, 1, "tester") }.keep(files)?;
    job::change(files, &job, |job| {
        job.begin(1)?;
        job.did(1, "builder", "roll_two_dice.py prints two numbers from 1 to 6.")?;
        job.right(1, "tester", saw, &[rolled])
    })?;
    job::change(files, &job, |job| {
        job.hear("The clock: green digits on black, and without the seconds.", &ago(32))?;
        job.put_to(2);
        job.were_read(&[2], "it is put to the clock");
        job.begin(2)
    })?;
    let acts = vec![
        act(16, "I look at the folder.", vec![Called::new("files.look", "", Err("no tool is named files.look".into()))]),
        act(15, "I open what is there, and how a page is made.", vec![opened("files", "README.md"), opened("files", "roll_two_dice.py"), opened("skills", "web-app"), opened("skills", "skeleton")]),
        act(11, "I write the page.", vec![Called::new("files.write", "<<<\n<!DOCTYPE html>\n>>>", Err("the path was missing".into()))]),
        act(8, "Building your green-on-black big clock: no seconds, digits at least 64px, updating each second.", vec![wrote("big_clock.html", CLOCK.trim_end())]),
    ];
    Worked { began: 17, acts, given: "Create big_clock.html, a web page that shows the time in big digits.\n\nThe person said since: “The clock: green digits on black, and without the seconds.” That counts first.\n\nDone when: opening big_clock.html shows the current time in digits at least 64px tall; the shown time updates every second without reloading the page.", ..worked(&quest, &job, 2, "builder") }.keep(files)
}

/// It was found wrong, and is made again.
pub fn todo(files: &Arc<dyn Files>) -> Kept {
    let one = item("todo.py, a to-do list for the command line, in German", "builder", &[], "All that todo.py prints is in German, also when something typed is wrong");
    let wants = "Make a to-do list for the command line in Python, todo.py, with add, list and done. It keeps the tasks in a file beside it. A task that is done stays in the list with an x before it. My mother uses it too, so all that it prints is in German.";
    let (quest, job) = given(files, wants, TODO, vec![one], 75)?;
    let text = "import sys\n\ndef done(n):\n    if n not in tasks:\n        print(f\"error: no task {n}\")\n        sys.exit(1)";
    Worked { began: 30, ended: Some((20, How::HandedIn.with(""))), acts: vec![act(26, "I write the list and its file.", vec![wrote("todo.py", text)]), Act { reply: Some("All that it prints is German."), ..act(20, "I add a task and list it.", vec![ran("python3 todo.py add Brot", "Gemerkt: Brot")]) }], ..worked(&quest, &job, 1, "builder") }.keep(files)?;
    let failed = Called::new("terminal.run", "cd /tmp/try && python3 todo.py done 99", Ok("error: no task 99\n[exit 1]".into()));
    let saw = "I ran done with a number that no task has. It said ‘error: no task 99’, in English. It should say so in German.";
    Worked { began: 19, ended: Some((12, How::Wrong.with(""))), acts: vec![act(15, "I use it as the mother would.", vec![ran("cd /tmp/try && python3 todo.py list", "1 Brot")]), Act { reply: Some(saw), ..act(13, "And with a number that is not there.", vec![failed.clone()]) }], ..worked(&quest, &job, 1, "tester") }.keep(files)?;
    job::change(files, &job, |job| {
        job.begin(1)?;
        job.did(1, "builder", "All that it prints is German.")?;
        job.wrong(1, "tester", "an error is in English", 3)?;
        job.begin(1)
    })?;
    Worked { began: 4, acts: vec![act(3, "I look where it says that.", vec![opened("files", "todo.py")])], ..worked(&quest, &job, 1, "builder") }.keep(files)
}

/// Five pages: one is good, one waits to be tried, one is made, and two come after.
pub fn anna(files: &Arc<dyn Files>) -> Kept {
    let page = |name: &str, needs: &[usize]| item(&format!("The page: {name}"), "builder", needs, "it is read with ease on a phone");
    let items = vec![page("Front page", &[]), page("Breads", &[]), page("Order form", &[]), page("Opening hours", &[]), page("Way there", &[])];
    let (quest, job) = given(files, "Make a small site for Anna's bakery: a front page, the breads, a form to order, the opening hours, and the way there.", ANNA, items, 70)?;
    let looked = Called::new("preview.look", "/", Ok("Anna's bakery. Mon to Sat, 7 to 13".into()));
    super::right(files, &job, 1, "index.html is there.", "At 375 wide the name, the hours and the address can be read.", &looked)?;
    Worked { began: 40, ended: Some((33, How::HandedIn.with(""))), acts: vec![act(35, "The front page first.", vec![wrote("index.html", "<h1>Anna's bakery</h1>")])], ..worked(&quest, &job, 1, "builder") }.keep(files)?;
    Worked { began: 32, ended: Some((29, How::Right.with(""))), acts: vec![act(30, "I look at it on a phone.", vec![looked])], ..worked(&quest, &job, 1, "tester") }.keep(files)?;
    job::change(files, &job, |job| {
        job.begin(2)?;
        job.did(2, "builder", "breads.html has the seven days.")
    })?;
    Worked { began: 24, ended: Some((12, How::HandedIn.with(""))), ..worked(&quest, &job, 2, "builder") }.keep(files)?;
    worked(&quest, &job, 2, "tester").keep(files)?;
    begins(files, &job, 3)?;
    Worked { began: 9, ..worked(&quest, &job, 3, "builder") }.keep(files)
}

/// Something was off with it: the super agent told the builder so, and the person had said something about the same.
pub fn chess(files: &Arc<dyn Files>) -> Kept {
    let one = item("chess.py prints a chess board, as short as it can be", "builder", &[], "it prints the board, and no shorter one was found in three rounds");
    let (quest, job) = given(files, "Write the shortest program that prints a chess board.", CHESS, vec![one], 90)?;
    job::change(files, &job, |job| {
        job.hear("There is no chess.py yet. Write it first, plainly, then measure it.", &ago(48))?;
        job.were_read(&[2, 3], "it is told");
        job.begin(1)
    })?;
    Worked { began: 20, acts: vec![act(14, "I write it plainly first.", vec![wrote("chess.py", "print(board())")])], ..worked(&quest, &job, 1, "builder") }.keep(files)?;
    let chat = quest::quest(files, &quest)?.turns.last().map(|turn| turn.chat.clone()).unwrap_or_default();
    let nudge = Nudge { job, item: 1, is_trying: false, chat, sign: Sign::Outside, fact: "chess.py was changed, and this is not about it.".into(), what: "chess.py".into(), did: How::Told.with("Put it back as it was: delete the chess.py just written and make no other changes outside measure/."), by: quest::By::SuperAgent, helped: None, round: 0, at: ago(11) };
    quest::change(files, &quest, |quest| Ok(quest.nudges.push(nudge)))
}

/// One of many, in one of the ways they stand.
#[derive(Clone, Copy, PartialEq)]
pub enum Small {
    IsMade,
    IsTried,
    SuperAgent,
    Stopped,
    NotBegun,
}

pub fn small(files: &Arc<dyn Files>, name: &str, how: Small, began: i64) -> Kept {
    let one = item(name, "builder", &[], "it is there");
    let (quest, job) = given(files, &format!("{name}, please."), name, vec![one], began)?;
    let made = || Worked { began: 20, ended: Some((14, How::HandedIn.with(""))), ..worked(&quest, &job, 1, "builder") }.keep(files);
    match how {
        Small::NotBegun => Ok(()),
        Small::IsMade | Small::Stopped => {
            begins(files, &job, 1)?;
            worked(&quest, &job, 1, "builder").keep(files)?;
            if how == Small::Stopped { quest::stop(files, &quest, "") } else { Ok(()) }
        }
        Small::IsTried => {
            job::change(files, &job, |job| {
                job.begin(1)?;
                job.did(1, "builder", "It is there.")
            })?;
            made()?;
            worked(&quest, &job, 1, "tester").keep(files)
        }
        Small::SuperAgent => {
            made()?;
            let looked = Called::new("preview.look", "/", Ok("it is there".into()));
            super::right(files, &job, 1, "It is there.", "I saw it.", &looked)?;
            Worked { began: 12, ended: Some((8, How::Right.with(""))), ..worked(&quest, &job, 1, "tester") }.keep(files)?;
            worked(&quest, &job, 0, "super-agent").keep(files)
        }
    }
}

/// Twelve and more, of which only the first asks.
pub fn many(files: &Arc<dyn Files>, count: usize) -> Kept {
    films(files, true)?;
    chess(files)?;
    things(files)?;
    primes(files)?;
    anna(files)?;
    let small_ones = [("Habit tracker", Small::IsTried), ("Warmer dark look", Small::SuperAgent), ("Recipes on one page", Small::IsMade), ("A faster shop page", Small::IsMade), ("Timer for the oven", Small::Stopped), ("Shorten Fahrenheit Converter", Small::IsMade), ("Reading", Small::NotBegun)];
    let more = "Photos by year|Tidy the notes page|Words of the week|A quieter bell|Bus times page|Letters to Anna, sorted|Split the shared bill|Seeds for March|Bigger buttons|Spanish for the timer|Old recipes, scanned|Names of the birds|A map of the garden|Backup of the notes|Weekly summary|Guest list|Rename the holiday pictures|Water the plants page";
    let more = more.split('|').enumerate().map(|(at, name)| (name, if at % 5 == 0 { Small::IsTried } else if at % 7 == 3 { Small::Stopped } else { Small::NotBegun }));
    let every = small_ones.into_iter().chain(more).take(count.saturating_sub(5));
    every.enumerate().try_for_each(|(at, (name, how))| small(files, name, how, 56 - at as i64))
}
