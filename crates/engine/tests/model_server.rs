//! What goes to a model's server, and what is made of its answers: against a server of our own on
//! this computer, that writes down every request. The key is a made-up one.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use engine::inference::key::Key;
use engine::inference::length::Told;
use engine::inference::local::{Api, listed};
use engine::inference::trouble::Trouble;
use engine::inference::tools::{self, Calls};
use engine::inference::{Makes, Offered};
use engine::{Error, Inference, Local};
use serde_json::{Value, json};

const KEY: &str = "dummy-key-1";

/// A request as it arrived: its first line, its headers in small letters, and its body.
#[derive(Clone, Debug)]
struct Came {
    line: String,
    headers: String,
    body: Value,
}

struct Server {
    base: String,
    came: Arc<Mutex<Vec<Came>>>,
}

impl Server {
    /// A server that answers each request with a status, more headers and a body.
    fn answering(answer: impl Fn(&Came) -> (u16, String, String) + Send + 'static) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/v1", listener.local_addr().unwrap());
        let came: Arc<Mutex<Vec<Came>>> = Arc::default();
        let kept = came.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                let mut reader = BufReader::new(stream);
                let mut head = String::new();
                while !head.ends_with("\r\n\r\n") && reader.read_line(&mut head).unwrap_or(0) > 0 {}
                let (line, headers) = head.split_once("\r\n").unwrap_or_default();
                let headers = headers.to_lowercase();
                let length = headers.lines().find_map(|line| line.strip_prefix("content-length: ")).map_or(0, |length| length.trim().parse().unwrap());
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let one = Came { line: line.to_string(), headers, body: serde_json::from_slice(&body).unwrap_or_default() };
                let (status, more, body) = answer(&one);
                kept.lock().unwrap().push(one);
                let whole = format!("HTTP/1.1 {status} Said\r\n{more}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                reader.get_mut().write_all(whole.as_bytes()).unwrap();
            }
        });
        Server { base, came }
    }

    fn came(&self) -> Vec<Came> {
        self.came.lock().unwrap().clone()
    }

    fn model(&self) -> Local {
        Local { base: self.base.clone(), model: "small".into(), key: Key::of(KEY).unwrap(), ..Local::default() }
    }
}

fn ok(body: Value) -> (u16, String, String) {
    (200, String::new(), body.to_string())
}

fn hello() -> (u16, String, String) {
    ok(json!({"choices": [{"message": {"content": "hello"}}]}))
}

fn ask(model: &Local) -> Result<String, Error> {
    pollster::block_on(model.ask("hi", None))
}

#[test]
fn the_models_are_the_servers_own_and_it_is_shown_the_key() {
    let server = Server::answering(|came| match came.headers.contains("authorization: bearer dummy-key-1") {
        true => ok(json!({"data": [{"id": "small"}, {"id": "large"}]})),
        false => (401, String::new(), json!({"error": {"message": "no key"}}).to_string()),
    });
    assert_eq!(pollster::block_on(listed(Api::Chat, &server.base, &Key::of(KEY).unwrap())).unwrap().iter().map(|model| model.name.as_str()).collect::<Vec<_>>(), ["large", "small"]);
    assert_eq!(server.came()[0].line, "GET /v1/models HTTP/1.1");
    let refused = pollster::block_on(listed(Api::Chat, &server.base, &Key::default())).unwrap_err();
    assert_eq!(refused, Trouble::KeyRefused { address: server.base.clone(), status: 401, words: "no key".into() });
}

#[test]
fn the_same_server_asked_as_another_model_is_shown_the_same_key() {
    let server = Server::answering(|_| hello());
    let first = Local { model: "large".into(), ..server.model() };
    assert_eq!(pollster::block_on(first.asked_as("small", Some("high")).unwrap().ask("hi", None)).unwrap(), "hello");
    let came = &server.came()[0];
    assert!(came.headers.contains("authorization: bearer dummy-key-1"));
    assert_eq!(came.body["model"], "small");
    assert!(came.body.to_string().contains("high"), "{}", came.body);
}

/// On this computer nobody ends a request that was let go of, and until it is answered the server is busy.
#[test]
fn a_request_that_was_let_go_of_has_its_place_until_the_server_is_done_with_it() {
    let server = Server::answering(|_| {
        std::thread::sleep(std::time::Duration::from_millis(200));
        hello()
    });
    let model = server.model();
    let mut asked = model.ask("hi", None);
    assert!(asked.as_mut().poll(&mut std::task::Context::from_waker(std::task::Waker::noop())).is_pending());
    drop(asked);
    drop(pollster::block_on(model.stand.turn(&server.base)));
    assert_eq!(server.came().len(), 1, "the next was let in while the first was answered");
}

#[test]
fn what_a_model_makes_is_what_its_servers_list_says_and_is_never_guessed() {
    let entries = json!([
        {"id": "a-vision-image", "object": "model"},
        {"id": "b", "architecture": {"input_modalities": ["text", "image"], "output_modalities": ["text"]}},
        {"id": "c", "architecture": {"input_modalities": ["text"], "output_modalities": ["image", "text"]}},
        {"id": "d", "capabilities": {"image_input": {"supported": true}}},
    ]);
    let server = Server::answering(move |_| ok(json!({ "data": entries })));
    let models = pollster::block_on(listed(Api::Messages, &server.base, &Key::default())).unwrap();
    assert_eq!(models.iter().map(|model| (model.makes.sees_pictures, model.makes.pictures)).collect::<Vec<_>>(), [(false, false), (true, false), (false, true), (true, false)]);
    assert_eq!(server.came()[0].line, "GET /v1/models?limit=1000 HTTP/1.1");
    assert_eq!(server.model().makes(), Makes::default());
    assert_eq!(Local { makes: models[1].makes, ..server.model() }.makes(), Makes { sees_pictures: true, pictures: false });
}

#[test]
fn only_what_the_person_set_is_sent() {
    // As some hosted servers do: a request with either of these is refused.
    let server = Server::answering(|came| match ["temperature", "chat_template_kwargs"].iter().find(|name| came.body.get(name).is_some()) {
        Some(name) => (400, String::new(), json!({"error": {"message": format!("Unsupported parameter: {name}")}}).to_string()),
        None => hello(),
    });
    assert_eq!(ask(&server.model()).unwrap(), "hello");
    let body = server.came()[0].body.clone();
    assert_eq!(body, json!({"model": "small", "messages": [{"role": "user", "content": "hi"}], "max_tokens": 4096, "stream": false}));

    let set = Local { temperature: Some(0.2), reasoning: "high".into(), ..server.model() };
    assert!(ask(&set).unwrap_err().to_string().ends_with("answered 400. It said: Unsupported parameter: temperature"));
    let body = server.came()[1].body.clone();
    assert_eq!((&body["temperature"], &body["chat_template_kwargs"]), (&json!(0.2), &json!({"reasoning_effort": "high"})));
}

/// The model wrote on until its window was full, since the server does not know the older name.
#[test]
fn an_answer_that_ran_past_its_window_is_asked_for_once_more_with_the_newer_name_of_the_limit() {
    let server = Server::answering(|came| match came.body.get("max_tokens") {
        Some(_) => (500, String::new(), json!({"error": {"message": "The session's transcript exceeded the model's context size."}}).to_string()),
        None => hello(),
    });
    assert_eq!(ask(&server.model()).unwrap(), "hello");
    // A prompt that is too long by itself is asked for no more than twice.
    let full = Server::answering(|_| (400, String::new(), json!({"error": {"message": "This is more than the context length."}}).to_string()));
    assert!(ask(&full.model()).is_err());
    assert_eq!((server.came().len(), full.came().len()), (2, 2));
    // Where the newer name was no help, the older one stays: a server that knows no other would be sent no limit.
    let short = Server::answering(|came| if came.body.to_string().contains("too much") { (400, String::new(), json!({"error": {"message": "This is more than the context length."}}).to_string()) } else { hello() });
    let model = short.model();
    assert!(pollster::block_on(model.ask("too much", None)).is_err());
    ask(&model).unwrap();
    assert_eq!(short.came()[2].body["max_tokens"], 4096);
}

#[test]
fn a_server_that_wants_the_newer_name_of_the_limit_gets_it() {
    let server = Server::answering(|came| match came.body.get("max_tokens") {
        Some(_) => (400, String::new(), json!({"error": {"message": "Unsupported parameter: 'max_tokens'. Use 'max_completion_tokens' instead."}}).to_string()),
        None => hello(),
    });
    let model = server.model();
    assert_eq!((ask(&model).unwrap(), ask(&model).unwrap()), ("hello".into(), "hello".into()));
    let named: Vec<bool> = server.came().iter().map(|came| came.body["max_completion_tokens"] == 4096).collect();
    assert_eq!(named, [false, true, true], "it is told once, and remembered");
}

#[test]
fn the_messages_api_is_asked_in_its_own_way() {
    let server = Server::answering(|_| ok(json!({"content": [{"type": "text", "text": "hel"}, {"type": "text", "text": "lo"}]})));
    let model = Local { api: Api::Messages, reasoning: "low".into(), ..server.model() };
    assert_eq!(ask(&model).unwrap(), "hello");
    let came = server.came()[0].clone();
    assert_eq!(came.line, "POST /v1/messages HTTP/1.1");
    assert!(came.headers.contains("x-api-key: dummy-key-1") && came.headers.contains("anthropic-version: 2023-06-01") && !came.headers.contains("authorization"));
    assert!(came.body.get("chat_template_kwargs").is_none());
}

#[test]
fn a_redirect_is_not_followed_so_the_key_reaches_no_other_server() {
    let other = Server::answering(|_| hello());
    let elsewhere = other.base.clone();
    let server = Server::answering(move |_| (307, format!("Location: {elsewhere}/chat/completions\r\n"), String::new()));
    assert!(ask(&server.model()).unwrap_err().to_string().contains("answered with a redirect, which is not followed"));
    assert!(pollster::block_on(listed(Api::Chat, &server.base, &Key::of(KEY).unwrap())).is_err());
    assert!(other.came().is_empty(), "{:?}", other.came());
}

#[test]
fn a_key_is_not_sent_over_plain_http_to_another_computer() {
    let model = Local { base: "http://models.example/v1".into(), model: "small".into(), key: Key::of(KEY).unwrap(), ..Local::default() };
    let refused = ask(&model).unwrap_err().to_string();
    assert!(refused.starts_with("Nothing was sent: http://models.example/v1 is plain http to another computer"), "{refused}");
}

#[test]
fn a_server_that_repeats_the_key_does_not_get_it_shown_or_kept() {
    let refusing = Server::answering(|_| (401, String::new(), format!("bad key {KEY}")));
    let refused = ask(&refusing.model()).unwrap_err();
    assert_eq!(refused.to_string(), format!("{} refused the key (401). It said: bad key [the key]", refusing.base));
    assert!(!format!("{refused:?}").contains(KEY));

    let repeating = Server::answering(|_| ok(json!({"choices": [{"message": {"content": format!("your key is {KEY}")}}]})));
    assert_eq!(ask(&repeating.model()).unwrap(), "your key is [the key]");
    assert!(!format!("{:?}", repeating.model().about()).contains(KEY));
}

#[test]
fn what_is_typed_is_counted_only_by_a_server_on_this_computer() {
    let server = Server::answering(|_| ok(json!({"count": 3, "max_model_len": 100})));
    let here = server.model();
    assert_eq!(pollster::block_on(here.count("a b c")), Some(3));
    // What its tokenizer says of the model is believed.
    assert_eq!(here.window(), Some(100));
    let hosted = Local { base: "https://models.invalid/v1".into(), ..server.model() };
    assert_eq!(pollster::block_on(hosted.count("a b c")), None);
}

/// What a server lists beside its models and says itself is another thing is not offered to talk with.
#[test]
fn what_a_list_says_is_no_chats_model_is_left_out() {
    let list = json!([{"id": "talks", "model_type": "vlm", "max_model_len": 4096}, {"id": "not told", "model_type": "llm", "max_model_len": null}, {"id": "says nothing"}, {"id": "odd kind", "model_type": "llama", "max_model_len": 4096}, {"id": "papers", "model_type": "markitdown", "max_model_len": null}, {"id": "numbers", "model_type": "embedding", "max_model_len": 512}, {"id": "ears", "model_type": "audio_stt"}]);
    let server = Server::answering(move |_| ok(json!({"data": list})));
    let names: Vec<String> = pollster::block_on(listed(Api::Chat, &server.base, &Key::default())).unwrap().into_iter().map(|model| model.name).collect();
    assert_eq!(names, ["not told", "odd kind", "says nothing", "talks"]);
}

#[test]
fn a_list_says_how_much_each_model_holds() {
    let server = Server::answering(|_| ok(json!({"data": [{"id": "large", "max_model_len": 1048576}, {"id": "quiet"}, {"id": "small", "meta": {"n_ctx": 4096, "n_ctx_train": 131072}}]})));
    let listed = pollster::block_on(listed(Api::Chat, &server.base, &Key::default())).unwrap();
    assert_eq!(listed.iter().map(|model| model.holds).collect::<Vec<_>>(), [Some(1_048_576), None, Some(4_096)]);
}

#[test]
fn a_server_that_refuses_a_prompt_as_too_long_is_believed_from_then_on() {
    let refusing = |words: &'static str| Server::answering(move |_| (400, String::new(), json!({"error": {"message": words}}).to_string()));
    let naming = refusing("This model's maximum context length is 8192 tokens. However, you requested 9000 tokens.");
    let model = Local { told: Told { set: Some(65_536), ..Told::default() }, max_tokens: 2_048, ..naming.model() };
    assert_eq!((model.window(), model.longest_answer()), (Some(65_536), Some(2_048)), "the answer's place is taken off once, by the engine");
    assert!(ask(&model).unwrap_err().to_string().contains("it holds 8192 tokens"));
    // Also for the next request, which is made anew.
    assert_eq!(Local { told: model.told, max_tokens: 2_048, ..naming.model() }.window(), Some(8_192));
    let silent = refusing("The session's transcript exceeded the model's context size.");
    let model = Local { max_tokens: 2_048, ..silent.model() };
    assert!(ask(&model).unwrap_err().to_string().contains("The length filled in for it is too high"));
    assert_eq!(model.window(), Some(32_768), "no length is made up");
}

#[test]
fn a_server_that_is_not_there_is_a_sentence() {
    let model = Local { base: "http://127.0.0.1:1/v1".into(), ..Local::default() };
    let problem = ask(&model).unwrap_err().to_string();
    assert!(problem.starts_with("Nothing answers at http://127.0.0.1:1/v1: "), "{problem}");
    let nowhere = ask(&Local::default()).unwrap_err().to_string();
    assert_eq!(nowhere, r#""" is not the address of a server: one begins with https:// or http://."#);
}

fn offered() -> Vec<Offered> {
    vec![Offered { name: "files.write".into(), description: "Writes.".into(), takes: json!({"type": "object", "properties": {"path": {"type": "string"}, "text": {"type": "string"}}}) }]
}

fn a_call(name: &str, with: Value) -> Value {
    json!({"id": "1", "type": "function", "function": {"name": name, "arguments": with.to_string()}})
}

/// The one tool of the small question is called, so tools are sent from then on, and the calls are data.
#[test]
fn a_server_that_takes_tools_is_known_by_one_small_question_and_its_calls_come_as_data() {
    let with = json!({"path": "a.py", "text": "print(\"one, two\")\n)]"});
    let gives = with.clone();
    let server = Server::answering(move |came| match came.body["tools"][0]["function"]["name"].as_str() {
        Some(name) if name == "files.write" => ok(json!({"choices": [{"finish_reason": "tool_calls", "message": {"content": "I write it.", "tool_calls": [a_call(name, gives.clone())]}}]})),
        Some(name) => ok(json!({"choices": [{"message": {"content": null, "tool_calls": [a_call(name, json!({"word": "yes"}))]}}]})),
        None => hello(),
    });
    let model = Local { calls: Calls::Tools, ..server.model() };
    assert_eq!(model.takes_tools(), None);
    assert!(pollster::block_on(model.learns_tools()) && pollster::block_on(model.learns_tools()));
    assert_eq!((server.came().len(), tools::heard(&server.base, "small")), (1, Some(true)), "it is asked once");
    let gave = pollster::block_on(model.ask_with("go", None, None, &offered())).unwrap();
    assert_eq!((gave.answered.words.as_str(), gave.calls[0].name.as_str(), &gave.calls[0].with), ("I write it.", "files.write", &with));
    assert_eq!(server.came()[1].body["messages"], json!([{"role": "user", "content": "go"}]), "the prompt stays one, and ours");
    // Where nobody chose tools, words it is, and nothing is asked.
    assert_eq!((server.model().takes_tools(), pollster::block_on(server.model().learns_tools()), server.came().len()), (Some(false), false, 2));
}

#[test]
fn a_server_that_refuses_tools_or_whose_model_calls_none_is_told_of_them_in_words() {
    let refusing = Server::answering(|came| if came.body["tools"].is_null() { hello() } else { (400, String::new(), json!({"error": {"message": "tools are not supported by this model"}}).to_string()) });
    let silent = Server::answering(|_| hello());
    for server in [&refusing, &silent] {
        let model = Local { calls: Calls::Tools, ..server.model() };
        assert!(!pollster::block_on(model.learns_tools()));
        assert_eq!(tools::heard(&server.base, "small"), Some(false));
    }
    // One that is not there now has said nothing of tools.
    let nowhere = Local { base: "http://127.0.0.1:1/v1".into(), model: "small".into(), calls: Calls::Tools, ..Local::default() };
    assert!(!pollster::block_on(nowhere.learns_tools()));
    assert_eq!(nowhere.takes_tools(), None);
}

#[test]
fn a_server_that_takes_no_dot_in_a_name_gets_another_mark_and_the_call_has_its_own_name_again() {
    let server = Server::answering(|came| match came.body["tools"][0]["function"]["name"].as_str().unwrap_or_default() {
        name if name.contains('.') => (400, String::new(), json!({"error": {"message": "Invalid 'tools[0].function.name': string does not match pattern"}}).to_string()),
        name => ok(json!({"choices": [{"message": {"tool_calls": [a_call(name, json!({"path": "dummy-key-1"}))]}}]})),
    });
    let model = server.model();
    let gave = pollster::block_on(model.ask_with("go", None, None, &offered())).unwrap();
    assert_eq!(gave.calls[0].name, "files.write");
    assert!(!gave.calls[0].with.to_string().contains(KEY), "a key is not kept in a call either");
    pollster::block_on(model.ask_with("go", None, None, &offered())).unwrap();
    assert_eq!(server.came().len(), 3, "it is refused once");
}

#[test]
fn the_messages_api_takes_tools_and_gives_calls_in_its_own_shape() {
    let server = Server::answering(|came| ok(json!({"content": [{"type": "text", "text": "Now."}, {"type": "tool_use", "id": "1", "name": came.body["tools"][0]["name"], "input": {"path": "a"}}], "stop_reason": "tool_use"})));
    let model = Local { api: Api::Messages, calls: Calls::Tools, ..server.model() };
    let gave = pollster::block_on(model.ask_with("go", None, None, &offered())).unwrap();
    assert_eq!((gave.answered.words.as_str(), gave.calls.len(), &gave.calls[0].with), ("Now.", 1, &json!({"path": "a"})));
    assert!(server.came()[0].body["tools"][0]["input_schema"].is_object());
}

/// Whoever hears it is told the words while they are made, and the answer is the same as one that came whole. A server
/// that gives none in pieces, and says so, is asked once more without.
#[test]
fn an_answer_in_pieces_is_heard_as_it_comes_and_a_server_that_gives_none_is_asked_without() {
    let heard: Arc<Mutex<String>> = Arc::default();
    let hearing = |base: &str| {
        let kept = heard.clone();
        let hears: engine::inference::Hears = Arc::new(move |heard| match heard {
            engine::inference::Heard::Thinks(words) => kept.lock().unwrap().push_str(&format!("({words})")),
            engine::inference::Heard::Writes(words) => kept.lock().unwrap().push_str(words),
            engine::inference::Heard::WaitsForPlan(_) => {}
        });
        Local { base: base.to_string(), model: "small".into(), stand: engine::inference::line::Stand { hears: Some(hears), ..Default::default() }, ..Local::default() }
    };
    let pieces = Server::answering(|_| {
        let piece = |delta: Value| format!("data: {}\n\n", json!({"choices": [{"delta": delta}]}));
        let body = [piece(json!({"reasoning_content": "hm"})), piece(json!({"content": "Hel"})), piece(json!({"content": "lo"})), "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n".into()].concat();
        (200, "Content-Type: text/event-stream\r\n".into(), body)
    });
    assert_eq!(pollster::block_on(hearing(&pieces.base).ask("hi", None)).unwrap(), "Hello");
    assert_eq!((heard.lock().unwrap().as_str(), &pieces.came()[0].body["stream"]), ("(hm)Hello", &json!(true)));
    let whole = Server::answering(|came| match came.body["stream"] == json!(true) {
        true => (400, String::new(), json!({"error": {"message": "stream is not supported"}}).to_string()),
        false => (200, String::new(), json!({"choices": [{"message": {"content": "Hi"}}]}).to_string()),
    });
    let model = hearing(&whole.base);
    assert_eq!(pollster::block_on(model.ask("hi", None)).unwrap(), "Hi");
    assert_eq!(pollster::block_on(model.ask("hi", None)).unwrap(), "Hi");
    assert_eq!(whole.came().iter().map(|came| came.body["stream"] == json!(true)).collect::<Vec<_>>(), [true, false, false], "asked so once, and never again");
}

/// One that takes neither the limit's old name nor an answer in pieces is asked without either; one that is only busy
/// is not asked again, whatever is `upstream` of it.
#[test]
fn a_server_is_asked_again_for_each_thing_it_refuses_and_never_because_it_is_busy() {
    let hearing = |base: &str| {
        let hears: engine::inference::Hears = Arc::new(|_| {});
        Local { base: base.to_string(), model: "small".into(), stand: engine::inference::line::Stand { hears: Some(hears), ..Default::default() }, ..Local::default() }
    };
    let refused = |words: &str| (400, String::new(), json!({"error": {"message": words}}).to_string());
    let picky = Server::answering(move |came| match (came.body["max_tokens"].is_null(), came.body["stream"] != true) {
        (false, _) => refused("Use 'max_completion_tokens' instead."),
        (_, false) => refused("You must be verified to stream this model."),
        _ => hello(),
    });
    assert!(pollster::block_on(hearing(&picky.base).ask("hi", None)).is_ok());
    assert_eq!(picky.came().len(), 3);
    let busy = Server::answering(|_| (503, String::new(), "upstream connect error, reset by the stream".into()));
    assert!(pollster::block_on(hearing(&busy.base).ask("hi", None)).is_err());
    let limited = Server::answering(|_| (400, String::new(), json!({"error": {"message": "the upstream provider is limited"}}).to_string()));
    assert!(pollster::block_on(hearing(&limited.base).ask("hi", None)).is_err());
    assert_eq!((busy.came().len(), limited.came().len()), (1, 1));
}

/// It thought, and wrote nothing: that is one of no words, as from a server that answers whole.
#[test]
fn an_answer_in_pieces_that_was_only_thought_is_one_of_no_words() {
    let server = Server::answering(|_| (200, "Content-Type: text/event-stream\r\n".into(), "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"hm\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n".into()));
    let hears: engine::inference::Hears = Arc::new(|_| {});
    let model = Local { base: server.base.clone(), model: "small".into(), stand: engine::inference::line::Stand { hears: Some(hears), ..Default::default() }, ..Local::default() };
    assert_eq!(pollster::block_on(model.ask("hi", None)).unwrap(), "");
}

/// A computer that is off says nothing at all, and the system would wait for minutes for it. One that is there may think
/// for as long as it takes.
#[test]
fn a_computer_that_is_off_is_known_in_seconds_and_one_that_thinks_longer_than_that_is_waited_for() {
    // (An address that no computer has: RFC 5737.)
    let off = std::thread::spawn(|| {
        let began = std::time::Instant::now();
        let model = Local { base: "http://192.0.2.1:9/v1".into(), model: "small".into(), ..Local::default() };
        (pollster::block_on(model.ask("hi", None)).is_err(), began.elapsed().as_secs())
    });
    let server = Server::answering(|_| {
        std::thread::sleep(std::time::Duration::from_secs(7));
        ok(json!({ "choices": [{ "message": { "content": "there" } }] }))
    });
    assert_eq!(pollster::block_on(server.model().ask("hi", None)).unwrap(), "there");
    let (has_failed, seconds) = off.join().unwrap();
    assert!(has_failed && seconds < 10, "{seconds} s");
}
