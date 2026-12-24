//! Adding a model, in a window of GPUI's own for tests and a state folder of the test's own.

use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::sync::Arc;

use chat::Listed;
use engine::inference::Makes;
use engine::{Markdown, Memory};
use gpui::{TestAppContext, WindowHandle};

use super::*;
use crate::chat::tests::ready;
use crate::panes::moved::{Folder, reads};

fn window(name: &str, cx: &mut TestAppContext) -> (Folder, WindowHandle<Add>) {
    let folder = Folder::new(name);
    ready(cx);
    reads(&folder, cx);
    let window = cx.add_window(Add::shut);
    (folder, window)
}

fn offer(name: &str) -> Offer {
    Offer { base: "http://127.0.0.1:9/v1".into(), api: Api::Chat, has_key: false, model: Listed { name: name.into(), makes: Makes::default(), holds: Some(65_536) } }
}

fn thinks(cx: &mut TestAppContext) -> Option<String> {
    cx.update(|cx| current(cx).picks.think.clone())
}

/// The address and the key are typed, and its models asked for, until there is an answer.
fn ask(window: &WindowHandle<Add>, address: &str, key: &str, cx: &mut TestAppContext) {
    window
        .update(cx, |add, window, cx| {
            add.go(Way::Address, cx);
            add.base.update(cx, |base, cx| base.set_value(address.to_string(), window, cx));
            add.key.update(cx, |box_, cx| box_.set_value(key.to_string(), window, cx));
            add.ask_there(cx);
        })
        .unwrap();
    for _ in 0..400 {
        cx.executor().advance_clock(std::time::Duration::from_millis(50));
        cx.run_until_parked();
        if window.update(cx, |add, _, _| add.there != There::Asking).unwrap() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("no answer");
}

#[gpui::test]
fn the_only_one_found_is_used_where_nobody_thinks_and_of_several_the_one_that_is_pressed(cx: &mut TestAppContext) {
    let (_folder, window) = window("add-only", cx);
    let found = |offers: Vec<Offer>, cx: &mut TestAppContext| window.update(cx, |add, _, cx| add.looked(Ok(offers), cx)).unwrap();
    found(vec![offer("large-1"), offer("large-2")], cx);
    assert_eq!(thinks(cx), None, "which of them is the person's to say");
    found(vec![offer("large-1")], cx);
    assert_eq!(thinks(cx).as_deref(), Some("large-1"));
    found(vec![offer("large-2")], cx);
    assert_eq!(thinks(cx).as_deref(), Some("large-1"), "somebody thinks already");
    window.update(cx, |add, _, cx| add.use_it(&offer("large-2"), cx)).unwrap();
    assert_eq!(thinks(cx).as_deref(), Some("large-2"), "Use always means it thinks from now on");
    // The same one again is no second file.
    window.update(cx, |add, _, cx| add.use_it(&offer("large-1"), cx)).unwrap();
    assert_eq!(cx.update(|cx| current(cx).endpoints.len()), 2);
}

#[gpui::test]
fn a_key_that_is_refused_empties_its_own_box_alone(cx: &mut TestAppContext) {
    let (_folder, window) = window("add-refused", cx);
    let listens = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/v1", listens.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listens.incoming() {
            let mut stream = stream.unwrap();
            let _ = BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok).take_while(|line| !line.is_empty()).count();
            let _ = stream.write_all(b"HTTP/1.1 401 No\r\nContent-Length: 2\r\nConnection: close\r\n\r\nno");
        }
    });
    ask(&window, &address, "dummy-key-1", cx);
    let (there, base, key) = window
        .update(cx, |add, window, cx| {
            let _ = add.render(window, cx);
            (add.there.clone(), add.base.read(cx).value().to_string(), add.key.read(cx).value().to_string())
        })
        .unwrap();
    assert!(matches!(there, There::Failed(Trouble::KeyRefused { status: 401, .. }, true)), "{there:?}");
    assert_eq!((base, key.as_str()), (address, ""));
}

#[gpui::test]
fn a_program_that_sends_words_away_waits_for_a_yes_to_its_line(cx: &mut TestAppContext) {
    let (_folder, window) = window("add-program", cx);
    let program = dry_core::models::shipped_endpoint("claude").unwrap();
    window.update(cx, |add, _, cx| add.use_program(program, cx)).unwrap();
    assert!(window.update(cx, |add, _, _| add.asks.is_some()).unwrap());
    assert_eq!(thinks(cx), None);
    assert!(!cx.update(|cx| current(cx).agreed(program)));
}

/// The box for a name is one press from a list, and what is typed there is asked of the same address.
#[gpui::test]
fn a_model_that_its_servers_list_leaves_out_is_used_by_its_name(cx: &mut TestAppContext) {
    let (_folder, window) = window("add-unlisted", cx);
    let base = super::look::tests::serves(|head| match head {
        _ if head.starts_with("get /v1/models") => ("200 OK", r#"{"data":[{"id":"listed-1"}]}"#),
        _ if head.contains("hidden-1") => ("200 OK", r#"{"choices":[{"message":{"content":"yes"}}]}"#),
        _ => ("404 Not Found", "{}"),
    });
    ask(&window, &base, "", cx);
    assert!(matches!(window.update(cx, |add, _, _| add.there.clone()).unwrap(), There::Found(offers) if offers.len() == 1));
    by_name(&window, "hidden-1", cx);
    let used = thinks(cx).unwrap();
    assert_eq!(cx.update(|cx| current(cx).endpoint(&used).map(|one| (one.address.clone(), one.model.clone()))), Some((base, "hidden-1".to_string())));
}

/// The name is typed, and the model asked for its yes until there is an answer.
fn by_name(window: &WindowHandle<Add>, name: &str, cx: &mut TestAppContext) {
    window
        .update(cx, |add, window, cx| {
            add.there = There::Nameless;
            add.name.update(cx, |box_, cx| box_.set_value(name.to_string(), window, cx));
            add.use_typed(None, cx);
        })
        .unwrap();
    while window.update(cx, |add, _, _| add.there == There::Asking).unwrap() {
        std::thread::sleep(std::time::Duration::from_millis(5));
        cx.executor().advance_clock(std::time::Duration::from_millis(50));
        cx.run_until_parked();
    }
    assert_eq!(window.update(cx, |add, _, _| add.problem.clone()).unwrap(), None);
}

/// The whole way with a server of this machine: its address is typed, then the model's name (a server may keep one
/// out of its list), and the chat answers: `DRY_MODEL=… cargo test -p dry a_server_of_this_machine -- --ignored`.
#[gpui::test]
#[ignore = "asks the model on this machine that DRY_MODEL names"]
fn a_server_of_this_machine_is_added_and_the_chat_thinks_with_it(cx: &mut TestAppContext) {
    let model = std::env::var("DRY_MODEL").expect("DRY_MODEL names the model to ask");
    let (_folder, window) = window("add-real", cx);
    ask(&window, &std::env::var("DRY_SERVER").unwrap_or("http://127.0.0.1:8873".into()), "", cx);
    by_name(&window, &model, cx);
    let (name, asked, length) = cx.update(|cx| {
        let now = current(cx);
        let name = now.picks.think.clone().unwrap();
        (name.clone(), now.endpoint(&name).unwrap().model.clone(), now.length(&name))
    });
    assert_eq!(asked, model);
    println!("{name}: {length:?}");
    // (Not by its page: in a test that is one thread with the request, and a tool that waits for it never ends.)
    let choices = cx.update(|cx| think::choices(cx));
    let files = chat::over_shipped(Arc::new(Markdown::new(Arc::new(Memory::default()))));
    let tools = chat::toolbox(Arc::new(std::sync::Mutex::new(chat::Themes::of(Vec::new()))), &chat::Desk::closed());
    for (words, right) in [("What is 17 times 3? Say the number only.", "51"), ("A farmer has 17 sheep. All but 9 run away. How many are left? Say the number only.", "9")] {
        let inference = chat::inference_of(&files, &choices, "chat").unwrap();
        let sent = pollster::block_on(chat::send(&files, &tools, inference, "chat", words, &chat::Stop::default()));
        let steps: Vec<&str> = sent.steps.iter().map(|(what, _)| what.as_str()).collect();
        println!("{words}\n  {:?}\n  {steps:?}", sent.reply);
        assert!(sent.reply.unwrap().contains(right));
    }
}
