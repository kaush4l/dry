//! talk.rs: a chat with an agent in a test, one request after another. The test's thread stands in
//! for the app and for a person who says yes to everything; a map of files stands in for the agent's
//! folder in the Linux machine.
//!
//! The tests that ask the model on this machine are ignored:
//! `cargo test -p dry the_local_model -- --ignored --nocapture --test-threads 1`.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use chat::canvas::Canvases;
use chat::live::{Held, Pieces};
use chat::{Request, Settings, Stop, Themes, View, Wish, Work};
use dry_core::ui::reply::{self, Shown};
use dry_core::ui::{Element, Node};
use engine::tool::Called;
use engine::{Message, Role};
use gpui_component::input::InputState;
use gpui_component::slider::SliderState;
use serde_json::json;

use super::{Came, in_store};
use crate::components::Typed;
use crate::store::{Database, Store};
use crate::{canvas, genui};

/// The model on this machine (oMLX).
pub(super) fn glimmer() -> Settings {
    Settings { base: "http://127.0.0.1:8873/v1".into(), model: "Muse-Glimmer-1.5-30B-oQ4e-q4q8".into(), reasoning: "low".into(), temperature: "0.2".into(), ..Settings::default() }
}

pub(super) const NO_PICTURE: &str = "It is drawn as its text says. (This trial has no window, so there is no picture.)";

pub struct Talk<'a> {
    store: &'a dyn Store,
    pieces: Arc<Pieces>,
    canvases: Arc<Canvases>,
    folder: BTreeMap<String, String>,
}

impl<'a> Talk<'a> {
    /// A new chat over what this state has: its agents are those of the store, as in the app.
    pub fn new(store: &'a dyn Store) -> Talk<'a> {
        store.agents().unwrap().clear("chat").unwrap();
        Talk { store, pieces: genui::live::pieces(), canvases: canvas::canvases(), folder: BTreeMap::new() }
    }

    /// Do `job` where an engine runs, and answer what it asks of the app until it is done.
    fn beside_the_app<T: Send>(&mut self, job: impl FnOnce(Arc<dyn engine::Store>, engine::Toolbox) -> T + Send) -> T {
        let (desk, mut wishes) = chat::desk::desk();
        let (agents, pieces, canvases) = (self.store.agents().unwrap(), self.pieces.clone(), self.canvases.clone());
        std::thread::scope(|threads| {
            let asking = threads.spawn(move || {
                let themes = Themes::of(vec![("Default".into(), vec!["light".into(), "dark".into()])]);
                let tools = crate::chat::toolbox(Arc::new(Mutex::new(themes)), &desk, &pieces, &canvases);
                drop(desk);
                job(agents, tools)
            });
            while let Ok(Request { wish, answer, .. }) = pollster::block_on(wishes.recv()) {
                answer.give(self.does(&wish).map(engine::Said::from));
            }
            asking.join().unwrap()
        })
    }

    fn does(&mut self, wish: &Wish) -> Result<String, String> {
        match wish {
            Wish::Work(_, Work::Write { path, text, .. }) => {
                self.folder.insert(path.clone(), text.clone());
                Ok(format!("wrote {path}"))
            }
            Wish::Work(_, Work::Edit { path, old, new, .. }) => {
                let text = self.folder.get_mut(path).filter(|text| text.matches(old.as_str()).count() == 1).ok_or("the file does not hold that text once")?;
                *text = text.replace(old.as_str(), new);
                Ok(format!("changed {path}"))
            }
            Wish::Work(_, Work::Look { open, .. }) => {
                let tree: Vec<_> = self.folder.iter().map(|(path, text)| json!({ "path": path, "size": text.len() })).collect();
                let file = |path: &String| match self.folder.get(path) {
                    Some(text) => json!({ "path": path, "text": text }),
                    None => json!({ "path": path, "problem": "not there" }),
                };
                Ok(json!({ "tree": tree, "files": open.iter().map(file).collect::<Vec<_>>() }).to_string())
            }
            Wish::Work(_, Work::Run { .. }) => Err("this trial has no Linux machine".to_string()),
            Wish::Viewport | Wish::WholePage { .. } => Ok(NO_PICTURE.to_string()),
            wish => {
                if let Came::Asks(question) = in_store(self.store, wish, None) {
                    println!("  asked: {} {}", question.tool, question.shown);
                }
                match in_store(self.store, wish, Some(true)) {
                    Came::Said(said) => said,
                    Came::Look(_) => Ok(NO_PICTURE.to_string()),
                    _ => Err("this trial has no window".to_string()),
                }
            }
        }
    }

    pub fn say(&mut self, agent: &str, words: &str) -> chat::Sent {
        println!("\n━━ {words}");
        let sent = self.beside_the_app(|files, tools| pollster::block_on(chat::send(&files, &tools, chat::inference(&glimmer()), agent, words, &Stop::default())));
        for (what, text) in sent.steps.iter().filter(|(what, _)| what != "prompt" && what != "picture") {
            println!("  {what}: {}", text.replace('\n', "\n      "));
        }
        println!("  → {:?}", sent.reply);
        sent
    }

    /// The chat as a page shows it. The model is asked nothing.
    fn view(&mut self, agent: &str) -> View {
        self.beside_the_app(|files, tools| pollster::block_on(chat::view(&files, &tools, Arc::new(engine::inference::scripted::Scripted::new(Vec::<String>::new())), agent, "")).unwrap())
    }

    /// One call, as the engine makes it: `canvas.step(life, 2)`.
    fn call(&mut self, agent: &str, call: &str) -> Result<String, String> {
        let (name, input) = engine::tool::split_call(call.trim()).unwrap_or_else(|| panic!("no call: {call}"));
        self.beside_the_app(|files, tools| {
            let engine = chat::engine(&files, &tools, agent, chat::inference(&glimmer())).unwrap();
            let tool = engine.tools.every().into_iter().find(|tool| tool.name == name).unwrap_or_else(|| panic!("no tool {name}"));
            pollster::block_on((tool.call)(&input)).map(|said| said.words)
        })
    }

    /// An agent that designs an app and shows it, as one does in its design phase.
    fn with_a_designer(self) -> Self {
        let files = self.store.agents().unwrap();
        chat::new_chat(&files, "designer", "You design a small app with the person before any code is written, and write none yet. Write DESIGN.md: what it is for, its objects with their fields, the life of a request, its files. Then show the design on the canvas as the skill design says, and ask the person to walk through it. When they want it otherwise, change it in its place.").unwrap();
        chat::agents::set(&files, "designer", "tools", engine::BY_SKILL).unwrap();
        // Named: here every folder is the same one, so none would be found free.
        chat::agents::set(&files, "designer", "folder", "dev/designer").unwrap();
        chat::agents::set(&files, "designer", "skills", "design, elements").unwrap();
        self
    }

    /// The person sets a control of a live piece.
    fn set(&mut self, piece: &str, values: &[(&str, &str)]) {
        let shown = self.view("chat").live;
        let text = &shown.iter().find(|one| one.name == piece).unwrap().text;
        let began: BTreeMap<String, String> = genui::read(text).unwrap().fill("").controls.iter().map(|(name, node)| (name.to_string(), crate::elements::begins_with(node).unwrap())).collect();
        let held = values.iter().map(|(name, value)| (name.to_string(), Held { value: value.to_string(), began: began[*name].clone(), times_set: 0 })).collect();
        self.pieces.hold("chat", BTreeMap::from([(piece.to_string(), held)]));
    }
}

#[test]
fn the_example_of_the_skill_story_goes_on_the_canvas() {
    let skill = include_str!("../../../chat/shipped/skills/story.md");
    let store = Database::in_memory();
    let mut talk = Talk::new(&store).with_a_designer();
    let call = skill.split("```\n").nth(1).unwrap();
    let said = talk.call("designer", call).unwrap_or_else(|why| panic!("{why}"));
    assert!(said.contains("kept in DESIGN.canvas.md"), "{said}");
}

/// The examples of `design` are drawn as they are written.
#[test]
fn every_example_of_the_skill_design_goes_on_the_canvas() {
    let skill = include_str!("../../../chat/shipped/skills/design.md");
    let store = Database::in_memory();
    let mut talk = Talk::new(&store).with_a_designer();
    let calls = skill.split("```\n").skip(1).step_by(2).map(|example| example.replace("\ncanvas.", "\n\u{0}canvas.")).collect::<Vec<_>>().join("\u{0}");
    for call in calls.split('\u{0}') {
        let said = talk.call("designer", call).unwrap_or_else(|why| panic!("{call}\n{why}"));
        assert!(said.contains("kept in DESIGN.canvas.md"), "{call}\n{said}");
    }
    let names: Vec<String> = talk.view("designer").canvas.into_iter().map(|part| part.name).collect();
    assert_eq!(names, ["screens", "life", "states", "things"]);
    assert!(talk.folder["DESIGN.canvas.md"].contains("# life: flow, at 2\n"));
    // Another chat, in an app started again, reads what this one left.
    talk.canvases = canvas::canvases();
    talk.beside_the_app(|files, tools| pollster::block_on(chat::wake(&files, &tools, "designer"))).unwrap();
    assert_eq!(talk.view("designer").canvas.len(), 4);
}

#[test]
fn the_model_is_told_only_of_the_kinds_it_can_make() {
    let store = Database::in_memory();
    let mut talk = Talk::new(&store).with_a_designer();
    // (With its tools in every prompt, so that all of them are told at once.)
    talk.beside_the_app(|files, _| chat::agents::set(&files, "designer", "tools", "canvas")).unwrap();
    let told = talk.view("designer").tools_section;
    assert!(told.contains("- mockup: ") && told.contains("- drawing: ") && !told.contains("- picture: "), "{told}");
}

/// What was said before, as the history keeps it: the person's words, any call, and the reply, each
/// request with its end.
fn was_said(talk: &Talk, agent: &str, person: &str, calls: &[(&str, &str)]) {
    let mut messages = vec![Message::now(Role::Person, person)];
    messages.extend(calls.iter().map(|(call, input)| Message::now(Role::Tool, Called::new(call, input, Ok("done".into())).write())));
    messages.extend([Message::now(Role::Model, "think [x]\nact [reply(ok)]"), Message::now(Role::Ended, "replied")]);
    talk.store.agents().unwrap().append(agent, &messages).unwrap();
}

#[test]
fn a_live_piece_is_at_the_message_that_showed_it_however_many_requests_came_before() {
    let store = Database::in_memory();
    let mut talk = Talk::new(&store);
    was_said(&talk, "chat", "hello", &[]);
    was_said(&talk, "chat", "and?", &[]);
    was_said(&talk, "chat", "a score", &[("live.show", "game, - label: Round 1")]);
    was_said(&talk, "chat", "thanks", &[]);
    let view = talk.view("chat");
    let at = view.live[0].shown_at;
    assert!(at == 5 && view.history[at].words.contains("live.show"), "{at}: {:?}", view.history);
}

/// The person sets a control, opens another agent and comes back, twice: the agent is told what they
/// set and nothing else, and they see it.
#[gpui::test]
fn what_the_person_set_in_a_live_piece_is_theirs_after_another_agent_was_open(cx: &mut gpui::TestAppContext) {
    let store = Database::in_memory();
    let mut talk = Talk::new(&store);
    let elements = "- label: Volume\n- slider: Volume\n  - max: 100\n  - value: 10\n- color-picker: Accent\n  - value: #d9733f\n- input: Name\n  - value: Ada\n- select: Size\n  - option: Small\n  - option: Large\n- rating: Fun";
    was_said(&talk, "chat", "a mixer", &[("live.show", &format!("mix, <<<\n{elements}\n>>>"))]);
    chat::new_chat(&talk.store.agents().unwrap(), "other", "Be kind.").unwrap();
    was_said(&talk, "other", "hi", &[]);
    crate::chat::tests::ready(cx);
    let cx = cx.add_empty_window();
    let (mut board, mut kept) = (genui::live::Board::new(talk.pieces.clone()), Typed::default());
    let set_in = |talk: &mut Talk| talk.view("chat").rendered.split("### mix\n").nth(1).unwrap().split("\n## memory").next().unwrap().to_string();
    let draws = |board: &genui::live::Board, kept: &mut Typed, cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| drop(board.draw("mix", kept, std::rc::Rc::new(|_, _, _| {}), window, cx).unwrap()));
    };

    let view = talk.view("chat");
    cx.update(|_, cx| board.follow("chat", &view.live, &kept, cx));
    draws(&board, &mut kept, cx);
    cx.update(|_, cx| board.hold(&kept, cx));
    // The colour is written with small letters, and is not theirs for that.
    assert!(set_in(&mut talk).contains("\nThe person has set nothing in it."), "{}", set_in(&mut talk));

    let ids: Vec<(String, String)> = genui::read(elements).unwrap().fill(&format!("{}/live/mix", crate::chat::CHAT_PAGE)).controls.iter().map(|(name, node)| (name.to_string(), node.id.to_string())).collect();
    let id = |name: &str| ids.iter().find(|(one, _)| one == name).unwrap().1.clone();
    cx.update(|window, cx| {
        kept.find::<SliderState>(&id("volume")).unwrap().update(cx, |slider, cx| slider.set_value(80., window, cx));
        kept.find::<InputState>(&id("name")).unwrap().update(cx, |input, cx| input.set_value("", window, cx));
    });
    for _ in 0..2 {
        cx.update(|_, cx| board.put_away(&kept, cx));
        kept.forget_inside(crate::chat::CHAT_PAGE);
        let (other, view) = (talk.view("other"), talk.view("chat"));
        assert!(set_in(&mut talk).contains("Set by the person: Volume = 80, Name = (emptied)\n"), "{}", set_in(&mut talk));
        cx.update(|_, cx| board.follow("other", &other.live, &kept, cx));
        cx.update(|_, cx| board.put_away(&kept, cx));
        cx.update(|_, cx| board.follow("chat", &view.live, &kept, cx));
        draws(&board, &mut kept, cx);
        cx.update(|_, cx| {
            assert_eq!(f32::from(kept.find::<SliderState>(&id("volume")).unwrap().read(cx).value().end()), 80.);
            assert_eq!(kept.find::<InputState>(&id("name")).unwrap().read(cx).value(), "");
            board.hold(&kept, cx);
        });
        let told = set_in(&mut talk);
        assert!(told.contains("\n  - value: 80\n") && !told.contains("Ada") && !told.contains("not answered"), "{told}");
    }
}

/// What a piece's button says when the person has picked the second of what there is to pick; the
/// label of that, where each answer is a button.
fn answered(piece: &str) -> String {
    let filled = genui::read(piece).unwrap().fill("");
    let says: Vec<String> = filled.shown.iter().filter_map(|shown| match shown {
        Shown::Element(Node { element: Element::Button { say: Some(say), .. }, .. }) => Some(say.to_string()),
        _ => None,
    }).collect();
    let options: Vec<&str> = piece.lines().filter_map(|line| line.trim().strip_prefix("- option: ")).collect();
    match options.get(1) {
        Some(option) => reply::said(says.last().expect("a button"), &|_| Some(option.to_string())),
        None => says[1].clone(),
    }
}

#[test]
#[ignore = "asks the model on this machine"]
fn the_local_model_keeps_a_quizs_score_in_one_place_through_three_answers() {
    let store = Database::in_memory();
    let mut talk = Talk::new(&store);
    talk.say("chat", "Play a quiz with me: three questions about the planets, one at a time, with my score. Keep the question and the score in one live piece.").reply.unwrap();
    let mut texts = vec![talk.view("chat").live];
    for _ in 0..3 {
        let answer = answered(&texts.last().unwrap()[0].text);
        talk.say("chat", &answer).reply.unwrap();
        texts.push(talk.view("chat").live);
    }
    texts.iter().for_each(|pieces| println!("{pieces:#?}"));
    assert!(texts.iter().all(|pieces| pieces.len() == 1 && pieces[0].name == texts[0][0].name && pieces[0].shown_at == texts[0][0].shown_at), "one piece, in one place");
    assert!(texts.windows(2).all(|pair| pair[0][0].text != pair[1][0].text), "changed after each answer");
}

#[test]
#[ignore = "asks the model on this machine"]
fn the_local_model_reads_the_sliders_of_a_colour_mixer() {
    let store = Database::in_memory();
    let mut talk = Talk::new(&store);
    talk.say("chat", "Make a live color mixer: three sliders, Red, Green and Blue, each from 0 to 255.").reply.unwrap();
    let piece = talk.view("chat").live.remove(0).name;
    talk.set(&piece, &[("red", "200"), ("green", "40"), ("blue", "90")]);
    let reply = talk.say("chat", "Which color have I mixed now? Give it as hex.").reply.unwrap();
    assert!(reply.to_lowercase().contains("c8285a"), "{reply}");
}

#[test]
#[ignore = "asks the model on this machine"]
fn the_local_model_hangs_a_wallpaper_it_picks_and_one_it_draws() {
    let store = Database::in_memory();
    let picture = || {
        let preferences: dry_core::Preferences = crate::state::read_or_new(&store, crate::state::PREFERENCES);
        let (look, _) = crate::state::read_themes(&store).0.with_preferences(&preferences, &[]);
        look.picture(dry_core::id::PICTURE_BACKGROUND).map(|name| name.to_string()).unwrap_or_default()
    };
    let mut talk = Talk::new(&store);
    talk.say("chat", "Give the app a wallpaper with hills.").reply.unwrap();
    assert!(picture().starts_with("hills"), "{}", picture());
    talk.say("chat", "Now draw me one yourself: a night sky with a moon and some stars.").reply.unwrap();
    assert!(picture().starts_with("drawing"), "{}", picture());
}

#[test]
#[ignore = "asks the model on this machine"]
fn the_local_model_makes_a_page_and_a_key_that_opens_it() {
    let store = Database::in_memory();
    let mut talk = Talk::new(&store);
    talk.say("chat", "Make a page called recipes where I keep recipes, each with a title and its ingredients, and let cmd-e open it.").reply.unwrap();
    let page = crate::kinds::read(&store, "page", "recipes", None).unwrap();
    println!("{page}\n{}", crate::kinds::list(&store, "object").unwrap());
    assert!(page.contains("form") && crate::kinds::read(&store, "object", "recipes", None).is_ok(), "{page}");
    assert!(crate::kinds::read(&store, "key", "cmd-e", None).unwrap().contains("page: recipes"));
}

#[test]
#[ignore = "asks the model on this machine"]
fn the_local_model_makes_a_pet_and_shows_it() {
    let store = Database::in_memory();
    let mut talk = Talk::new(&store);
    talk.say("chat", "Make a new pet called ash, a small grey cat with green eyes, and let me see it.").reply.unwrap();
    println!("{}", crate::kinds::read(&store, "pet", "ash", None).unwrap());
    let preferences: dry_core::Preferences = crate::state::read_or_new(&store, crate::state::PREFERENCES);
    assert_eq!(preferences.view.pet.map(|pet| pet.to_string()).as_deref(), Some("ash"));
}

/// Shows a mockup that can be walked and a flow, then changes one of them in its place.
fn is_designed(words: &str, remark: &str) {
    let store = Database::in_memory();
    let mut talk = Talk::new(&store).with_a_designer();
    talk.say("designer", words).reply.unwrap();
    let before = talk.view("designer").canvas;
    println!("{}", talk.folder["DESIGN.canvas.md"]);
    let mockup = before.iter().find(|part| part.kind == "mockup").expect("a mockup");
    assert!(before.iter().any(|part| part.kind == "flow"), "a flow");
    assert!(mockup.text.matches("## ").count() >= 2 && mockup.text.contains("shows: "), "two screens to walk: {}", mockup.text);
    talk.say("designer", &format!("On the canvas, the part {}: {remark}", mockup.name)).reply.unwrap();
    let after = talk.view("designer").canvas;
    println!("{}", talk.folder["DESIGN.canvas.md"]);
    assert_eq!(after.iter().map(|part| &part.name).collect::<Vec<_>>(), before.iter().map(|part| &part.name).collect::<Vec<_>>(), "in its place");
    assert_ne!(after.iter().find(|part| part.name == mockup.name).unwrap().text, mockup.text, "changed");
    // Kept for a person to look at, where the environment says so.
    if let Ok(folder) = std::env::var("DRY_KEEP_CANVAS") {
        std::fs::write(format!("{folder}/{}.canvas.md", words.split(' ').nth(3).unwrap_or("app")), &talk.folder["DESIGN.canvas.md"]).unwrap();
    }
}

#[test]
#[ignore = "asks the model on this machine"]
fn the_local_model_shows_the_design_of_a_habit_tracker() {
    is_designed("I want a habit tracker with streaks. Show me the design first.", "the button that adds a habit should be on top, above the habits.");
}

#[test]
#[ignore = "asks the model on this machine"]
fn the_local_model_shows_the_design_of_a_checkout() {
    is_designed("I want a multi-step checkout for a small shop. Show me the design first.", "show the total on every step.");
}
