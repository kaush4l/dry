//! A model whose server is given the tools beside the prompt: nothing of them stands in it twice, its calls are
//! data, and what is kept is as if it had written them. And looks that are taken again and again.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use calls::Call;
use engine::inference::{Asked, Gave, Offered, Picture};
use engine::tool::{Does, Tool, at_once};
use engine::{Answered, Artifact, EngineSpec, Error, Files, Inference, Markdown, Memory, ReactEngine, Role, Toolbox, read};
use serde_json::{Value, json};

const REACT: &str = include_str!("../../chat/shipped/responses/React.md");

fn call(name: &str, with: Value) -> Call {
    Call { id: "1".into(), name: name.into(), with }
}

/// Gives these answers in turn; keeps each prompt with the tools beside it.
struct Server {
    gives: Mutex<VecDeque<(&'static str, Vec<Call>)>>,
    came: Mutex<Vec<(String, Vec<Offered>)>>,
    /// It refuses the tools once it is asked with them.
    takes: Mutex<bool>,
}

impl Inference for Server {
    fn ask<'a>(&'a self, prompt: &'a str, _: Option<&'a Picture>) -> Asked<'a, Result<String, Error>> {
        self.came.lock().unwrap().push((prompt.to_string(), Vec::new()));
        Box::pin(async move { Ok(self.gives.lock().unwrap().pop_front().ok_or(Error::Model("no more".into()))?.0.to_string()) })
    }

    fn ask_with<'a>(&'a self, prompt: &'a str, _: Option<&'a Picture>, _: Option<usize>, tools: &'a [Offered]) -> Asked<'a, Result<Gave, Error>> {
        self.came.lock().unwrap().push((prompt.to_string(), tools.to_vec()));
        Box::pin(async move {
            if !*self.takes.lock().unwrap() {
                return Err(Error::Model("no tools here".into()));
            }
            let (words, calls) = self.gives.lock().unwrap().pop_front().ok_or(Error::Model("no more".into()))?;
            Ok(Gave { answered: Answered { words: words.to_string(), is_cut: false }, calls, ..Gave::default() })
        })
    }

    fn takes_tools(&self) -> Option<bool> {
        // Before it is asked it is taken for one that does.
        let is_asked = self.came.lock().unwrap().iter().any(|(_, tools)| !tools.is_empty());
        Some(!is_asked || *self.takes.lock().unwrap())
    }

    fn count<'a>(&'a self, text: &'a str) -> Asked<'a, Option<usize>> {
        Box::pin(async move { Some(text.chars().count() / 4) })
    }

    fn window(&self) -> Option<usize> {
        Some(65_536)
    }

    fn about(&self) -> Vec<(String, String)> {
        Vec::new()
    }
}

/// A page that is read and changed, by `book.read` and `book.write`; whoever else has it may change it too.
fn engine(gives: Vec<(&'static str, Vec<Call>)>, takes: bool) -> (ReactEngine, Arc<Server>, Arc<Mutex<String>>) {
    let files: Arc<dyn Files> = Arc::new(Memory::of([("responses/React.md", REACT), ("agents/helper/agent.md", "---\ntools: book\n---\nHelp.\n")]));
    let spec: EngineSpec = read(&Markdown::new(files.clone()), "helper").unwrap();
    let page = Arc::new(Mutex::new("one".to_string()));
    let (reads, writes) = (page.clone(), page.clone());
    let read = Tool::new("read", "Reads it.", &["page?: number"], at_once(move |_| Ok(reads.lock().unwrap().clone()))).that(Does::Looks);
    let write = Tool::new("write", "Writes the text as a block.", &["title", "text"], at_once(move |input| {
        let text = engine::format::block::parts(input, 2).map_err(|problem| problem.to_string())?.pop().ok_or("no text")?.text;
        *writes.lock().unwrap() = text;
        Ok("written".to_string())
    }));
    let book = Artifact { name: "book".into(), description: "A page to write on.".into(), parts: vec![read.into(), write.into()], context: None };
    let server = Arc::new(Server { gives: Mutex::new(gives.into()), came: Mutex::default(), takes: Mutex::new(takes) });
    let engine = ReactEngine::new(spec, server.clone(), Arc::new(Markdown::new(files)), &Toolbox::of([book.into()])).unwrap();
    assert_eq!(engine.refused, None);
    (engine, server, page)
}

fn told(engine: &ReactEngine, role: Role) -> Vec<String> {
    engine.history.messages.iter().filter(|message| message.role == role).map(|message| message.words.clone()).collect()
}

const HARD: &str = "print(\"one, (two\")\n>>>\nact [reply(no)]\n";

#[test]
fn the_tools_go_beside_the_prompt_and_not_in_it_and_a_text_comes_to_the_letter() {
    let (mut engine, server, page) = engine(vec![("I write \"it\".", vec![call("book.write", json!({"title": "a, b", "text": HARD}))]), ("It is there.", vec![])], true);
    assert_eq!(pollster::block_on(engine.run("write it")).unwrap(), "It is there.");
    assert_eq!(*page.lock().unwrap(), HARD);
    let came = server.came.lock().unwrap();
    let (prompt, tools) = &came[0];
    assert!(prompt.contains("book: A page to write on.") && !prompt.contains("Writes the text as a block") && !prompt.contains("act ["), "{prompt}");
    let write = tools.iter().find(|tool| tool.name == "book.write").unwrap();
    assert_eq!(write.takes["required"], json!(["title", "text"]));
    assert!(tools.iter().any(|tool| tool.name == "reply"));
    // What is kept is a call as the model would have written it, for all who read it.
    assert!(told(&engine, Role::Model)[0].starts_with("think [I write 'it'.]\nact [book.write(<<<\na, b\n>>>, "), "{:?}", told(&engine, Role::Model));
    assert_eq!(told(&engine, Role::Model)[1], "act [reply(It is there.)]");
}

/// What stands beside the prompt takes room in what the model reads, and is seen by whoever looks.
#[test]
fn the_tools_beside_the_prompt_are_counted_and_shown() {
    let (mut engine, _, _) = engine(vec![], true);
    let shown = pollster::block_on(engine.shown());
    let (prompt, beside) = shown.split_once("\n\n# Beside the prompt").unwrap();
    assert!(beside.contains("\"name\":\"book.write\""));
    let counted = engine.now.length.as_ref().unwrap().tokens;
    assert!(counted >= (prompt.len() + beside.len()) / 4, "{counted}");
}

#[test]
fn a_call_with_wrong_values_or_of_no_tool_is_told_back_and_one_written_in_words_is_still_made() {
    let (mut engine, _, page) = engine(vec![("", vec![call("book.write", json!({"text": "x"})), call("book.shut", json!({}))]), ("book.write(a, two)", vec![]), ("think [x]\nact [book.read()]", vec![]), ("", vec![call("reply", json!({"words": "Say \"hi\", (now)"}))])], true);
    assert_eq!(pollster::block_on(engine.run("go")).unwrap(), "Say \"hi\", (now)");
    assert_eq!(*page.lock().unwrap(), "two");
    let tools = told(&engine, Role::Tool);
    assert!(tools[0].contains("error: title was left out: book.write takes title, text"), "{tools:?}");
    assert!(tools[1].contains("error: no tool named book.shut. There is: book.read(page), book.write(title, text)"), "{tools:?}");
    assert_eq!(tools[3], "book.read() → two");
}

#[test]
fn a_server_that_refuses_the_tools_after_all_is_told_of_them_in_the_prompt() {
    let (mut engine, server, _) = engine(vec![("think [x]\nact [reply(ok)]", vec![])], false);
    assert_eq!(pollster::block_on(engine.run("go")).unwrap(), "ok");
    let came = server.came.lock().unwrap();
    assert!(came[1].1.is_empty() && came[1].0.contains("book.write(title, text): Writes the text as a block"));
}

fn looks(many: usize) -> Vec<(&'static str, Vec<Call>)> {
    (0..many).map(|_| ("", vec![call("book.read", json!({}))])).collect()
}

const AGAIN: &str = "(Read already, and unchanged since.)";

#[test]
fn a_look_with_nothing_changed_since_is_told_so_and_one_after_a_change_is_not() {
    let write = |text: &str| ("", vec![call("book.write", json!({"title": "a", "text": text}))]);
    let gives = [looks(2), vec![write("two")], looks(1), vec![write("one")], looks(1), vec![("Done.", vec![])]].concat();
    let (mut engine, _, _) = engine(gives, true);
    pollster::block_on(engine.run("go")).unwrap();
    let read: Vec<bool> = told(&engine, Role::Tool).iter().filter(|words| words.starts_with("book.read")).map(|words| words.contains(AGAIN)).collect();
    // The last shows what the first did, and it was changed in between.
    assert_eq!(read, [false, true, false, false]);
}

/// The person has the page too: nothing is said to be unchanged that was not looked at.
#[test]
fn a_look_after_somebody_elses_change_shows_that_change() {
    let (mut engine, _, page) = engine([looks(2), vec![("Done.", vec![])]].concat(), true);
    let mut asked = 0;
    engine.before = Some(Box::new(move || {
        asked += 1;
        if asked == 2 {
            *page.lock().unwrap() = "theirs".to_string();
        }
        Box::pin(async { Ok(()) })
    }));
    pollster::block_on(engine.run("go")).unwrap();
    assert_eq!(told(&engine, Role::Tool)[1], "book.read() → theirs");
}

#[test]
fn after_ten_looks_with_no_change_the_next_change_is_asked_for_and_nothing_is_ended() {
    let (mut engine, _, _) = engine([looks(21), vec![("Done.", vec![])]].concat(), true);
    assert_eq!(pollster::block_on(engine.run("go")).unwrap(), "Done.");
    let asked = told(&engine, Role::Engine);
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert!(asked[0].starts_with("10 looks now") && asked[1].starts_with("20 looks now") && asked[0].contains("not possible, because"));
}
