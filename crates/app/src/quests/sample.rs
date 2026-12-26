//! sample.rs: missions to look at, one of each way they stand: for `dry --check`, which draws the page with them, and
//! for pictures of it (`DRY_SAMPLE=files dry --picture …`, of a build that is no release). They are kept by the chat's own functions and read
//! by the page's own, so a sample is a mission as it can really be; only its computer is made up.

use std::sync::{Arc, LazyLock};

use chat::folder::Run;
use chat::mission::list::{Item, Mark, Size};
use chat::mission::{self, Agent, LEADS, May, Mission, Question, Stands, State, Status, Used};
use chat::quest::moment::{Does, Moment};
use chat::quest::trace::{self, Prompt, Trace};
use dry_core::ui::{LANGUAGES, Language};
use engine::inference::took::{Plan, Took};
use engine::room::Sent;
use engine::{Markdown, Memory, Message, Role, Store as Files};

use super::files::{File, Folder};
use super::missions::{self, Around, Page};
use crate::tasks::{Opened, Shown};

/// The time the samples count back from, read once: `--check` draws one sample many times and says what moved.
static NOW: LazyLock<chrono::DateTime<chrono::Local>> = LazyLock::new(chrono::Local::now);

const SHOP: &str = "a-small-shop-for-old";
const FLAT: &str = "find-every-flat-that-has";
const TEA: &str = "a-tea-timer-for-the";
const CAT: &str = "ten-names-for-a-cat-in-a";

/// Each way the page can stand, with what it is called.
pub const EVERY: [(&str, Sample); 28] = [
    ("empty", Sample { scene: Scene::Nothing, ..PLAIN }),
    ("no-model", Sample { is_modelless: true, ..PLAIN }),
    ("begun", Sample { scene: Scene::Begun, ..PLAIN }),
    ("work", PLAIN),
    ("log", opens(None, None)),
    ("worker", Sample { step: 4, ..opens(Some("page"), None) }),
    ("status", opens(Some("cart"), None)),
    ("goal", opens(None, Some("goal"))),
    ("worker-goal", opens(Some("cart"), Some("goal"))),
    ("files", opens(None, Some("files"))),
    ("file", Sample { file: "shop/cart.py", ..opens(None, Some("files")) }),
    ("file-gone", Sample { file: "notes.txt", ..opens(None, Some("files")) }),
    ("folder-large", Sample { is_large: true, file: "pictures/", ..opens(None, Some("files")) }),
    ("actions", Sample { step: 3, ..opens(None, Some("actions")) }),
    ("preview", opens(None, Some("preview"))),
    ("terminal", opens(None, Some("terminal"))),
    ("numbers", opens(None, Some("numbers"))),
    ("worker-numbers", opens(Some("page"), Some("numbers"))),
    ("prompt", Sample { step: 2, ..opens(Some("page"), Some("prompt")) }),
    ("asks", Sample { asks: Asks::Choice, ..PLAIN }),
    ("asks-opened", Sample { asks: Asks::Choice, ..opens(None, None) }),
    ("asks-command", Sample { asks: Asks::Command, ..PLAIN }),
    ("stuck", Sample { is_stuck: true, ..opens(Some("till"), None) }),
    ("wrong", Sample { asks: Asks::Wrong, ..PLAIN }),
    ("stopped", Sample { asks: Asks::Stopped, ..opens(None, None) }),
    ("thirty", Sample { scene: Scene::Many, ..PLAIN }),
    ("done", Sample { scene: Scene::Done, ..PLAIN }),
    ("done-opened", Sample { scene: Scene::Done, mission: TEA, page: Some("goal"), is_open: true, ..PLAIN }),
];

const PLAIN: Sample = Sample { scene: Scene::Shop, asks: Asks::Nothing, is_stuck: false, is_large: false, is_modelless: false, is_open: false, mission: SHOP, item: None, page: None, step: 0, file: "" };

const fn opens(item: Option<&'static str>, page: Option<&'static str>) -> Sample {
    Sample { is_open: true, item, page, ..PLAIN }
}

#[derive(Clone, Copy, PartialEq)]
enum Scene {
    Nothing,
    /// Given a moment ago: nobody has said yet what it is to have.
    Begun,
    Shop,
    /// Thirty at work.
    Many,
    Done,
}

#[derive(Clone, Copy, PartialEq)]
enum Asks {
    Nothing,
    Choice,
    Command,
    /// It could not go on.
    Wrong,
    /// By the person.
    Stopped,
}

#[derive(Clone, Copy)]
pub struct Sample {
    scene: Scene,
    asks: Asks,
    is_stuck: bool,
    is_large: bool,
    is_modelless: bool,
    is_open: bool,
    mission: &'static str,
    item: Option<&'static str>,
    page: Option<&'static str>,
    /// What is unfolded: none is 0.
    step: usize,
    file: &'static str,
}

/// The sample that the environment names, in place of what the state has.
#[cfg(debug_assertions)]
pub fn wanted() -> Option<Sample> {
    let name = std::env::var("DRY_SAMPLE").ok()?;
    EVERY.iter().find(|(known, _)| *known == name).map(|(_, sample)| *sample)
}

impl Sample {
    pub fn shown(self) -> Shown {
        self.shown_in(&LANGUAGES[0], 0)
    }

    /// The same a few steps later: each does something else at that moment.
    pub fn shown_at(self, step: usize) -> Shown {
        self.shown_in(&LANGUAGES[0], step)
    }

    pub fn shown_in(self, say: &'static Language, step: usize) -> Shown {
        let files: Arc<dyn Files> = Arc::new(Markdown::new(Arc::new(Memory::default())));
        self.fill(&files).expect("the sample is one the chat's own functions take");
        let some = |words: &str| Some(words.to_string()).filter(|words| !words.is_empty());
        let opened = match self.is_open {
            true => Opened { quest: some(self.mission), item: self.item.and_then(some), page: self.page.and_then(some), step: Some(self.step).filter(|step| *step > 0), file: some(self.file), all: false },
            false => Opened::default(),
        };
        let around = MadeUp { sample: self, step };
        let page = Page { files: &files, around: &around, opened: &opened, say };
        Shown::of(missions::told(&page, self.is_modelless, &mut Vec::new()), &opened, None, say)
    }

    fn fill(self, files: &Arc<dyn Files>) -> Result<(), engine::Error> {
        if self.scene == Scene::Nothing {
            return Ok(());
        }
        tea(files)?;
        cat(files)?;
        match self.scene {
            Scene::Begun => begin(files, SHOP, SHOP_WORDS, 0, |_| {}),
            Scene::Many => many(files),
            Scene::Shop => {
                flat(files)?;
                shop(files, self)
            }
            _ => Ok(()),
        }
    }
}

// ── What is made up ──────────────────────────────────────────────────────

/// The computer of the samples.
struct MadeUp {
    sample: Sample,
    step: usize,
}

const CALLS: [(&str, &str); 4] = [("terminal.run", "python3 test_cart.py"), ("files.edit", "shop/cart.py"), ("preview.look", "/cart, 390"), ("files.open", "shop/page.html")];

const CART_BEFORE: &str = "\"\"\"The cart: what somebody wants to buy.\"\"\"\n\n\nclass Cart:\n    def __init__(self):\n        self.lines = []\n\n    def add(self, book):\n        self.lines.append(book)\n\n    def count(self):\n        return len(self.lines)\n\n    def total(self):\n        return sum(book[\"price\"] for book in self.lines)\n\n\ndef empty():\n    return Cart()\n";
const CART_NOW: &str = "\"\"\"The cart: what somebody wants to buy.\"\"\"\n\n\nclass Cart:\n    def __init__(self):\n        self.lines = {}\n\n    def add(self, book):\n        line = self.lines.setdefault(book[\"id\"], {\"book\": book, \"many\": 0})\n        line[\"many\"] += 1\n\n    def remove(self, book):\n        self.lines.pop(book[\"id\"], None)\n\n    def count(self):\n        return sum(line[\"many\"] for line in self.lines.values())\n\n    def total(self):\n        return sum(line[\"book\"][\"price\"] * line[\"many\"] for line in self.lines.values())\n\n\ndef empty():\n    return Cart()\n";
const NOTES: &str = "ask about the till\nprices with cents\n";

impl MadeUp {
    fn files(&self) -> Vec<(String, Option<String>, Option<String>)> {
        let same = |path: &str, text: &str| (path.to_string(), Some(text.to_string()), Some(text.to_string()));
        let mut files = vec![
            same("README.md", "# The shop\n\npython3 -m shop\n"),
            same("docs/books.md", "How a book is written down.\n"),
            ("notes.txt".into(), Some(NOTES.into()), None),
            ("shop/cart.py".into(), Some(CART_BEFORE.into()), Some(CART_NOW.into())),
            same("shop/books.py", "BOOKS = []\n"),
            ("shop/page.html".into(), None, Some("<h1>Cart</h1>\n<p>Nothing in it yet.</p>\n".into())),
            ("test_cart.py".into(), None, Some("import unittest\n\nfrom shop.cart import empty\n".into())),
            same("pictures/shelf.png", "x"),
        ];
        if self.sample.is_large {
            files.extend((1..=420).map(|n| same(&format!("pictures/book-{n:03}.png"), "x")));
        }
        files
    }
}

impl Around for MadeUp {
    fn moment(&self, mission: &str, agent: &str) -> Option<Moment> {
        if mission != SHOP || agent == "search" && self.step % 2 == 1 {
            return None;
        }
        let (call, given) = CALLS[(self.step + agent.len()) % CALLS.len()];
        let does = match (self.step + agent.len()) % 5 {
            3 => Does::Thinks,
            4 => Does::Writes,
            _ => Does::Runs(call.into()),
        };
        let words = matches!(does, Does::Runs(_)).then(|| given.to_string());
        Some(Moment { chat: format!("{mission}.{agent}"), does, since: chrono::Local::now().to_rfc3339(), heard: None, words, last: None, goal: None, open: None })
    }

    fn folder(&self, _: &Mission, _: Option<&Agent>) -> Folder {
        let mut files: Vec<File> = self.files().into_iter().map(|(path, was, is)| File::of(path, was.as_deref().map(str::as_bytes), is.as_deref().map(str::as_bytes))).collect();
        files.sort_by(|one, other| one.path.cmp(&other.path));
        Folder { files, by_tools: 43 }
    }

    fn texts(&self, _: &Mission, _: Option<&Agent>, file: &str) -> (Option<String>, Option<String>) {
        self.files().into_iter().find(|(path, ..)| path == file).map(|(_, was, is)| (was, is)).unwrap_or_default()
    }

    fn runs(&self, mission: &Mission) -> Vec<Run> {
        let run = |name: &str, command: &str, state: &str, code: Option<i32>, ports: &[u16], last: &str| Run { name: name.into(), command: command.into(), folder: "/home/you/shop".into(), state: state.into(), code, ports: ports.to_vec(), last: last.lines().map(str::to_string).collect() };
        match mission.name.as_str() {
            SHOP => vec![
                run("shop", "python3 -m shop --port $PORT", "running", None, &[5412], "Listening on 127.0.0.1:5412\nGET / 200\nGET /cart 200"),
                run("watch", "python3 watch.py shop", "running", None, &[], "watching 4 files"),
                run("old-server", "python3 server.py", "ended", Some(1), &[], "Traceback (most recent call last):\n  File \"server.py\", line 3, in <module>\nModuleNotFoundError: No module named 'shop'"),
            ],
            _ => Vec::new(),
        }
    }

    fn picture(&self, _: &Mission) -> Option<(String, String)> {
        Some(("pebbles-light".into(), "look-2.png, at 10:04:05".into()))
    }
}

fn ago(minutes: i64) -> String {
    (*NOW - chrono::Duration::minutes(minutes)).format("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

fn begin(files: &Arc<dyn Files>, name: &str, wants: &str, minutes: i64, how: impl FnOnce(&mut Mission)) -> Result<(), engine::Error> {
    let begun = mission::begin(files, wants, None, May { folder: true, ..May::default() }, Vec::new(), None)?;
    assert_eq!(begun.name, name, "the samples name it so");
    mission::change(files, name, |mission| {
        mission.began = ago(minutes);
        mission.crew[0].began = ago(minutes);
        how(mission);
        Ok(())
    })
}

fn item(n: usize, what: &str, mark: Mark, size: Size, calls: u32, when: &str) -> Item {
    Item { n, what: what.into(), mark, size: Some(size), calls: Some(calls), when: when.into(), ..Item::default() }
}

fn made(n: usize, what: &str, size: Size, calls: u32, took: u32, when: &str, seen: &str) -> Item {
    Item { took: Some(took), seen: seen.into(), ..item(n, what, Mark::Made, size, calls, when) }
}

fn agent(name: &str, role: &str, parent: &str, item: usize, stands: Stands, calls: u32, seconds: u32) -> Agent {
    let ended = stands.is_over().then(|| ago(9));
    let used = Used { read: u64::from(calls) * 14_200, cached: u64::from(calls) * 12_900, wrote: u64::from(calls) * 410, seconds };
    Agent { name: name.into(), role: role.into(), parent: parent.into(), item: Some(item), stands, began: ago(20), ended, calls, of_goal: calls, used, ..Agent::default() }
}

// ── The missions ─────────────────────────────────────────────────────────

const SHOP_WORDS: &str = "A small shop for old books on one page: a list, a cart, a search, and paying at the counter. Python alone, no packages. It has to work on a phone.";

fn shop(files: &Arc<dyn Files>, sample: Sample) -> Result<(), engine::Error> {
    begin(files, SHOP, SHOP_WORDS, 34, |mission| {
        mission.paper.goal = "A small shop for old books. Somebody finds a book, puts it in the cart and pays for it at the counter.".into();
        mission.paper.direction = format!("{}: The prices with cents, please.", mission::short_time(&ago(21)));
        mission.paper.way = "One feature after the other, each with a test of its own. The list is the base of all.".into();
        mission.paper.seen = "- Two books may have the same title: they are told apart by their number.".into();
        mission.paper.next = "When the cart is there: paying at the counter, then the receipt.".into();
        mission.paper.ideas = vec![
            Item { who: "books".into(), ..made(1, "The list of books", Size::Small, 12, 9, "says(python3 test_books.py): OK", "python3 test_books.py: Ran 4 tests, OK") },
            Item { who: "cart".into(), needs: vec![1], ..item(2, "The cart", Mark::AtWork, Size::Middle, 40, "says(python3 test_cart.py): OK + looked(390)") },
            Item { who: "search".into(), needs: vec![1], ..item(3, "The search", Mark::AtWork, Size::Small, 14, "says(python3 test_search.py): OK") },
            Item { needs: vec![2], ..item(4, "Paying at the counter", Mark::Open, Size::Large, 70, "says(python3 test_till.py): OK") },
            Item { needs: vec![4], ..item(5, "A receipt to print", Mark::Open, Size::Small, 10, "looked(390)") },
        ];
        mission.paper.ideas[0].needs.clear();
        let leads = &mut mission.crew[0];
        (leads.stands, leads.calls, leads.used) = (Stands::Rests, 11, Used { read: 171_000, cached: 150_000, wrote: 5_100, seconds: 62 });
        let status = Status { done: "adding and removing".into(), now: "the total with cents".into(), next: "the page at 390 px".into(), at: ago(4), ..Status::default() };
        let cart = Agent {
            goal: "The cart: books are added and removed, and the total is right.".into(),
            pad: vec![made(1, "Adding, removing and the total", Size::Small, 12, 10, "says(python3 test_cart.py): OK", "python3 test_cart.py: Ran 6 tests, OK"), item(2, "The cart's page", Mark::AtWork, Size::Small, 14, "looked(390)"), item(3, "The number beside the cart", if sample.is_stuck { Mark::Stuck } else { Mark::AtWork }, Size::Small, 8, "holds(shop/page.html): cart-count")],
            status: Some(status),
            ..agent("cart", "lead", LEADS, 2, Stands::Rests, 14, 96)
        };
        let till = Agent { goal: "The number of books beside the cart, on each page.".into(), came: "The list's page is made by books.py, which is not mine to change. It has to say where the number may stand.".into(), ..agent("till", "worker", "cart", 3, if sample.is_stuck { Stands::Stuck } else { Stands::AtWork }, 7, 48) };
        mission.crew.extend([
            Agent { came: "The list is there: python3 test_books.py says OK.".into(), ..agent("books", "lead", LEADS, 1, Stands::Done, 9, 71) },
            cart,
            Agent { status: Some(Status { now: "words in a title that are cut off".into(), at: ago(2), ..Status::default() }), ..agent("search", "lead", LEADS, 3, Stands::AtWork, 8, 55) },
            Agent { goal: "The cart's page: what is in it, how many, the total, and a way to take one out.".into(), has_copy: true, ..agent("page", "worker", "cart", 2, Stands::AtWork, 5, 31) },
            till,
        ]);
        (mission.opens, mission.is_open, mission.port) = ("python3 -m shop --port $PORT".into(), true, Some(5412));
        match sample.asks {
            Asks::Nothing => {}
            Asks::Choice => mission.asked.push(Question { from: "cart".into(), what: "May a book be in the cart twice, or is there only one of each?".into(), answers: vec!["One of each".into(), "As many as they like".into()], at: ago(3), ..Question::default() }),
            Asks::Command => {
                mission.cannot_hold = "bwrap is there, and the system refuses it (bwrap: setting up uid map: Permission denied). Only programs with an AppArmor profile may do that on this system, and it seems to have none.".into();
                mission.asked.push(Question { from: "page".into(), what: "May this run?".into(), answers: vec!["yes".into(), "no".into()], command: Some("python3 -m pip install pillow".into()), at: ago(3), ..Question::default() });
            }
            Asks::Wrong => mission.state = State::Stopped("the program claude is not signed in".into()),
            Asks::Stopped => mission.state = State::Stopped(String::new()),
        }
    })?;
    let say = |role: Role, minutes: i64, words: &str| Message { role, words: words.into(), at: ago(minutes) };
    let (person, model, tool, engine) = (Role::Person, Role::Model, Role::Tool, Role::Engine);
    files.append(&format!("{SHOP}.{LEADS}"), &[
        say(person, 34, "Begin."),
        say(model, 33, "think [\"The folder has a list of books already. I look at it before I write the ideas.\"]\nact [files.open(README.md)]"),
        say(tool, 33, "files.open(README.md) → # The shop\n\npython3 -m shop"),
        say(model, 31, "think [\"Five features. The list is the base of all, the cart and the search can go on side by side.\"]\nact [agent.make(cart, lead, The cart, 2)]"),
        say(tool, 31, "agent.make(cart, lead, The cart, 2) → made: it begins now"),
        say(person, 21, "From the person: The prices with cents, please. (letter 3)"),
        say(model, 21, "think [\"That is for the cart's total, so I tell cart.\"]\nact [agent.say(cart, The prices have cents.)]"),
        say(tool, 21, "agent.say(cart, The prices have cents.) → said"),
        say(engine, 9, "From books, done: The list is there: `python3 test_books.py` says OK. (letter 6)"),
        say(engine, 4, "From cart, how it stands: done: adding and removing\nnow: the total with cents\nnext: the page at 390 px (letter 8)"),
        say(model, 4, "think [\"Both go well.\"]\nact [reply(The list is made and proved. The cart goes on as it should; I wait for it and for the search.)]"),
    ])?;
    files.append(&format!("{SHOP}.cart"), &[
        say(person, 30, "From super-agent, who made you: The cart: books are added and removed, and the total is right.\n\nIt is made when: says(python3 test_cart.py): OK + looked(390)"),
        say(model, 29, "think [\"First the rules with a test, then the page. The page and the number beside it can be made at once.\"]\nact [files.write(test_cart.py, <<<\nimport unittest\n\nfrom shop.cart import empty\n>>>)]"),
        say(tool, 29, "files.write(test_cart.py, <<<\nimport unittest\n\nfrom shop.cart import empty\n>>>) → written, 3 lines"),
        say(person, 21, "From your lead: The prices have cents. (letter 4)"),
        say(engine, 6, "Say how it stands with status(…), beside your next call. Do not wait for an answer, and do not stop for it. (letter 7)"),
        say(model, 4, "think [\"In cents as whole numbers nothing is rounded.\"]\nact [status(adding and removing, the total with cents, the page at 390 px), files.edit(shop/cart.py, self.lines = [], self.lines = {})]"),
        say(tool, 4, "status(adding and removing, the total with cents, the page at 390 px) → heard"),
        say(tool, 4, "files.edit(shop/cart.py, self.lines = [], self.lines = {}) → changed"),
    ])?;
    files.append(&format!("{SHOP}.page"), &[
        say(person, 12, "From cart, who made you: The cart's page: what is in it, how many, the total, and a way to take one out.\n\nIt is made when: looked(390)"),
        say(model, 11, "think [\"I look at how the list's page is made, and make this one the same way.\"]\nact [files.open(shop/books.py), files.open(docs/books.md)]"),
        say(tool, 11, "files.open(shop/books.py) → BOOKS = []"),
        say(tool, 11, "files.open(docs/books.md) → How a book is written down."),
        say(model, 9, "think [\"An empty cart says so in words.\"]\nact [files.write(shop/page.html, <<<\n<h1>Cart</h1>\n<p>Nothing in it yet.</p>\n>>>), terminal.run(python3 test_cart.py)]"),
        say(tool, 9, "files.write(shop/page.html, <<<\n<h1>Cart</h1>\n<p>Nothing in it yet.</p>\n>>>) → written, 2 lines"),
        say(tool, 9, "terminal.run(python3 test_cart.py) → this computer: F\n======\nFAIL: test_total (test_cart.Total)\n------\n  File \"test_cart.py\", line 21, in test_total\n    self.assertEqual(cart.total(), 1250)\nAssertionError: 12.5 != 1250\n\nFAILED (failures=1)\n[exit 1]"),
        say(model, 6, "think [\"The total is in cents now, and the page still divides.\"]\nact [files.edit(shop/page.html, total, total / 100), terminal.run(python3 test_cart.py)]"),
        say(tool, 6, "files.edit(shop/page.html, total, total / 100) → changed"),
        say(tool, 6, "terminal.run(python3 test_cart.py) → this computer: Ran 6 tests in 0.004s\n\nOK\n[exit 0]"),
    ])?;
    files.append(&format!("{SHOP}.till"), &[
        say(person, 12, "From cart, who made you: The number of books beside the cart, on each page.\n\nIt is made when: holds(shop/page.html): cart-count"),
        say(model, 10, "think [\"The head of each page comes from books.py.\"]\nact [files.open(shop/books.py)]"),
        say(tool, 10, "files.open(shop/books.py) → BOOKS = []"),
        say(model, 8, "think [\"I may not write in it.\"]\nact [reply(stuck: The list's page is made by books.py, which is not mine to change.)]"),
    ])?;
    let sent = |tokens: usize, parts: &[(&str, usize)]| Sent { tokens, window: Some(200_000), is_counted: false, parts: parts.iter().map(|(name, letters)| (name.to_string(), *letters)).collect() };
    let took = |read: u64, wrote: u64, all: u64| Took { model: "claude-sonnet-5-6".into(), read: Some(read), cached: Some(read - 1_900), kept: Some(1_900), wrote: Some(wrote), first: Some(1_400), all: Some(all), window: Some(200_000), plan: vec![Plan { kind: "five_hour".into(), full: Some(38), resets: Some(NOW.timestamp() + 7_400), ..Plan::default() }, Plan { kind: "seven_day".into(), full: Some(12), ..Plan::default() }] };
    let first = [("You", 5_200), ("Tools", 9_800), ("Skills", 2_100), ("Asked", 900), ("Goal", 300), ("How you answer", 700)];
    let later = [("What its calls gave", 2_400), ("From dry", 160)];
    let prompts = vec![
        Prompt { at: ago(12), sent: sent(6_300, &first), answered: Some(6), took: Some(took(12_840, 210, 7_900)), ..Prompt::default() },
        Prompt { at: ago(10), sent: sent(8_100, &later), answered: Some(12), took: Some(took(14_310, 520, 18_200)), ..Prompt::default() },
        // (One that nobody told anything of.)
        Prompt { at: ago(7), sent: sent(8_900, &later), answered: Some(9), ..Prompt::default() },
        Prompt { at: ago(1), sent: sent(9_400, &later), took: Some(took(16_020, 340, 12_400)), ..Prompt::default() },
    ];
    let last = "## What its calls gave\n\nterminal.run(python3 test_cart.py) → this computer: Ran 6 tests in 0.004s\n\nOK\n[exit 0]".to_string();
    for name in ["page", "till", "search", LEADS] {
        trace::put(files, &format!("{SHOP}.{name}"), &Trace { prompts: prompts.clone(), last: last.clone(), ..Trace::default() })?;
    }
    Ok(())
}

fn flat(files: &Arc<dyn Files>) -> Result<(), engine::Error> {
    begin(files, FLAT, "Find every flat that has a garden in the list I saved, and make a table of them", 80, |mission| {
        mission.paper.goal = "A table of the flats with a garden.".into();
        mission.paper.ideas = vec![made(1, "The list is read", Size::Small, 8, 6, "exists(flats.json)", "flats.json is there"), item(2, "The table", Mark::Open, Size::Small, 10, "exists(flats.html)")];
        mission.crew[0].stands = Stands::Rests;
        (mission.crew[0].calls, mission.crew[0].used.seconds) = (9, 58);
        mission.state = State::Stopped(String::new());
    })
}

fn tea(files: &Arc<dyn Files>) -> Result<(), engine::Error> {
    begin(files, TEA, "A tea timer for the kitchen: green or black, and it says when the tea is ready", 200, |mission| {
        mission.paper.goal = "A tea timer for the kitchen, with green and black tea.".into();
        mission.paper.ideas = vec![made(1, "The page with both teas", Size::Small, 12, 10, "says(python3 test.py): OK + looked(390)", "python3 test.py: OK; the page was looked at 390 wide"), made(2, "It says when the tea is ready", Size::Small, 8, 11, "says(python3 test.py): OK", "python3 test.py: OK")];
        mission.crew[0].stands = Stands::Rests;
        (mission.crew[0].calls, mission.crew[0].used) = (7, Used { read: 91_000, cached: 80_000, wrote: 2_100, seconds: 41 });
        mission.crew.push(Agent { goal: "The page with both teas.".into(), came: "It is made: `python3 test.py` says OK.".into(), ..agent("tea", "lead", LEADS, 1, Stands::Done, 10, 94) });
        mission.crew.push(Agent { goal: "It says when the tea is ready.".into(), ..agent("ready", "lead", LEADS, 2, Stands::Done, 11, 88) });
        mission.proposes = vec!["A soft sound when the tea is ready".into(), "The time left in the tab's title".into()];
        (mission.opens, mission.state) = ("python3 server.py".into(), State::Waits("nothing left".into()));
    })
}

fn cat(files: &Arc<dyn Files>) -> Result<(), engine::Error> {
    begin(files, CAT, "Ten names for a cat, in a file", 300, |mission| {
        mission.paper.ideas = vec![made(1, "The names", Size::Small, 4, 3, "lines(names.txt): 10", "names.txt has 10 lines")];
        mission.crew[0].stands = Stands::Rests;
        (mission.crew[0].calls, mission.crew[0].used.seconds, mission.state) = (3, 14, State::Waits("nothing left".into()));
    })
}

/// Six who lead, each with four who work for them.
fn many(files: &Arc<dyn Files>) -> Result<(), engine::Error> {
    begin(files, SHOP, SHOP_WORDS, 50, |mission| {
        mission.paper.goal = "A shop with all that a large one has.".into();
        let features = ["The list of books", "The cart", "The search", "Paying at the counter", "The accounts of those who buy", "A page for who runs it"];
        mission.paper.ideas = features.iter().enumerate().map(|(at, what)| item(at + 1, what, Mark::AtWork, Size::Large, 70, "looked(390)")).collect();
        mission.crew[0].stands = Stands::Rests;
        for at in 1..=features.len() {
            let lead = format!("lead-{at}");
            let pad = ["The rules and their test", "Its page", "What is kept, and where", "Its words in both languages"].iter().enumerate().map(|(n, what)| item(n + 1, what, Mark::AtWork, Size::Small, 12, "ran(python3 test.py)")).collect();
            mission.crew.push(Agent { pad, ..agent(&lead, "lead", LEADS, at, Stands::Rests, 12, 80) });
            for n in 1..=4 {
                let stands = if (at + n) % 3 == 0 { Stands::Done } else { Stands::AtWork };
                mission.crew.push(agent(&format!("worker-{at}-{n}"), "worker", &lead, n, stands, 4 + n as u32, 20 + n as u32));
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(name: &str) -> Shown {
        EVERY.iter().find(|(known, _)| *known == name).unwrap().1.shown()
    }

    fn said(lines: &[dry_core::Record], value: &str) -> Vec<String> {
        lines.iter().filter_map(|line| line.some(value).map(|words| words.to_string())).collect()
    }

    #[test]
    fn who_leads_a_feature_stands_under_the_mission_and_who_works_under_who_leads() {
        let shown = of("work");
        let place = |key: &str| shown.places.iter().find(|place| &*place.words("key") == key).unwrap_or_else(|| panic!("{key} has a place"));
        assert_eq!((&*place(LEADS).words("name"), place(LEADS).some("within").is_none()), ("A small shop for old books", true));
        assert_eq!((&*place("cart").words("name"), &*place("cart").words("within"), &*place("cart").words("after")), ("The cart", LEADS, "books"));
        assert_eq!((&*place("page").words("name"), &*place("page").words("within"), &*place("page").words("state")), ("The cart's page", "cart", "working"));
        // What nobody is at yet leads to where it is written, and waits for what it needs.
        assert_eq!((&*place("idea-4").words("page"), &*place("idea-4").words("after"), place("idea-4").some("item")), ("goal", "cart", None));
        assert!(place("page").words("foot").contains("tokens/s"), "{}", place("page").words("foot"));
        // One is shown whole, the others in a line; those that are done after them, the last one first.
        assert_eq!(shown.going.iter().filter(|task| task.some("line").is_some()).count(), 1);
        assert_eq!(said(&shown.done, "quest"), [TEA, CAT]);
        assert_eq!(of("thirty").places.len(), 31);
    }

    #[test]
    fn the_log_says_who_said_what_and_what_each_call_gave() {
        let shown = of("log");
        let over = said(&shown.log, "over").join("\n");
        for who in ["You · ", "The list of books · done · ", "The cart · how it stands · ", "It says · "] {
            assert!(over.contains(who), "{who}: {over}");
        }
        assert!(said(&shown.log, "said").iter().any(|words| words == "The prices with cents, please."), "a letter's number is no word of theirs");
        assert!(!said(&shown.log, "said").iter().any(|words| words.contains("Begin.")));
        // One that failed is unfolded, with the way to its prompt.
        let shown = of("worker");
        let failed = shown.log.iter().find(|line| &*line.words("went") == "failed").unwrap();
        assert_eq!((&*failed.words("gave"), &*failed.words("open")), ("exit 1", "yes"));
        let more = shown.log.iter().find(|line| line.some("see").is_some()).unwrap();
        assert!(more.words("code").contains("12.5 != 1250") && &*more.words("see-item") == "page" && &*more.words("see-page") == "prompt");
        // How it said it stands is no call among the others.
        assert!(said(&of("status").log, "said").iter().any(|words| words == "Done: adding and removing\nNow: the total with cents\nNext: the page at 390 px"));
    }

    #[test]
    fn the_files_are_told_as_git_tells_a_change() {
        let shown = of("files");
        assert_eq!(said(&shown.lines, "event")[0], "4 of 8 changed");
        let file = |name: &str| shown.lines.iter().find(|line| &*line.words("text") == name).unwrap_or_else(|| panic!("{name} is listed"));
        assert_eq!((&*file("cart.py").words("at"), &*file("notes.txt").words("at"), &*file("page.html").words("at")), ("+8 -4", "gone -2", "new +2"));
        assert_eq!((&*file("books.py").words("sign"), &*file("pictures").words("fold")), ("seen", "shut"));
        let changed = of("file");
        let line = changed.lines.iter().find(|line| line.some("changed").is_some()).unwrap();
        let (lines, numbers) = (line.words("changed").to_string(), line.words("numbers").to_string());
        assert_eq!(lines.lines().count(), numbers.lines().count());
        let at = lines.lines().position(|line| line == "+         self.lines = {}").unwrap();
        assert_eq!((lines.lines().nth(at - 1).unwrap(), numbers.lines().nth(at - 1).unwrap(), numbers.lines().nth(at).unwrap()), ("-         self.lines = []", "6 .", ". 6"));
        assert!(said(&changed.lines, "quiet")[0].contains("The cart"));
    }

    #[test]
    fn what_nobody_said_is_not_known_and_never_made_up() {
        let numbers = of("worker-numbers");
        let third = numbers.lines.iter().find(|line| line.words("text").starts_with("3.")).unwrap();
        assert!(third.words("text").contains("about 8,900") && !third.words("at").contains("tokens/s"), "{third:?}");
        assert!(numbers.lines.iter().any(|line| line.words("event").contains("five hours") && line.words("at").contains("38%")));
        let prompt = of("prompt");
        assert_eq!(said(&prompt.lines, "part").len(), 2);
        // A mission of which nobody told the plan says so.
        let shown = Sample { scene: Scene::Done, mission: TEA, page: Some("numbers"), is_open: true, ..PLAIN }.shown();
        assert!(said(&shown.lines, "quiet").iter().any(|words| words.contains("nobody said")));
    }

    #[test]
    fn a_question_is_put_whole_with_its_answers_and_a_command_has_none_that_is_advised() {
        let shown = of("asks");
        let asked = &shown.asks[0];
        assert!(asked.words("asks").starts_with("The cart: May a book be") && &*asked.words("advised-1") == "One of each" && &*asked.words("question") == "1");
        let shown = of("asks-command");
        let asked = &shown.asks[0];
        assert_eq!((&*asked.words("thing"), &*asked.words("answer-1"), asked.some("advised-1")), ("python3 -m pip install pillow", "Yes", None));
        assert!(of("wrong").asks[0].some("go-on").is_some() && of("stopped").asks.is_empty());
        // Nobody works for one that is stopped.
        assert!(of("stopped").places.iter().all(|place| &*place.words("state") != "working"));
    }
}
