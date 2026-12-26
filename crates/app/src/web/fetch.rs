//! The browser's transport: sends one request to the model server with the
//! page's own `fetch`, and gives back the reply as it came, as the desktop's
//! `dry_agent::transport::Http` does. It decides nothing: a reply of 500 is
//! still a reply, and the engine words what it means.
//!
//! ```text
//!   Request (from the instance) ──► fetch ──► the body, chunk by chunk ──► Reply { status, body }
//!                                     ▲             └──► grows(&Growing): the answer so far, for the person
//!   the job's AbortController ────────┘ cuts it off at any moment, and closes the connection
//! ```
//!
//! Where a key may go: nowhere, from a page. The desktop reads the key from
//! the environment variable the endpoint names, and sends it only over
//! https or to this machine (`may_carry_a_key` in `crates/agent/src/transport.rs`).
//! A page has no environment variables, so the first of those two checks
//! already refuses every endpoint with a key, and the second is never
//! reached. A redirect is never followed, as on the desktop.
//!
//! A page may call another address only when that server allows it: the
//! browser first asks the server (CORS), and refuses the call when the
//! answer does not allow this page. Then, as when the server is not running
//! at all, `fetch` gives only a bare network error, which cannot tell the
//! two apart; the sentence names both.

use dry_core::engine::wire::{Growing, Listener};
use dry_core::engine::{Endpoint, Request};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::js_sys::Uint8Array;
use wasm_bindgen_futures::JsFuture;

use super::said;
use web_sys::{AbortSignal, Headers, ReadableStreamDefaultReader, ReadableStreamReadResult, ReferrerPolicy, RequestCredentials, RequestInit, RequestRedirect, Response, ResponseType};

/// The most bytes of one reply that are taken, as on the desktop: far more
/// than any answer, so only a server that never ends its reply meets it.
const MOST_OF_A_REPLY: usize = 64 * 1024 * 1024;

/// Why a stopped call has no reply.
pub const STOPPED: &str = "The model call was stopped.";

/// What a model server sent back: its status, and the body as text.
#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub status: u16,
    pub body: String,
}

/// Send one request and wait for the whole reply, calling `grows` with the
/// answer so far as it comes. No time limit on the answer, by the owner's
/// rule: a model may think as long as it needs. `stop` ends it before: the
/// page's `fetch` then closes the connection, and the sentence is `STOPPED`.
// (`AbortSignal`: the browser's own stop flag, which `fetch` watches.)
pub async fn send(endpoint: &Endpoint, request: &Request, stop: &AbortSignal, grows: &mut dyn FnMut(&Growing)) -> Result<Reply, String> {
    let reply = exchange(endpoint, request, stop, grows).await;
    if stop.aborted() {
        return Err(STOPPED.to_string());
    }
    reply
}

/// The request and its reply; a stop is here only one more broken connection.
async fn exchange(endpoint: &Endpoint, request: &Request, stop: &AbortSignal, grows: &mut dyn FnMut(&Growing)) -> Result<Reply, String> {
    if let Some(variable) = &endpoint.key_from {
        return Err(format!(
            "The model's key is read from the environment variable {variable}, which a web page does not have: in a browser, ask a model that needs no key."
        ));
    }
    let window = web_sys::window().ok_or("This page has no window, so it cannot call the model server.")?;
    let headers = Headers::new().map_err(|problem| said("the request's headers could not be made", &problem))?;
    let mut all = vec![("content-type".to_string(), "application/json".to_string())];
    all.extend(request.headers.iter().cloned());
    for (name, value) in &all {
        headers.set(name, value).map_err(|problem| said(&format!("the header {name} could not be set"), &problem))?;
    }
    let init = RequestInit::new();
    init.set_method("POST");
    init.set_headers(&headers);
    init.set_body(&JsValue::from_str(&request.body.to_string()));
    init.set_redirect(RequestRedirect::Manual);
    init.set_signal(Some(stop));
    let address = format!("{}{}", endpoint.address, request.path);
    // (`JsFuture`: the page's promise, awaited as a Rust future.)
    let Ok(answer) = JsFuture::from(window.fetch_with_str_and_init(&address, &init)).await else {
        return Err(not_reached(&endpoint.address, &window.origin()));
    };
    // (`unchecked_into`: taken as a `Response` without a check; `fetch`
    // always resolves to one, so a check would only cost time.)
    let response: Response = answer.unchecked_into();
    if response.type_() == ResponseType::Opaqueredirect {
        return Err(format!("The model server at {} answered with a redirect, which is not followed.", endpoint.address));
    }
    let status = response.status();
    let body = read_body(&response, endpoint, grows).await?;
    // (`from_utf8_lossy`: a byte that is not text becomes a mark, instead of a failure.)
    Ok(Reply { status, body: String::from_utf8_lossy(&body).to_string() })
}

/// The body, read chunk by chunk as the server sends it.
async fn read_body(response: &Response, endpoint: &Endpoint, grows: &mut dyn FnMut(&Growing)) -> Result<Vec<u8>, String> {
    let mut listener = Listener::new(&endpoint.api)?;
    let from = format!("The model server at {}", endpoint.address);
    read_chunks(response, &from, Some(MOST_OF_A_REPLY), &mut |chunk| {
        if listener.feed(chunk) {
            grows(listener.growing());
        }
    })
    .await
}

/// A response's bytes, at most `most`, each chunk given to `heard` as it
/// comes. `from`: who sends them, as a sentence begins. With no `most` they
/// are only given to `heard`, for as long as they come: a stream.
pub async fn read_chunks(response: &Response, from: &str, most: Option<usize>, heard: &mut dyn FnMut(&[u8])) -> Result<Vec<u8>, String> {
    let mut body = Vec::new();
    // A reply with no body at all (a 204) has no stream.
    let Some(stream) = response.body() else { return Ok(body) };
    let reader: ReadableStreamDefaultReader = stream.get_reader().unchecked_into();
    loop {
        let read = match JsFuture::from(reader.read()).await {
            Ok(read) => read.unchecked_into::<ReadableStreamReadResult>(),
            // What came before the break is handed on: the engine sees that
            // the answer has no end, and says so.
            Err(_) if !body.is_empty() => return Ok(body),
            Err(problem) => return Err(said(&format!("{from} answered {}, but its reply could not be read", response.status()), &problem)),
        };
        if read.get_done().unwrap_or(false) {
            return Ok(body);
        }
        let chunk = Uint8Array::new(&read.get_value()).to_vec();
        let Some(most) = most else {
            heard(&chunk);
            continue;
        };
        body.extend_from_slice(&chunk);
        if body.len() > most {
            // (`cancel`: the page reads no more, and the connection is closed.)
            let _ = reader.cancel();
            return Err(format!("{from} sent more than {} MB without ending its reply, so the call was cut off.", most / 1024 / 1024));
        }
        heard(&chunk);
    }
}

/// The bytes of the picture at `address`, at most `most` of them, as the
/// desktop's `dry_agent::transport::picture` gives them: asked because the
/// person pressed, with no cookie and no word on which page asks. A page
/// may read a picture only when its server allows it (CORS), and many do
/// not; the browser does not say which it was, so the sentence says both.
pub async fn picture(address: &str, most: usize) -> Result<Vec<u8>, String> {
    let window = web_sys::window().ok_or("This page has no window, so it cannot load the picture.")?;
    let init = RequestInit::new();
    init.set_credentials(RequestCredentials::Omit);
    init.set_referrer_policy(ReferrerPolicy::NoReferrer);
    let Ok(answer) = JsFuture::from(window.fetch_with_str_and_init(address, &init)).await else {
        return Err("The picture could not be loaded in this browser: its server cannot be reached, or does not let other pages read its pictures. The app on a computer can still load it.".to_string());
    };
    let response: Response = answer.unchecked_into();
    if !response.ok() {
        return Err(format!("The picture could not be loaded: its server answered {}.", response.status()));
    }
    read_chunks(&response, "The picture's server", Some(most), &mut |_| {}).await
}

/// The sentence for a request that never got an answer the page may read.
pub fn not_reached(address: &str, origin: &str) -> String {
    format!(
        "Could not reach the model server at {address} from this page. Either it is not running, or it does not allow requests from a web page. Start it, or let it answer pages from {origin} (its CORS setting), then press Try again."
    )
}

// Tests in a real browser (headless Chrome, `cargo test-browser`).
#[cfg(test)]
mod tests {
    use super::*;
    use dry_core::engine::KeyAs;
    use serde_json::json;
    use wasm_bindgen_test::wasm_bindgen_test;
    use wasm_bindgen_futures::js_sys::Function;
    use web_sys::AbortController;

    /// Send with nobody watching the answer grow, and nobody stopping it.
    async fn send_alone(endpoint: &Endpoint, request: &Request) -> Result<Reply, String> {
        send(endpoint, request, &AbortController::new().unwrap().signal(), &mut |_| {}).await
    }

    /// A `Response` whose body comes in these chunks, then breaks off when
    /// `breaks`, as the page's `fetch` would give it.
    fn response(chunks: &[&str], breaks: bool) -> Response {
        let end = if breaks { "c.error(new Error('lost'))" } else { "c.close()" };
        let code = format!(
            "const chunks = {}; let at = 0;
             return new Response(new ReadableStream({{ pull(c) {{
                 if (at < chunks.length) c.enqueue(new TextEncoder().encode(chunks[at++])); else {end};
             }} }}));",
            serde_json::to_string(chunks).unwrap()
        );
        Function::new_no_args(&code).call0(&JsValue::NULL).unwrap().unchecked_into()
    }

    /// One event of the chat API that adds `words` to the answer.
    fn event(words: &str) -> String {
        format!("data: {}\n\n", json!({ "choices": [{ "index": 0, "delta": { "content": words } }] }))
    }

    #[wasm_bindgen_test]
    async fn the_words_are_seen_as_the_body_comes() {
        let chunks = [event("Hello"), event(" there")];
        let mut watched = Vec::new();
        let came = response(&[&chunks[0], &chunks[1]], false);
        let body = read_body(&came, &endpoint("http://127.0.0.1:1/v1", ""), &mut |growing| watched.push(growing.words.clone())).await.unwrap();
        assert_eq!(watched, ["Hello", "Hello there"]);
        assert_eq!(String::from_utf8(body).unwrap(), chunks.concat());
    }

    #[wasm_bindgen_test]
    async fn a_body_that_breaks_off_gives_what_came_before() {
        let begun = event("Half an ans");
        let body = read_body(&response(&[&begun], true), &endpoint("http://127.0.0.1:1/v1", ""), &mut |_| {}).await.unwrap();
        assert_eq!(String::from_utf8(body).unwrap(), begun);
        assert!(read_body(&response(&[], true), &endpoint("http://127.0.0.1:1/v1", ""), &mut |_| {}).await.is_err());
    }

    #[wasm_bindgen_test]
    async fn a_stopped_call_says_it_was_stopped() {
        let stop = AbortController::new().unwrap();
        stop.abort();
        let problem = send(&endpoint("http://127.0.0.1:1/v1", ""), &request(), &stop.signal(), &mut |_| {}).await;
        assert_eq!(problem, Err(STOPPED.to_string()));
    }

    fn endpoint(address: &str, key: &str) -> Endpoint {
        Endpoint::read("test", &format!("A test server.\n\n## endpoint\n- api: chat\n- address: {address}\n- model: small\n{key}")).unwrap()
    }

    fn request() -> Request {
        Request { path: "/chat/completions".into(), headers: Vec::new(), key: KeyAs::Bearer, body: json!({}) }
    }

    #[wasm_bindgen_test]
    async fn a_server_that_is_not_there_is_one_sentence_with_both_causes() {
        let problem = send_alone(&endpoint("http://127.0.0.1:1/v1", ""), &request()).await.unwrap_err();
        assert!(problem.starts_with("Could not reach the model server at http://127.0.0.1:1/v1 from this page. Either it is not running,"), "{problem}");
        assert!(problem.contains("does not allow requests from a web page"), "{problem}");
    }

    #[wasm_bindgen_test]
    async fn an_endpoint_with_a_key_is_refused_before_anything_is_sent() {
        let problem = send_alone(&endpoint("https://models.example/v1", "- key: MY_KEY\n"), &request()).await.unwrap_err();
        assert!(problem.starts_with("The model's key is read from the environment variable MY_KEY, which a web page does not have"), "{problem}");
    }
}
