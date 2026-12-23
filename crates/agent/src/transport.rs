//! A transport: sends one request to the model server and gives back the
//! reply, as it came. It decides nothing: a reply of 500 is still a reply,
//! and the engine words what it means. Only a server that cannot be reached
//! at all, or a stop, is a problem here.
//!
//! ```text
//!   Request (from the engine) ──► Transport ──► Reply { status, body }
//!            + the endpoint's address and key
//!                                     └──► grows(&Growing), again and again:
//!                                          the answer so far, for the person
//! ```
//!
//! The answer is written slowly, and the person may stop it. One thread
//! cannot wait for the server and look at the stop at the same time, so
//! `Http` uses two:
//!
//! ```text
//!   the reading thread                        the caller's thread
//!   ask the server, wait, read ── Arrived ──► add to the body, call `grows`,
//!   (blocked while the server is silent)      look at the stop, every 50 ms
//!            ▲                                         │ stopped?
//!            └──────── the connection is closed ◄──────┘
//! ```
//!
//! Closing the connection ends the reading thread, and tells the server
//! that nobody listens, so it stops writing the answer.
//!
//! Where the key may go: only to the endpoint's own address. A redirect is
//! never followed (it would carry the key to whatever host the server
//! names); plain `http://` carries a key only to this machine; and a reply
//! that repeats the key shows `[the key]` in its place. That holds for what
//! is shown live too: this file is the only one that knows the key, so it
//! hands out the answer so far with the key already hidden (`Hidden`), and
//! never the raw chunks.
//!
//! (Java: `Transport` is an interface. `Http` sends over the network;
//! `Recorded` answers from a list, for the tests.)

/// Where a key may go: the one file both model hosts compile in.
// (`#[path]`: this module's text is that file.)
#[path = "../../engine/src/inference/address.rs"]
mod address;

use crate::stop::Stop;
use address::may_carry_a_key;
use dry_core::engine::wire::{Growing, Listener, named, whole_body};
use dry_core::engine::{Endpoint, KeyAs, Request};
use std::io::Read;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::Duration;

/// How long `Http` tries to connect to the model server. Not a limit on the
/// answer: once connected, a model may think for as long as it needs.
const MOST_TO_CONNECT: Duration = Duration::from_secs(30);

/// How often the stop is looked at while the server says nothing.
const LOOK_EVERY: Duration = Duration::from_millis(50);

/// The most bytes of one reply that are taken: far more than any answer, so
/// only a server that never ends its reply meets it.
const MOST_OF_A_REPLY: usize = 64 * 1024 * 1024;

/// The most bytes read at once.
const CHUNK: usize = 16 * 1024;

/// How many chunks may wait between the two threads. A server that sends
/// faster than they are taken waits, instead of filling the memory.
const CHUNKS_WAITING: usize = 16;

/// Why a stopped call has no reply.
pub const STOPPED: &str = "The model call was stopped.";

/// What a model server sent back: its status, and the body as text.
#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub status: u16,
    pub body: String,
}

/// Sends one request to a model server and waits for the whole reply.
// (`: Send`: a transport may be handed to another thread, as an app does
// when it runs steps in the background.)
pub trait Transport: Send {
    /// The reply, whatever its status, or why no reply came at all. While
    /// the reply arrives, `grows` is called with the answer so far; it is
    /// only for showing, and the reply at the end is what counts.
    // (`&mut dyn FnMut(&Growing)`: a function the caller passes in, as a
    // Java `Consumer<Growing>`; it may change what it holds.)
    fn send(&self, endpoint: &Endpoint, request: &Request, grows: &mut dyn FnMut(&Growing)) -> Result<Reply, String>;
}

/// Plain HTTP over the network.
pub struct Http {
    /// Set by the person: the call under way is cut off.
    stop: Stop,
}

/// What the reading thread hands over, in order: the status once, then the
/// body's bytes as they come. When the body has ended the thread ends, and
/// so does the channel.
enum Arrived {
    Status(u16),
    Bytes(Vec<u8>),
    /// The server could not be reached, or broke off before the body's end.
    Broke(String),
}

impl Http {
    /// A transport whose calls end when `stop` is set. Like every `Stop`, it
    /// is for one job: once set, no later call goes out.
    pub fn new(stop: Stop) -> Http {
        Http { stop }
    }

    /// Take what the reading thread hands over, until the reply has ended,
    /// the person stops it, or it is too long.
    fn listen(&self, endpoint: &Endpoint, arrivals: &Receiver<Arrived>, key: Option<&str>, grows: &mut dyn FnMut(&Growing)) -> Result<Reply, String> {
        let mut listener = Listener::new(&endpoint.api)?;
        let mut status = None;
        let mut body: Vec<u8> = Vec::new();
        loop {
            if self.stop.stopped() {
                return Err(STOPPED.to_string());
            }
            match arrivals.recv_timeout(LOOK_EVERY) {
                Ok(Arrived::Status(given)) => status = Some(given),
                Ok(Arrived::Bytes(bytes)) => {
                    body.extend_from_slice(&bytes);
                    if body.len() > MOST_OF_A_REPLY {
                        return Err(format!("The model server at {} sent more than {} MB without ending its reply, so the call was cut off.", endpoint.address, MOST_OF_A_REPLY / 1024 / 1024));
                    }
                    if listener.feed(&bytes) {
                        grows(&Hidden(key).in_growing(listener.growing()));
                    }
                }
                // What came before the break is still handed on: the engine
                // sees that the answer has no end, and says so.
                Ok(Arrived::Broke(_)) if status.is_some() && !body.is_empty() => break,
                Ok(Arrived::Broke(problem)) => return Err(problem),
                Err(RecvTimeoutError::Timeout) => {}
                // The reading thread is done: that was the whole body.
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        let status = status.ok_or_else(|| format!("The model server at {} gave no reply.", endpoint.address))?;
        // (`from_utf8_lossy`: a byte that is not text becomes a mark, instead of a failure.)
        let body = String::from_utf8_lossy(&body).to_string();
        Ok(Reply { status, body: without_the_key(&endpoint.api, body, key)? })
    }
}

impl Transport for Http {
    fn send(&self, endpoint: &Endpoint, request: &Request, grows: &mut dyn FnMut(&Growing)) -> Result<Reply, String> {
        // A model that is a program on this machine is run, not sent to.
        if endpoint.api == dry_core::engine::wire::command::NAME {
            return crate::program::ask(endpoint, request, &self.stop);
        }
        // (`filter`: an empty key is no key.)
        let key = key(endpoint)?.filter(|key| !key.is_empty());
        if key.is_some() && !may_carry_a_key(&endpoint.address) {
            return Err(format!("{}: a key is only sent over https://, or to this machine.", endpoint.address));
        }
        // An agent of its own for each call, so closing it closes this call only.
        let agent = agent();
        let outgoing = outgoing(&agent, endpoint, request, key.as_deref());
        let (hand_over, arrivals) = sync_channel(CHUNKS_WAITING);
        let (address, body) = (endpoint.address.clone(), request.body.to_string());
        // (`move`: the thread takes these values with it, as it may outlive this call.)
        std::thread::spawn(move || read_the_reply(outgoing, &body, &address, &hand_over));
        let reply = self.listen(endpoint, &arrivals, key.as_deref(), grows);
        // Whatever happened, the connection is closed: a reply that ended
        // needs it no more, and a call cut off must not go on.
        agent.shutdown();
        reply
    }
}

/// The engine's loop asks through this transport: a server at an address,
/// or a program, whichever the endpoint is. Nobody watches the answer grow.
impl dry_core::engine::Inference for Http {
    fn ask(&mut self, endpoint: &Endpoint, request: &Request) -> Result<(u16, String), String> {
        let reply = self.send(endpoint, request, &mut |_| {})?;
        Ok((reply.status, reply.body))
    }
}

/// An HTTP client with no time limit on the answer (a model may think for a
/// long time), that hands back every status as a reply instead of an error,
/// and never follows a redirect: a 3xx comes back as a reply, and the engine
/// words it.
///
/// TLS is done with ring, named here: ureq is built without a crypto
/// library of its own (see the workspace `Cargo.toml`), and refuses an
/// `https://` address when it is given none.
// (`allow(deprecated)`: rustls 0.23.48 marks ring's set as old because it
// lacks the post-quantum key exchange. ring is the backend this project
// chose, as the server's `identity.rs` says too.)
#[allow(deprecated)]
fn agent() -> ureq::Agent {
    let ring = std::sync::Arc::new(rustls::crypto::ring::default_provider());
    let tls = ureq::tls::TlsConfig::builder().unversioned_rustls_crypto_provider(ring).build();
    let config = ureq::Agent::config_builder().http_status_as_error(false).max_redirects(0).timeout_connect(Some(MOST_TO_CONNECT)).tls_config(tls).build();
    config.into()
}

/// The request as it goes out: its address, its headers, and the key.
// (Each `header` gives back the request with one more header, as a Java builder does.)
fn outgoing(agent: &ureq::Agent, endpoint: &Endpoint, request: &Request, key: Option<&str>) -> ureq::RequestBuilder<ureq::typestate::WithBody> {
    let mut outgoing = agent.post(format!("{}{}", endpoint.address, request.path)).content_type("application/json");
    for (name, value) in &request.headers {
        outgoing = outgoing.header(name, value);
    }
    match (key, &request.key) {
        (None, _) => outgoing,
        (Some(key), KeyAs::Bearer) => outgoing.header("authorization", format!("Bearer {key}")),
        (Some(key), KeyAs::Header(name)) => outgoing.header(name, key),
    }
}

/// The reading thread: send the request, and hand over what comes back. It
/// waits as long as the server does; closing the connection ends it.
fn read_the_reply(outgoing: ureq::RequestBuilder<ureq::typestate::WithBody>, body: &str, address: &str, hand_over: &SyncSender<Arrived>) {
    if let Err(problem) = read_each_chunk(outgoing, body, address, hand_over) {
        // (`let _ =`: when nobody listens any more, there is no one to tell.)
        let _ = hand_over.send(Arrived::Broke(problem));
    }
}

/// `Ok` when the body ended, or when nobody listens any more.
fn read_each_chunk(outgoing: ureq::RequestBuilder<ureq::typestate::WithBody>, body: &str, address: &str, hand_over: &SyncSender<Arrived>) -> Result<(), String> {
    let response = outgoing.send(body).map_err(|problem| format!("Could not reach the model server at {address}: {problem}."))?;
    let status = response.status().as_u16();
    let mut listening = hand_over.send(Arrived::Status(status)).is_ok();
    let mut reader = response.into_body().into_reader();
    let mut chunk = vec![0; CHUNK];
    while listening {
        let size = reader.read(&mut chunk).map_err(|problem| format!("The model server at {address} answered {status}, but its reply could not be read: {problem}."))?;
        if size == 0 {
            break;
        }
        listening = hand_over.send(Arrived::Bytes(chunk[..size].to_vec())).is_ok();
    }
    Ok(())
}

/// The names of the models a server has, asked at `<address>/models`, as
/// the chat API's servers answer it: `{ "data": [ { "id": "…" } ] }`. The
/// key, when one is needed, is read from the environment variable named.
pub fn models(address: &str, key_from: Option<&str>) -> Result<Vec<String>, String> {
    let address = address.trim().trim_end_matches('/');
    if !address.starts_with("http://") && !address.starts_with("https://") {
        return Err(format!("{address:?}: the address starts with http:// or https://, such as http://127.0.0.1:1234/v1"));
    }
    let key = match key_from.map(str::trim).filter(|name| !name.is_empty()) {
        None => None,
        Some(variable) => Some(std::env::var(variable).map_err(|_| format!("The key is read from the environment variable {variable}, which is not set."))?),
    };
    if key.is_some() && !may_carry_a_key(address) {
        return Err(format!("{address}: a key is only sent over https://, or to this machine."));
    }
    let mut asking = agent().get(format!("{address}/models"));
    if let Some(key) = &key {
        asking = asking.header("authorization", format!("Bearer {key}"));
    }
    let response = asking.call().map_err(|problem| format!("Could not reach the model server at {address}: {problem}."))?;
    let status = response.status().as_u16();
    let mut body = String::new();
    response.into_body().into_reader().take(MOST_OF_A_LIST).read_to_string(&mut body).map_err(|problem| format!("The list from {address} could not be read: {problem}."))?;
    if !(200..300).contains(&status) {
        let began: String = body.chars().take(200).collect();
        return Err(format!("{address}/models answered {status}: {began}"));
    }
    let list: serde_json::Value = serde_json::from_str(&body).map_err(|_| format!("{address}/models did not answer with a list of models."))?;
    let entries = list["data"].as_array().or_else(|| list["models"].as_array()).or_else(|| list.as_array());
    let name = |entry: &serde_json::Value| entry["id"].as_str().or_else(|| entry["name"].as_str()).or_else(|| entry.as_str()).map(str::to_string);
    let mut names: Vec<String> = entries.map(|entries| entries.iter().filter_map(name).collect()).unwrap_or_default();
    names.sort();
    names.dedup();
    if names.is_empty() {
        return Err(format!("{address}/models named no model."));
    }
    Ok(names)
}

/// The bytes of the picture at `address`, at most `most` of them: asked with
/// no key and no word on who asks, because the person pressed to load it.
/// A few redirects are followed, unlike a model's call: no key goes along,
/// and most picture addresses pass through one.
pub fn picture(address: &str, most: usize) -> Result<Vec<u8>, String> {
    let asking = agent().get(address).config().max_redirects(MOST_REDIRECTS).timeout_global(Some(MOST_FOR_A_PICTURE)).build();
    let response = asking.call().map_err(|problem| format!("The picture could not be loaded: {problem}."))?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(format!("The picture could not be loaded: its server answered {status}."));
    }
    let mut bytes = Vec::new();
    // (One more than the most, so a longer one is seen to be longer.)
    response.into_body().into_reader().take(most as u64 + 1).read_to_end(&mut bytes).map_err(|problem| format!("The picture could not be loaded: {problem}."))?;
    if bytes.len() > most { Err(format!("The picture is larger than {} MB, so it was not loaded.", most / 1024 / 1024)) } else { Ok(bytes) }
}

/// How many redirects a picture's address may pass through.
const MOST_REDIRECTS: u32 = 3;

/// How long a picture may take to come, all of it.
const MOST_FOR_A_PICTURE: Duration = Duration::from_secs(60);

/// The most of a model list that is read: a list is small.
const MOST_OF_A_LIST: u64 = 4 * 1024 * 1024;

/// The key, read from the environment variable the endpoint names. `None`
/// when the endpoint needs no key. The key is never printed or kept.
fn key(endpoint: &Endpoint) -> Result<Option<String>, String> {
    let Some(variable) = &endpoint.key_from else {
        return Ok(None);
    };
    match std::env::var(variable) {
        Ok(key) => Ok(Some(key)),
        Err(_) => Err(format!("The model's key is read from the environment variable {variable}, which is not set.")),
    }
}

/// What stands where the key was.
const IN_ITS_PLACE: &str = "[the key]";

/// A reply's body with the key, if the server repeated it (some error pages
/// do), replaced by `[the key]`, so it is never printed or kept.
///
/// A streamed answer may hold the key cut over two events, where no
/// replacing finds it. So the events are also put together as the engine
/// will do, and an answer that then shows the key is refused.
fn without_the_key(api: &str, body: String, key: Option<&str>) -> Result<String, String> {
    let Some(key) = key else {
        return Ok(body);
    };
    let body = body.replace(key, IN_ITS_PLACE);
    // A body that cannot be put together gives no answer either: the engine says why.
    let whole = whole_body(named(api)?, &body).unwrap_or_default();
    if whole.to_string().contains(key) {
        return Err("The model server's answer repeats the key, so it was not kept.".to_string());
    }
    Ok(body)
}

/// The key to hide in an answer that is still growing; `None` hides nothing.
///
/// It is hidden in the text put together so far, not in the chunks, because
/// a key may come cut over two of them. And the end of the text is held back
/// while it could be the beginning of the key:
///
/// ```text
///   key sk-12, so far "Use sk-1"    shown "Use "            the rest may become the key
///              so far "Use sk-12."  shown "Use [the key]."
///              so far "Use sk-1x"   shown "Use sk-1x"       it did not
/// ```
///
/// So what is shown only ever gets longer, and never holds a part of the key
/// that a later chunk would complete.
struct Hidden<'a>(Option<&'a str>);

impl Hidden<'_> {
    fn in_growing(&self, growing: &Growing) -> Growing {
        Growing {
            words: self.in_text(&growing.words),
            thought: self.in_text(&growing.thought),
            calls: growing.calls.iter().map(|name| self.in_text(name)).collect(),
        }
    }

    fn in_text(&self, text: &str) -> String {
        let Some(key) = self.0 else {
            return text.to_string();
        };
        let mut shown = String::new();
        let mut rest = text;
        // (`split_once`: the text before the first key, and the text after it.)
        while let Some((before, after)) = rest.split_once(key) {
            shown.push_str(before);
            shown.push_str(IN_ITS_PLACE);
            rest = after;
        }
        shown.push_str(&rest[..rest.len() - could_begin(rest, key)]);
        shown
    }
}

/// How many bytes at the end of `text` could be the beginning of `key`.
fn could_begin(text: &str, key: &str) -> usize {
    // (`char_indices().rev()`: each place a character of the key starts,
    // from the last one back, so the longest beginning is tried first.)
    for (size, _) in key.char_indices().rev() {
        if text.ends_with(&key[..size]) {
            return size;
        }
    }
    0
}

/// A transport that answers from a list of replies, in order, and keeps
/// every request it was sent, for the tests.
///
/// (A clone shares the same two lists: a test keeps one clone to look at,
/// and gives the other to the host. `Arc<Mutex<..>>` is one object shared by
/// all its holders, on any thread, changed by one holder at a time.)
#[cfg(test)]
#[derive(Clone, Default)]
pub struct Recorded {
    replies: std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<Reply>>>,
    sent: std::sync::Arc<std::sync::Mutex<Vec<Request>>>,
}

#[cfg(test)]
impl Recorded {
    /// A transport that gives these replies, one per request.
    pub fn answering(replies: Vec<Reply>) -> Recorded {
        let recorded = Recorded::default();
        recorded.replies.lock().unwrap().extend(replies);
        recorded
    }

    /// Every request sent so far, oldest first.
    pub fn sent(&self) -> Vec<Request> {
        self.sent.lock().unwrap().clone()
    }
}

#[cfg(test)]
impl Transport for Recorded {
    fn send(&self, endpoint: &Endpoint, request: &Request, grows: &mut dyn FnMut(&Growing)) -> Result<Reply, String> {
        self.sent.lock().unwrap().push(request.clone());
        let reply = self.replies.lock().unwrap().pop_front().ok_or_else(|| "The recorded server has no more replies.".to_string())?;
        let mut listener = Listener::new(&endpoint.api)?;
        // One event at a time, as a server writes them.
        for event in reply.body.split_inclusive("\n\n") {
            if listener.feed(event.as_bytes()) {
                grows(listener.growing());
            }
        }
        Ok(reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::thread;
    use std::time::Instant;

    fn endpoint(address: &str, key_from: Option<&str>) -> Endpoint {
        let key = key_from.map(|name| format!("- key: {name}\n")).unwrap_or_default();
        let text = format!("A test server.\n\n## endpoint\n- api: chat\n- address: {address}\n- model: small\n{key}");
        Endpoint::read("test", &text).unwrap()
    }

    /// Send with nobody watching the answer grow.
    fn send(http: &Http, endpoint: &Endpoint, request: &Request) -> Result<Reply, String> {
        http.send(endpoint, request, &mut |_| {})
    }

    fn request() -> Request {
        Request { path: "/chat/completions".into(), headers: vec![("x-extra".into(), "yes".into())], key: KeyAs::Bearer, body: json!({ "a": 1 }) }
    }

    /// Read the request to its end, which is `request()`'s body, or for one
    /// with no body its headers' end: they may come in two parts.
    fn whole_request(connection: &mut TcpStream) -> String {
        let mut received = String::new();
        let mut part = [0u8; 8192];
        while !received.ends_with("{\"a\":1}") && !(received.starts_with("GET ") && received.ends_with("\r\n\r\n")) {
            let size = connection.read(&mut part).unwrap();
            assert!(size > 0, "the request broke off: {received}");
            received.push_str(&String::from_utf8_lossy(&part[..size]));
        }
        received
    }

    /// A server on this machine that takes one request, then does what
    /// `then` says with the connection.
    fn server(then: impl FnOnce(TcpStream) + Send + 'static) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/v1", listener.local_addr().unwrap());
        let serving = thread::spawn(move || {
            let (mut connection, _) = listener.accept().unwrap();
            whole_request(&mut connection);
            then(connection);
        });
        (address, serving)
    }

    /// The start of a reply whose length is not said: it ends when the
    /// connection does.
    const STREAM: &str = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";

    /// One event of the chat API that adds `words` to the answer.
    fn event(words: &str) -> String {
        format!("data: {}\n\n", json!({ "choices": [{ "index": 0, "delta": { "content": words } }] }))
    }

    /// The events that end an answer of the chat API.
    fn end() -> String {
        format!("data: {}\n\ndata: [DONE]\n\n", json!({ "choices": [{ "index": 0, "delta": {}, "finish_reason": "stop" }] }))
    }

    /// Whether the other side closes the connection within a second: the
    /// next read then ends, or fails, instead of waiting.
    fn closed_within_a_second(mut connection: TcpStream) -> bool {
        connection.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        match connection.read(&mut [0u8; 64]) {
            Ok(size) => size == 0,
            Err(problem) => problem.kind() == std::io::ErrorKind::ConnectionReset,
        }
    }

    /// Set the stop after `wait`, from another thread, as a button would.
    fn stopping_after(wait: Duration) -> Stop {
        let stop = Stop::new();
        let button = stop.clone();
        thread::spawn(move || {
            thread::sleep(wait);
            button.stop();
        });
        stop
    }

    #[test]
    fn a_stop_cuts_off_a_silent_server_and_closes_the_connection() {
        let (seen, was_closed) = std::sync::mpsc::channel();
        let (address, serving) = server(move |connection| seen.send(closed_within_a_second(connection)).unwrap());
        let started = Instant::now();
        let problem = send(&Http::new(stopping_after(Duration::from_millis(100))), &endpoint(&address, None), &request()).unwrap_err();
        assert_eq!(problem, STOPPED);
        assert!(started.elapsed() < Duration::from_millis(400), "{:?}", started.elapsed());
        assert!(was_closed.recv().unwrap(), "the server still sees an open connection");
        serving.join().unwrap();
    }

    #[test]
    fn a_stop_in_the_middle_of_an_answer_closes_the_connection() {
        let (seen, was_closed) = std::sync::mpsc::channel();
        let (address, serving) = server(move |mut connection| {
            connection.write_all(format!("{STREAM}{}", event("Once upon")).as_bytes()).unwrap();
            seen.send(closed_within_a_second(connection)).unwrap();
        });
        // The person stops it as soon as the first words are there.
        let stop = Stop::new();
        let button = stop.clone();
        let mut words = String::new();
        let problem = Http::new(stop).send(&endpoint(&address, None), &request(), &mut |growing| {
            words = growing.words.clone();
            button.stop();
        });
        assert_eq!((problem, words.as_str()), (Err(STOPPED.to_string()), "Once upon"));
        assert!(was_closed.recv().unwrap(), "the server still sees an open connection");
        serving.join().unwrap();
    }

    #[test]
    fn a_stop_set_before_the_call_ends_it_at_once() {
        let stop = Stop::new();
        stop.stop();
        assert_eq!(send(&Http::new(stop), &endpoint("http://127.0.0.1:1/v1", None), &request()), Err(STOPPED.to_string()));
    }

    #[test]
    fn the_words_are_seen_before_the_answer_ends() {
        // The server writes the end only after the first words were seen.
        let (seen, was_seen) = std::sync::mpsc::channel::<()>();
        let (address, serving) = server(move |mut connection| {
            connection.write_all(format!("{STREAM}{}", event("Hello")).as_bytes()).unwrap();
            was_seen.recv_timeout(Duration::from_secs(5)).expect("the first words were not seen while the answer was open");
            connection.write_all(format!("{}{}", event(" there"), end()).as_bytes()).unwrap();
        });
        let mut watched = Vec::new();
        let reply = Http::new(Stop::new())
            .send(&endpoint(&address, None), &request(), &mut |growing| {
                watched.push(growing.words.clone());
                let _ = seen.send(());
            })
            .unwrap();
        serving.join().unwrap();
        assert_eq!(watched, ["Hello", "Hello there"]);
        // The engine gets every byte, as they came.
        assert_eq!(reply, Reply { status: 200, body: format!("{}{}{}", event("Hello"), event(" there"), end()) });
    }

    #[test]
    fn a_connection_lost_in_the_middle_gives_the_engines_sentence() {
        // The reply says it is longer than it is, so the break is seen.
        let begun = event("Half an ans");
        let answer = format!("HTTP/1.1 200 OK\r\nContent-Length: 5000\r\n\r\n{begun}");
        let (address, serving) = server(move |mut connection| connection.write_all(answer.as_bytes()).unwrap());
        let reply = send(&Http::new(Stop::new()), &endpoint(&address, None), &request()).unwrap();
        serving.join().unwrap();
        assert_eq!(reply.body, begun);
        let problem = whole_body(named("chat").unwrap(), &reply.body).unwrap_err();
        assert_eq!(problem, "The model's answer stopped before its end: the connection was lost, or the server broke off. Try again.");
    }

    #[test]
    fn a_connection_lost_before_the_answer_begins_is_a_sentence() {
        let (address, serving) = server(|mut connection| connection.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5000\r\n\r\n").unwrap());
        let problem = send(&Http::new(Stop::new()), &endpoint(&address, None), &request()).unwrap_err();
        serving.join().unwrap();
        assert!(problem.contains("answered 200, but its reply could not be read"), "{problem}");
    }

    #[test]
    fn a_reply_that_never_ends_is_cut_off() {
        let (address, serving) = server(|mut connection| {
            connection.write_all(STREAM.as_bytes()).unwrap();
            // A comment line of the stream, again and again, until the other side closes.
            let filler = vec![b':'; 1024 * 1024];
            while connection.write_all(&filler).is_ok() {}
        });
        let problem = send(&Http::new(Stop::new()), &endpoint(&address, None), &request()).unwrap_err();
        serving.join().unwrap();
        assert!(problem.ends_with("sent more than 64 MB without ending its reply, so the call was cut off."), "{problem}");
    }

    /// The server repeats the key in its answer, cut over two events.
    #[test]
    fn a_key_the_server_repeats_is_never_shown_and_never_kept() {
        let home = std::env::var("HOME").unwrap();
        let (first, last) = home.split_at(home.len() / 2);
        let (first, last) = (first.to_string(), last.to_string());
        let (address, serving) = server(move |mut connection| {
            connection.write_all(STREAM.as_bytes()).unwrap();
            for piece in [format!("It is {first}"), format!("{last}, yes")] {
                connection.write_all(event(&piece).as_bytes()).unwrap();
                thread::sleep(Duration::from_millis(50));
            }
            connection.write_all(end().as_bytes()).unwrap();
        });
        let mut watched = Vec::new();
        let problem = Http::new(Stop::new()).send(&endpoint(&address, Some("HOME")), &request(), &mut |growing| watched.push(growing.words.clone())).unwrap_err();
        serving.join().unwrap();
        assert_eq!(watched, ["It is ", "It is [the key], yes"]);
        assert_eq!(problem, "The model server's answer repeats the key, so it was not kept.");
    }

    #[test]
    fn a_text_that_could_become_the_key_is_held_back_until_it_is_clear() {
        let hidden = Hidden(Some("sk-12"));
        assert_eq!(hidden.in_text("Use sk-1"), "Use ");
        assert_eq!(hidden.in_text("Use sk-12."), "Use [the key].");
        assert_eq!(hidden.in_text("Use sk-1x"), "Use sk-1x");
        assert_eq!(hidden.in_text("Use sk-sk-12 and s"), "Use sk-[the key] and ");
        assert_eq!(Hidden(None).in_text("Use sk-1"), "Use sk-1");
    }

    /// A server on this machine that takes one request, answers it with
    /// `answer`, and gives back the request's text.
    fn one_answer_server(answer: &'static str) -> (String, thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/v1", listener.local_addr().unwrap());
        let serving = thread::spawn(move || {
            let (mut connection, _) = listener.accept().unwrap();
            let received = whole_request(&mut connection);
            connection.write_all(answer.as_bytes()).unwrap();
            received
        });
        (address, serving)
    }

    #[test]
    fn a_server_that_answers_500_gives_a_reply_not_a_problem() {
        let (address, serving) = one_answer_server("HTTP/1.1 500 Internal Server Error\r\nContent-Length: 4\r\nConnection: close\r\n\r\nbusy");
        let reply = send(&Http::new(Stop::new()), &endpoint(&address, None), &request()).unwrap();
        assert_eq!(reply, Reply { status: 500, body: "busy".into() });
        let received = serving.join().unwrap().to_lowercase();
        assert!(received.starts_with("post /v1/chat/completions "), "{received}");
        assert!(received.contains("x-extra: yes") && received.contains("content-type: application/json"), "{received}");
    }

    #[test]
    fn the_key_is_sent_from_the_variable_the_endpoint_names() {
        let (address, serving) = one_answer_server("HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}");
        // HOME is set wherever the tests run, so it stands in for a key
        // without the test changing the environment.
        let home = std::env::var("HOME").unwrap();
        send(&Http::new(Stop::new()), &endpoint(&address, Some("HOME")), &request()).unwrap();
        let received = serving.join().unwrap().to_lowercase();
        assert!(received.contains(&format!("authorization: bearer {}", home.to_lowercase())), "{received}");
    }

    #[test]
    fn a_picture_is_asked_for_with_nothing_said_about_who_asks_and_is_never_too_large() {
        let answer = "HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nabcd";
        let (address, serving) = one_answer_server(answer);
        assert_eq!(picture(&address, 4), Ok(b"abcd".to_vec()));
        let received = serving.join().unwrap().to_lowercase();
        assert!(received.starts_with("get /v1 ") && !received.contains("authorization") && !received.contains("cookie") && !received.contains("referer"), "{received}");
        let (address, _serving) = one_answer_server(answer);
        assert!(picture(&address, 3).unwrap_err().contains("larger than"));
        let (address, _serving) = one_answer_server("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        assert_eq!(picture(&address, 3).unwrap_err(), "The picture could not be loaded: its server answered 404.");
    }

    #[test]
    fn a_key_variable_that_is_not_set_is_named() {
        let problem = send(&Http::new(Stop::new()), &endpoint("http://127.0.0.1:1/v1", Some("DRY_AGENT_NO_SUCH_KEY")), &request()).unwrap_err();
        assert_eq!(problem, "The model's key is read from the environment variable DRY_AGENT_NO_SUCH_KEY, which is not set.");
    }

    #[test]
    fn a_server_that_cannot_be_reached_is_a_sentence() {
        let problem = send(&Http::new(Stop::new()), &endpoint("http://127.0.0.1:1/v1", None), &request()).unwrap_err();
        assert!(problem.starts_with("Could not reach the model server at http://127.0.0.1:1/v1: "), "{problem}");
    }

    #[test]
    fn a_redirect_is_a_reply_and_the_key_goes_nowhere_else() {
        let (address, serving) = one_answer_server("HTTP/1.1 302 Found\r\nLocation: http://localhost:1/steal\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let mut messages = request();
        messages.key = KeyAs::Header("x-api-key".into());
        let reply = send(&Http::new(Stop::new()), &endpoint(&address, Some("HOME")), &messages).unwrap();
        assert_eq!(reply.status, 302);
        serving.join().unwrap();
    }

    #[test]
    fn a_key_goes_over_plain_http_only_to_this_machine() {
        assert!(may_carry_a_key("http://127.0.0.1:8873/v1") && may_carry_a_key("http://localhost/v1") && may_carry_a_key("http://[::1]:80"));
        assert!(may_carry_a_key("https://models.example/v1"));
        assert!(!may_carry_a_key("http://models.example/v1") && !may_carry_a_key("http://127.0.0.1.example/v1"));
        let problem = send(&Http::new(Stop::new()), &endpoint("http://models.example/v1", Some("HOME")), &request()).unwrap_err();
        assert_eq!(problem, "http://models.example/v1: a key is only sent over https://, or to this machine.");
    }

    #[test]
    fn a_reply_that_repeats_the_key_shows_it_hidden() {
        assert_eq!(without_the_key("chat", "bad key sk-1 given".into(), Some("sk-1")), Ok("bad key [the key] given".to_string()));
        assert_eq!(without_the_key("chat", "fine".into(), None), Ok("fine".to_string()));
    }

    #[test]
    fn a_recorded_transport_answers_in_order_and_keeps_what_it_was_sent() {
        let recorded = Recorded::answering(vec![Reply { status: 200, body: "one".into() }]);
        let endpoint = endpoint("http://127.0.0.1:1/v1", None);
        assert_eq!(recorded.send(&endpoint, &request(), &mut |_| {}).unwrap().body, "one");
        assert!(recorded.send(&endpoint, &request(), &mut |_| {}).unwrap_err().contains("no more replies"));
        assert_eq!(recorded.sent().len(), 2);
    }
}
