//! inference/page.rs: one request from a browser page, with the page's own fetch.
//!
//! A browser gives one bare error for a server that is not there, one that is closed to pages, and
//! one the person has not allowed the page to reach. After it, two more things are asked:
//!
//! ```text
//! fetch ──► an error ──► may this page reach the local network?   the browser's own permission
//!                    └─► is anything there at all?                a request with no key and nothing
//!                                                                 to read (`no-cors`)
//!                            both ──► trouble.rs says which it was
//! ```
//!
//! A redirect is never followed (`redirect: manual`), and no cookie and no word on which page asks go
//! along.

use js_sys::{Function, Object, Promise, Reflect, Uint8Array};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{AbortController, Headers, ReadableStreamDefaultReader, ReferrerPolicy, RequestCredentials, RequestInit, RequestMode, RequestRedirect, Response, ResponseType, Window};

use super::address::is_here;
use super::trouble::{Seen, Trouble, not_reached};
use super::{Exchange, Reply};

/// What browsers call the permission to reach this computer, newest name first.
const PERMISSIONS: [&str; 2] = ["loopback-network", "local-network-access"];

/// Ends its fetch when it goes, so when the one who waits is let go of. One that has ended stays so.
struct Ends(AbortController);

impl Drop for Ends {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub(super) async fn exchange(mut asked: Exchange) -> Result<Reply, Trouble> {
    let window = web_sys::window().ok_or_else(|| Trouble::NothingAnswers { address: asked.address.clone(), why: "this page has no window".into() })?;
    let failed = |problem: JsValue| Trouble::NothingAnswers { address: asked.address.clone(), why: asked.key.hidden_in(&words_of(&problem)) };
    let ends = Ends(AbortController::new().map_err(failed)?);
    let init = plain();
    init.set_redirect(RequestRedirect::Manual);
    init.set_signal(Some(&ends.0.signal()));
    let headers = Headers::new().map_err(failed)?;
    for (name, value) in &asked.headers {
        headers.set(name, value).map_err(failed)?;
    }
    if let Some(body) = &asked.body {
        init.set_method("POST");
        init.set_body(&JsValue::from_str(&body.to_string()));
        headers.set("content-type", "application/json").map_err(failed)?;
    }
    init.set_headers(&headers);
    let url = format!("{}{}", asked.address, asked.path);
    let Ok(answer) = JsFuture::from(window.fetch_with_str_and_init(&url, &init)).await else {
        return Err(not_reached(&asked.address, seen(&window, &asked.address).await));
    };
    let response: Response = answer.unchecked_into();
    if response.type_() == ResponseType::Opaqueredirect {
        return Err(Trouble::Redirected(asked.address.clone()));
    }
    if let (Some(comes), Some(body)) = (asked.comes.as_mut(), response.body()) {
        let from: ReadableStreamDefaultReader = body.get_reader().unchecked_into();
        let mut whole = Vec::new();
        loop {
            let piece = JsFuture::from(from.read()).await.map_err(failed)?;
            if Reflect::get(&piece, &"done".into()).map_err(failed)?.is_truthy() {
                break;
            }
            let bytes = Uint8Array::new(&Reflect::get(&piece, &"value".into()).map_err(failed)?).to_vec();
            comes(&bytes);
            whole.extend(bytes);
        }
        return Ok(Reply { status: response.status(), body: String::from_utf8_lossy(&whole).into_owned() });
    }
    let text = JsFuture::from(response.text().map_err(failed)?).await.map_err(failed)?;
    Ok(Reply { status: response.status(), body: text.as_string().unwrap_or_default() })
}

/// A request that carries nothing of the page's.
fn plain() -> RequestInit {
    let init = RequestInit::new();
    init.set_credentials(RequestCredentials::Omit);
    init.set_referrer_policy(ReferrerPolicy::NoReferrer);
    init
}

async fn seen(window: &Window, address: &str) -> Seen {
    // A page that comes from this computer itself needs no permission to reach it.
    let needs_it = address.starts_with("http://") && !is_here(&window.origin());
    let permission = if needs_it { permission(window).await } else { None };
    // Not allowed, the second request would only put the browser's question up again.
    let is_allowed = !matches!(permission.as_deref(), Some("denied" | "prompt"));
    Seen { origin: window.origin(), is_webkit: is_webkit(), is_there: is_allowed && is_there(window, address).await, permission }
}

/// Whether anything answers at all: asked with no key, and its answer cannot be read, so the server
/// need not allow this page.
async fn is_there(window: &Window, address: &str) -> bool {
    let init = plain();
    init.set_mode(RequestMode::NoCors);
    JsFuture::from(window.fetch_with_str_and_init(&format!("{address}/models"), &init)).await.is_ok()
}

/// Whether the browser will ask the person, once this page reaches for their computer: it did not yet, and the page
/// is not from there.
pub async fn will_ask() -> bool {
    let Some(window) = web_sys::window().filter(|window| !is_here(&window.origin())) else { return false };
    permission(&window).await.as_deref() == Some("prompt")
}

/// granted, denied or prompt; none in a browser that has no such permission.
async fn permission(window: &Window) -> Option<String> {
    let permissions = Reflect::get(&window.navigator(), &"permissions".into()).ok()?;
    let query: Function = Reflect::get(&permissions, &"query".into()).ok()?.dyn_into().ok()?;
    for name in PERMISSIONS {
        let wanted = Object::new();
        Reflect::set(&wanted, &"name".into(), &name.into()).ok()?;
        // A name the browser does not know is an error, at once or later: then the next one.
        let Ok(asked) = query.call1(&permissions, &wanted) else { continue };
        let Ok(status) = JsFuture::from(asked.unchecked_into::<Promise>()).await else { continue };
        return Reflect::get(&status, &"state".into()).ok()?.as_string();
    }
    None
}

/// Safari, and every browser on an iPhone or an iPad: they are all WebKit there.
pub fn is_webkit() -> bool {
    let agent = web_sys::window().and_then(|window| window.navigator().user_agent().ok()).unwrap_or_default();
    let is_phone = ["iPhone", "iPad", "iPod"].iter().any(|name| agent.contains(name));
    let is_other = ["Chrome/", "Chromium/", "Android", "Firefox/"].iter().any(|name| agent.contains(name));
    is_phone || (agent.contains("Safari/") && !is_other)
}

/// The page's own address, as a server's CORS setting names it: `https://name.example`.
pub fn origin() -> String {
    web_sys::window().map(|window| window.origin()).unwrap_or_default()
}

fn words_of(problem: &JsValue) -> String {
    problem.dyn_ref::<js_sys::Error>().map(|error| String::from(error.message())).or_else(|| problem.as_string()).unwrap_or_else(|| "the browser gave no reason".into())
}
