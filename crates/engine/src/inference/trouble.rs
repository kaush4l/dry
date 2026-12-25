//! inference/trouble.rs: why a model's server gave no answer, one kind for each thing a person can do
//! about it. The page has its own words for them, in its language; `Display` is the plain sentence
//! for everywhere else.

use std::fmt;

use serde_json::Value;

use super::address::is_here;
use super::key::Key;

/// The most letters of a server's own words that are shown.
const MOST_WORDS: usize = 400;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// It has no http:// or https:// before it, no host, or a port that is not a number.
    NotAnAddress(String),
    /// A key was given for plain http to another computer: nothing was sent.
    KeyNeedsHttps(String),
    /// Nothing answers there. `why`: what the system said, when it says anything.
    NothingAnswers { address: String, why: String },
    /// The browser has not been allowed to let this page reach this computer or its network.
    NotAllowed(String),
    /// This browser lets no https page reach a model on this computer: Safari.
    NeverFromHere(String),
    /// Plain http to another computer, from an https page: most browsers block it.
    PlainFromHttps(String),
    /// It is there, and does not say that pages from `origin` may read its answers (CORS).
    ClosedToPages { address: String, origin: String },
    /// It answered with a redirect, which is not followed: a key would go along.
    Redirected(String),
    /// 401 or 403: the key is wrong, missing, or not allowed this.
    KeyRefused { address: String, status: u16, words: String },
    /// Any other refusal, with the server's own words.
    Refused { address: String, status: u16, words: String },
    /// The prompt was longer than the model holds; how much that is, where it was named.
    TooLong { address: String, holds: Option<usize> },
    /// It answered with something that is not an answer of this kind of API.
    NotAnAnswer { address: String, why: String },
    /// It has a list of models, with none on it.
    NoModels(String),
}

impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let said = |words: &str| if words.is_empty() { String::new() } else { format!(" It said: {words}") };
        match self {
            Trouble::NotAnAddress(address) => write!(f, "{address:?} is not the address of a server: one begins with https:// or http://."),
            Trouble::KeyNeedsHttps(address) => write!(f, "Nothing was sent: {address} is plain http to another computer, and a key goes only over https or to this computer."),
            Trouble::NothingAnswers { address, why } if why.is_empty() => write!(f, "Nothing answers at {address}."),
            Trouble::NothingAnswers { address, why } => write!(f, "Nothing answers at {address}: {why}."),
            Trouble::NotAllowed(address) => write!(f, "The browser has not allowed this page to reach {address}."),
            Trouble::NeverFromHere(address) => write!(f, "This browser lets no web page reach {address}, a model on this computer."),
            Trouble::PlainFromHttps(address) => write!(f, "The browser did not let this page reach {address}: it is plain http, and this page is https."),
            Trouble::ClosedToPages { address, origin } => write!(f, "{address} does not let pages from {origin} read its answers (CORS)."),
            Trouble::Redirected(address) => write!(f, "{address} answered with a redirect, which is not followed. Name the address it leads to."),
            Trouble::KeyRefused { address, status, words } => write!(f, "{address} refused the key ({status}).{}", said(words)),
            Trouble::Refused { address, status, words } => write!(f, "{address} answered {status}.{}", said(words)),
            Trouble::TooLong { address, holds: Some(holds) } => write!(f, "That was too long for the model at {address}: it holds {holds} tokens, which is kept to from now on. Send it again."),
            Trouble::TooLong { address, holds: None } => write!(f, "That was too long for the model at {address}, which does not say how much it holds. The length filled in for it is too high: set a lower one on the Models page."),
            Trouble::NotAnAnswer { address, why } => write!(f, "{address} answered, but not as this kind of API does: {why}."),
            Trouble::NoModels(address) => write!(f, "{address} answered, and lists no model."),
        }
    }
}

/// A refusal, from its status and body.
pub fn refused(address: &str, status: u16, body: &str, key: &Key) -> Trouble {
    let (address, words) = (address.to_string(), servers_words(body, key));
    match status {
        300..=399 => Trouble::Redirected(address),
        401 | 403 => Trouble::KeyRefused { address, status, words },
        _ => Trouble::Refused { address, status, words },
    }
}

/// What the server itself says is wrong: the message in its JSON, or the text it sent, with the key
/// taken out. Nothing of a page of HTML.
fn servers_words(body: &str, key: &Key) -> String {
    let told = serde_json::from_str::<Value>(body).ok().and_then(|body| {
        let places = [&body["error"]["message"], &body["error"], &body["message"], &body["detail"]];
        places.into_iter().find_map(|place| place.as_str().map(str::to_string))
    });
    let words = told.unwrap_or_else(|| if body.trim_start().starts_with('<') { String::new() } else { body.to_string() });
    // The key first: cut short, a part of it would no longer be found.
    short(&key.hidden_in(&words))
}

/// Somebody's own words on one line, and no more of them than a person reads.
pub(super) fn short(words: &str) -> String {
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.chars().count() <= MOST_WORDS { words } else { format!("{}…", words.chars().take(MOST_WORDS).collect::<String>()) }
}

/// What a browser page knows after a request that got no answer: the browser gives one error for all
/// the causes, so each is told by something else.
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    pub origin: String,
    /// Safari, and every browser on an iPhone or an iPad.
    pub is_webkit: bool,
    /// What the browser says of this page and the local network: granted, denied, prompt; none when
    /// it knows no such permission, or none is needed.
    pub permission: Option<String>,
    /// Asked again with nothing to read, which needs no CORS, something answered.
    pub is_there: bool,
}

#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
pub fn not_reached(address: &str, seen: Seen) -> Trouble {
    let is_plain = address.starts_with("http://");
    let from_https = seen.origin.starts_with("https://");
    let to = address.to_string();
    if seen.is_there {
        return Trouble::ClosedToPages { address: to, origin: seen.origin };
    }
    if from_https && is_plain && is_here(address) && seen.is_webkit {
        return Trouble::NeverFromHere(to);
    }
    if is_plain && matches!(seen.permission.as_deref(), Some("denied" | "prompt")) {
        return Trouble::NotAllowed(to);
    }
    if from_https && is_plain && !is_here(address) {
        return Trouble::PlainFromHttps(to);
    }
    Trouble::NothingAnswers { address: to, why: String::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(origin: &str, permission: Option<&str>) -> Seen {
        Seen { origin: origin.into(), is_webkit: false, permission: permission.map(str::to_string), is_there: false }
    }

    #[test]
    fn a_browsers_one_error_is_told_apart() {
        let (page, here, there) = ("https://pages.example", "http://127.0.0.1:1234/v1", "http://192.168.1.4:1234/v1");
        assert_eq!(not_reached(here, seen(page, Some("denied"))), Trouble::NotAllowed(here.into()));
        assert_eq!(not_reached(here, seen(page, Some("prompt"))), Trouble::NotAllowed(here.into()));
        assert_eq!(not_reached(here, seen(page, Some("granted"))), Trouble::NothingAnswers { address: here.into(), why: String::new() });
        assert_eq!(not_reached(here, Seen { is_there: true, ..seen(page, Some("granted")) }), Trouble::ClosedToPages { address: here.into(), origin: page.into() });
        assert_eq!(not_reached(here, Seen { is_webkit: true, ..seen(page, None) }), Trouble::NeverFromHere(here.into()));
        assert_eq!(not_reached(there, seen(page, None)), Trouble::PlainFromHttps(there.into()));
        assert_eq!(not_reached("https://models.example/v1", seen(page, Some("prompt"))), Trouble::NothingAnswers { address: "https://models.example/v1".into(), why: String::new() });
    }

    #[test]
    fn the_servers_own_words_are_shown_without_the_key() {
        let key = Key::of("dummy-key-1").unwrap();
        let told = refused("https://m.example/v1", 401, r#"{"error": {"message": "Incorrect API key provided: dummy-key-1", "type": "auth"}}"#, &key);
        assert_eq!(told.to_string(), "https://m.example/v1 refused the key (401). It said: Incorrect API key provided: [the key]");
        assert_eq!(refused("a", 404, r#"{"error": "no such model"}"#, &key).to_string(), "a answered 404. It said: no such model");
        assert_eq!(refused("a", 502, "<html><body>Bad gateway</body></html>", &key).to_string(), "a answered 502.");
        assert_eq!(refused("a", 307, "", &key), Trouble::Redirected("a".into()));
        // Cut at 400 letters, with the key across the cut: no part of it is left.
        let long = format!("{}dummy-key-1", "x".repeat(MOST_WORDS - 4));
        assert!(!refused("a", 500, &long, &key).to_string().contains("dummy"));
    }
}
