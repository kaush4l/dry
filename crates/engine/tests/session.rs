//! A model that keeps what it was told, in a session: it is told only what is new, with the rights and the history
//! that any other has; it is begun anew before it grows long; and what the person says meanwhile is taken up.

use std::collections::VecDeque;
use std::future::Future as _;
use std::sync::{Arc, Mutex};

use calls::Call;
use engine::inference::session::News;
use engine::inference::took::Took;
use engine::inference::{Asked, Gave, Offered, Picture};
use engine::tool::{Does, Tool, at_once};
use engine::{Answered, Artifact, EngineSpec, Error, Files, Inference, Markdown, Memory, Message, ReactEngine, Role, Store, Toolbox, read};
use serde_json::{Value, json};

const REACT: &str = include_str!("../../chat/shipped/responses/React.md");

/// One answer: what happens before it, its words and its calls; or why there is none.
type Gives = Box<dyn Fn(&News) -> Result<(String, Vec<Call>), String> + Send>;

struct Session {
    gives: Mutex<VecDeque<Gives>>,
    came: Mutex<Vec<News>>,
    ended: Mutex<Vec<String>>,
    /// It keeps nothing, and is told all each time.
    is_plain: bool,
    window: u64,
}

impl Session {
    fn next(&self, news: &News) -> Result<Gave, Error> {
        self.came.lock().unwrap().push(news.clone());
        let gives = self.gives.lock().unwrap().pop_front().ok_or(Error::Model("no more".into()))?;
        let (words, calls) = gives(news).map_err(Error::Model)?;
        let name = news.session.clone().unwrap_or_else(|| format!("s-{}", news.key));
        Ok(Gave { answered: Answered { words, is_cut: false }, calls, took: Some(Took { read: Some(1_000), window: Some(self.window), ..Took::default() }), session: Some(name), is_new: news.session.is_none() })
    }
}

impl Inference for Session {
    fn ask<'a>(&'a self, _: &'a str, _: Option<&'a Picture>) -> Asked<'a, Result<String, Error>> {
        Box::pin(async { panic!("it is only ever asked in its session") })
    }

    fn ask_with<'a>(&'a self, prompt: &'a str, _: Option<&'a Picture>, _: Option<usize>, _: &'a [Offered]) -> Asked<'a, Result<Gave, Error>> {
        let news = News { whole: prompt.to_string(), ..News::default() };
        Box::pin(async move { self.next(&news).map(|gave| Gave { session: None, ..gave }) })
    }

    fn keeps(&self) -> bool {
        !self.is_plain
    }

    fn takes_tools(&self) -> Option<bool> {
        Some(true)
    }

    fn goes_on<'a>(&'a self, news: &'a News) -> Asked<'a, Result<Gave, Error>> {
        Box::pin(async move { self.next(news) })
    }

    fn ends(&self, key: &str) {
        self.ended.lock().unwrap().push(key.to_string());
    }

    fn window(&self) -> Option<usize> {
        Some(200_000)
    }

    fn about(&self) -> Vec<(String, String)> {
        Vec::new()
    }
}

struct Desk {
    store: Arc<dyn Store>,
    session: Arc<Session>,
    toolbox: Toolbox,
    page: Arc<Mutex<String>>,
}

impl Desk {
    fn new(is_plain: bool, gives: Vec<Gives>) -> Desk {
        let agent = "---\ntools: book\nwithout: book.burn\n---\nYou keep a book.\n";
        let store: Arc<dyn Store> = Arc::new(Markdown::new(Arc::new(Memory::of([("responses/React.md", REACT), ("agents/helper/agent.md", agent)])) as Arc<dyn Files>));
        let page = Arc::new(Mutex::new("one".to_string()));
        let (reads, writes) = (page.clone(), page.clone());
        let looks = Tool::new("read", "Reads it.", &["page?: number"], at_once(move |page| Ok(format!("page {page}: {}", reads.lock().unwrap())))).that(Does::Looks);
        let write = Tool::new("write", "Writes the text.", &["text"], at_once(move |input| {
            *writes.lock().unwrap() = input.to_string();
            Ok("written".to_string())
        }));
        let burn = Tool::new("burn", "Burns it.", &[], at_once(|_| panic!("it has no right to")));
        let book = Artifact { name: "book".into(), description: "A page to write on.".into(), parts: vec![looks.into(), write.into(), burn.into()], context: None };
        let session = Arc::new(Session { gives: Mutex::new(gives.into()), came: Mutex::default(), ended: Mutex::default(), is_plain, window: 200_000 });
        Desk { store, session, toolbox: Toolbox::of([book.into()]), page }
    }

    fn engine(&self) -> ReactEngine {
        let spec: EngineSpec = read(self.store.as_ref(), "helper").unwrap();
        ReactEngine::new(spec, self.session.clone(), self.store.clone(), &self.toolbox).unwrap()
    }

    fn runs(&self, said: &str) -> Result<String, Error> {
        pollster::block_on(self.engine().run(said))
    }

    fn came(&self) -> Vec<News> {
        self.session.came.lock().unwrap().clone()
    }

    fn log(&self) -> Vec<(Role, String)> {
        let messages = self.store.messages("helper").unwrap();
        messages.into_iter().filter(|message| message.role != Role::Session).map(|message| (message.role, message.words)).collect()
    }
}

fn call(id: &str, name: &str, with: Value) -> Call {
    Call { id: id.into(), name: name.into(), with }
}

fn calls(calls: Vec<Call>) -> Gives {
    Box::new(move |_| Ok((String::new(), calls.clone())))
}

fn goal(text: &str) -> Gives {
    calls(vec![call("g", "goal.write", json!({"text": text}))])
}

fn says(words: &str) -> Gives {
    let words = words.to_string();
    Box::new(move |_| Ok((words.clone(), Vec::new())))
}

type Kept = Arc<Mutex<Option<Arc<dyn Store>>>>;

/// The person says this while the answer is made.
fn while_said(store: &Kept, said: &'static str, gives: Gives) -> Gives {
    let store = store.clone();
    Box::new(move |news| {
        store.lock().unwrap().as_ref().unwrap().append("helper", &[Message::now(Role::Person, said)]).unwrap();
        gives(news)
    })
}

/// Its first two answers, and the last.
fn begun() -> Vec<Gives> {
    vec![
        calls(vec![call("1", "goal.write", json!({"text": "The page says red"})), call("2", "book.read", json!({"page": 1}))]),
        Box::new(|_| Ok(("It says one.".to_string(), vec![call("3", "book.write", json!({"text": "red"}))]))),
    ]
}

fn task() -> Vec<Gives> {
    begun().into_iter().chain([says("It says red now.")]).collect()
}

#[test]
fn the_first_call_tells_all_of_it_and_each_after_that_only_what_is_new() {
    let desk = Desk::new(false, task());
    assert_eq!(desk.runs("Make the page say red").unwrap(), "It says red now.");
    assert_eq!(*desk.page.lock().unwrap(), "red");
    let came = desk.came();
    let first = &came[0];
    assert_eq!(first.instructions, "You keep a book.");
    assert!(first.whole.contains("# Asked\nMake the page say red") && !first.whole.contains("# You") && first.whole.contains("mcp__dry__files__write"), "{}", first.whole);
    assert_eq!((first.gave.len(), first.said.len(), first.tells.as_str()), (0, 0, ""));
    let gave: Vec<(&str, &str)> = came[1].gave.iter().map(|back| (back.call.id.as_str(), back.words.as_str())).collect();
    assert_eq!(gave, [("1", "written"), ("2", "page 1: one")]);
    assert_eq!((came[1].tells.as_str(), came[2].tells.as_str(), came[2].said.len()), ("", "", 0), "nothing is told twice");
    assert!(came.iter().all(|news| news.key == first.key && news.tools == first.tools && news.instructions == first.instructions), "or another session is begun");
    // It is over: the goal is reached, and nothing of it is left running.
    assert_eq!(*desk.session.ended.lock().unwrap(), std::slice::from_ref(&first.key));
}

#[test]
fn it_may_use_what_its_agent_may_and_no_more() {
    let desk = Desk::new(false, vec![calls(vec![call("1", "book.burn", json!({})), call("2", "goal.write", json!({"text": "x"}))]), says("It cannot be burnt.")]);
    desk.runs("Burn it").unwrap();
    let came = desk.came();
    let tools: Vec<&str> = came[0].tools.iter().map(|tool| tool.name.as_str()).collect();
    assert_eq!(tools, ["goal.write", "book.read", "book.write", "history.read"]);
    assert!(came[1].gave[0].has_failed && came[1].gave[0].words.contains("no tool named book.burn"), "{:?}", came[1].gave);
}

#[test]
fn it_leaves_the_same_log_as_a_model_that_is_told_all_each_time() {
    let (session, plain) = (Desk::new(false, task()), Desk::new(true, task()));
    assert_eq!(session.runs("Make the page say red"), plain.runs("Make the page say red"));
    assert_eq!(session.log(), plain.log());
}

#[test]
fn what_the_person_says_meanwhile_is_told_in_their_words_and_no_reply_goes_out_before_it_is_taken_up() {
    for is_plain in [false, true] {
        let store: Kept = Arc::default();
        let desk = Desk::new(is_plain, vec![
            goal("The page says red"),
            while_said(&store, "No, blue.", calls(vec![call("2", "book.write", json!({"text": "red"}))])),
            says("It says red now."),
            calls(vec![call("4", "goal.write", json!({"text": "The page says blue"})), call("5", "book.write", json!({"text": "blue"}))]),
            // Said just as it answers: that answer is not the last word.
            while_said(&store, "Thanks! Leave it so.", says("It says blue now.")),
            calls(vec![call("6", "goal.write", json!({"text": "no change, because it stays so"}))]),
            says("It says blue, and stays so."),
        ]);
        *store.lock().unwrap() = Some(desk.store.clone());
        assert_eq!(desk.runs("Make the page say red").unwrap(), "It says blue, and stays so.");
        let (came, page) = (desk.came(), desk.page.lock().unwrap().clone());
        assert_eq!(page, "blue");
        let told = |at: usize| if is_plain { came[at].whole.clone() } else { came[at].shown() };
        assert!(told(2).contains("No, blue.") && told(2).contains("that is a direction"), "{}", told(2));
        assert!(told(3).contains("this does not take it up yet"), "{}", told(3));
        assert!(told(5).contains("Thanks! Leave it so."), "{}", told(5));
        if is_plain {
            assert!(came[2].whole.contains("# Asked\nMake the page say red\n\nThe person said more"), "what began it stays: {}", came[2].whole);
            assert!(!came[4].whole.contains("that is a direction") && came[4].whole.contains("person: No, blue."), "taken up, it was said before: {}", came[4].whole);
            assert!(came[6].whole.contains("# Goal\nThe page says blue"), "left as it is: {}", came[6].whole);
        } else {
            assert_eq!((came[2].said.clone(), came[5].said.clone()), (vec!["No, blue.".to_string()], vec!["Thanks! Leave it so.".to_string()]));
        }
    }
}

/// 60 looks, each at another page; what is found out at the first is needed at the end.
fn long_task(asks_goal: impl Fn(&News) -> bool + Send + Copy + 'static) -> Vec<Gives> {
    let mut gives = vec![goal("Read 60 pages, then say the key")];
    gives.extend((0..60).map(|n| -> Gives {
        Box::new(move |news| {
            let look = call(&n.to_string(), "book.read", json!({"page": n}));
            let writes = call(&format!("w{n}"), "goal.write", json!({"text": "Read 60 pages, then say the key. Found out: the key is 4711"}));
            Ok((String::new(), if asks_goal(news) { vec![writes, look] } else { vec![look] }))
        })
    }));
    gives.push(Box::new(|news| Ok((format!("The key: {}", news.whole.contains("4711")), Vec::new()))));
    gives
}

#[test]
fn a_long_piece_of_work_goes_on_in_a_new_session_from_its_goal_and_no_session_grows_with_it() {
    let desk = Desk::new(false, long_task(|news| news.tells.contains("Write your goal now")));
    assert_eq!(desk.runs("Read them.").unwrap(), "The key: true");
    let came = desk.came();
    // Of each session: its answers, and the letters it was told in all.
    let mut each: Vec<(String, usize, usize)> = Vec::new();
    for news in &came {
        match each.last_mut().filter(|(key, _, _)| *key == news.key) {
            Some((_, answers, letters)) => (*answers, *letters) = (*answers + 1, *letters + news.shown().len()),
            None => each.push((news.key.clone(), 1, news.whole.len())),
        }
    }
    let answers: Vec<usize> = each.iter().map(|(_, answers, _)| *answers).collect();
    assert_eq!(answers, [26, 26, 10], "told after 25, it writes its goal with the 26th answer");
    assert!(each[1..].iter().all(|(_, _, letters)| *letters < 12_000), "{each:?}");
    let begins = came.iter().find(|news| news.key == each[1].0).unwrap();
    assert!(begins.session.is_none() && begins.whole.contains("Found out: the key is 4711") && begins.whole.contains("page 24"), "{}", begins.whole);
    assert_eq!(desk.session.ended.lock().unwrap().len(), 3);
}

#[test]
fn one_that_never_writes_its_goal_anew_is_begun_anew_all_the_same() {
    let desk = Desk::new(false, long_task(|_| false));
    desk.runs("Read them").unwrap();
    let mut keys: Vec<String> = desk.came().into_iter().map(|news| news.key).collect();
    assert_eq!(keys.iter().filter(|key| **key == keys[0]).count(), 50);
    keys.dedup();
    assert_eq!(keys.len(), 2);
}

#[test]
fn what_broke_off_goes_on_in_its_own_session_and_is_told_what_it_had_not_read() {
    let mut gives = begun();
    gives.push(Box::new(|_| Err("the plan is used up".to_string())));
    gives.push(says("It says red now."));
    let desk = Desk::new(false, gives);
    assert_eq!(desk.runs("Make the page say red"), Err(Error::Model("the plan is used up".into())));
    let key = desk.came()[0].key.clone();
    assert_eq!(*desk.session.ended.lock().unwrap(), std::slice::from_ref(&key), "nothing is left running");
    assert_eq!(desk.runs("Go on").unwrap(), "It says red now.");
    let last = desk.came().pop().unwrap();
    assert_eq!((last.session, last.said, last.gave.len()), (Some(format!("s-{key}")), vec!["Go on".to_string()], 0));
    assert!(last.tells.contains("book.write(red) → written") && last.whole.contains("# Asked\nGo on"), "{} {}", last.tells, last.whole);
    // The goal is reached now: what is asked next begins with nothing of it.
    desk.session.gives.lock().unwrap().push_back(says("Hello."));
    desk.runs("Hello").unwrap();
    assert_eq!(desk.came().pop().unwrap().session, None);
}

#[test]
fn a_question_leaves_it_open_and_the_answer_goes_to_it() {
    let desk = Desk::new(false, vec![goal("The page has a colour"), says("Red or blue?"), says("Blue it is.")]);
    desk.runs("Give it a colour").unwrap();
    assert!(desk.session.ended.lock().unwrap().is_empty());
    desk.runs("Blue").unwrap();
    let came = desk.came();
    assert_eq!((&came[2].key, came[2].said.as_slice()), (&came[0].key, ["Blue".to_string()].as_slice()));
}

#[test]
fn a_stop_ends_it_at_once() {
    let desk = Desk::new(false, Vec::new());
    let mut engine = desk.engine();
    let stop = engine.stop.clone();
    desk.session.gives.lock().unwrap().push_back(Box::new(move |_| {
        stop.now();
        Ok((String::new(), vec![call("1", "book.write", json!({"text": "no"}))]))
    }));
    assert_eq!(pollster::block_on(engine.run("Write")), Err(Error::ByPerson));
    assert_eq!((desk.session.ended.lock().unwrap().len(), desk.page.lock().unwrap().as_str()), (1, "one"));
}

#[test]
fn work_that_is_let_go_of_in_the_middle_ends_it_too() {
    let desk = Desk::new(false, vec![goal("It waits")]);
    let mut engine = desk.engine();
    // (It waits here for ever, as for a machine that does not come.)
    let mut asked = 0;
    engine.before = Some(Box::new(move || {
        asked += 1;
        if asked < 2 { Box::pin(async { Ok(()) }) } else { Box::pin(std::future::pending()) }
    }));
    let mut work = Box::pin(engine.run("Wait"));
    assert!(work.as_mut().poll(&mut std::task::Context::from_waker(std::task::Waker::noop())).is_pending());
    drop(work);
    assert!(desk.session.ended.lock().unwrap().is_empty());
    drop(engine);
    assert_eq!(desk.session.ended.lock().unwrap().len(), 1);
}

#[test]
fn an_empty_answer_is_asked_for_again_and_no_more_than_that() {
    let desk = Desk::new(false, vec![says(""), says("Here.")]);
    assert_eq!(desk.runs("Hello").unwrap(), "Here.");
    assert!(desk.came()[1].tells.starts_with("From dry: You called no tool."));
    let desk = Desk::new(false, vec![says(""), says("")]);
    assert!(matches!(desk.runs("Hello"), Err(Error::Unread(_))));
}
