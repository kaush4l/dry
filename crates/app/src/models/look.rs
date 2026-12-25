//! look.rs: which models there are to add: on this computer, or at an address the person typed; and why there is
//! none, in words. Nothing is asked of a network before the person presses.

use chat::{Listed, Settings};
use dry_core::ui::{Language, Word, word};
use engine::inference::Makes;
use engine::inference::address::is_here;
use engine::inference::key::Key;
use engine::inference::length;
use engine::inference::local::{Api, tidy};
use engine::inference::trouble::Trouble;

use super::file::Offer;

/// The ports a model's server on this computer is looked for at: those such servers open at by themselves, and
/// the one this app's own examples name. One at another port is typed in.
const HERE: [u16; 5] = [1234, 8000, 8080, 8873, 11434];

/// The addresses looked at on this computer.
pub fn here() -> Vec<String> {
    HERE.map(|port| format!("http://127.0.0.1:{port}/v1")).to_vec()
}

/// Whether the device this runs on can be one that serves a model: a phone is not.
#[cfg(not(target_family = "wasm"))]
pub fn can_look_here() -> bool {
    cfg!(not(target_os = "ios"))
}

/// The same of a browser's page: some let none reach the computer they run on.
#[cfg(target_family = "wasm")]
pub fn can_look_here() -> bool {
    use engine::inference::page::{is_webkit, origin};
    !(is_webkit() && origin().starts_with("https://"))
}

/// What a server at an address answered, when it was asked for its models.
pub type Answered = (String, Result<Vec<Listed>, Trouble>);

/// Why a look on this computer found no model: one sentence, of all that was met the first that can be mended.
#[derive(Clone, Debug, PartialEq)]
pub enum Away {
    /// This one answers, and does not let its model be used as it is.
    Server(Trouble),
    /// The browser let no try through: no port is to blame.
    AllForbidden,
    /// A browser that never does.
    Never,
    NoneHere,
}

/// The models of every server that answered; with none, what kept one away.
pub fn looked_here(answered: Vec<Answered>) -> Result<Vec<Offer>, Away> {
    let all = answered.len();
    let (mut offers, mut troubles) = (Vec::new(), Vec::new());
    for (base, listed) in answered {
        match listed {
            Ok(models) => offers.extend(models.into_iter().map(|model| Offer { base: base.clone(), api: Api::Chat, has_key: false, model })),
            Err(trouble) => troubles.push(trouble),
        }
    }
    if !offers.is_empty() {
        offers.sort_by(|a, b| a.model.name.cmp(&b.model.name));
        return Ok(offers);
    }
    // (Another program at such a port answers too, in its own way: that says nothing of a model.)
    let order: [fn(&Trouble) -> bool; 3] = [|one| matches!(one, Trouble::KeyRefused { .. }), |one| matches!(one, Trouble::ClosedToPages { .. }), |one| matches!(one, Trouble::NoModels(_))];
    if let Some(trouble) = order.iter().find_map(|is| troubles.iter().find(|one| is(one))) {
        return Err(Away::Server(trouble.clone()));
    }
    if troubles.iter().any(|one| matches!(one, Trouble::NeverFromHere(_))) {
        return Err(Away::Never);
    }
    let forbidden = troubles.iter().filter(|one| matches!(one, Trouble::NotAllowed(_))).count();
    Err(if all > 0 && forbidden == all { Away::AllForbidden } else { Away::NoneHere })
}

/// An address as it is meant where its first part was left out: `127.0.0.1:1234` is this computer, by http; any
/// other is asked by https.
pub fn whole(address: &str) -> String {
    let typed = address.trim();
    if typed.is_empty() || typed.contains("://") {
        return typed.to_string();
    }
    let plain = format!("http://{typed}");
    if is_here(&plain) { plain } else { format!("https://{typed}") }
}

/// Where the server typed may answer: as it was typed, and with `/v1` where that was left out.
fn bases_of(address: &str) -> Vec<String> {
    let base = tidy(&whole(address));
    let versioned = (!base.ends_with("/v1")).then(|| format!("{base}/v1"));
    std::iter::once(base).chain(versioned).collect()
}

/// Ask the server at `address` one short thing of the model with this name, which no list of its has: how it is to
/// be asked, and how much it holds where the server says so. What does not answer is said as it was met.
pub async fn named(address: String, model: String, api: Option<Api>, key: Key) -> Result<Offer, String> {
    let mut problems = Vec::new();
    for api in Api::ALL.into_iter().filter(|one| api.is_none_or(|api| api == *one)) {
        for base in bases_of(&address) {
            let settings = Settings { api: api.name().into(), base: base.clone(), model: model.clone(), needs_key: key.is_set(), key: key.clone(), max_tokens: 1_024, ..Settings::default() };
            let asked = chat::inference(&settings);
            match asked.ask("Say yes.", None).await {
                Ok(_) => {
                    asked.count("yes").await;
                    let holds = length::heard(&base, &model);
                    return Ok(Offer { base, api, has_key: key.is_set(), model: Listed { name: model, makes: Makes::default(), holds } });
                }
                Err(problem) => problems.push(problem.to_string()),
            }
        }
    }
    // The last is of the whole address, as the kind most servers are of is asked.
    let last = if tidy(&address).ends_with("/v1") { 0 } else { 1 };
    Err(problems.swap_remove(last.min(problems.len() - 1)))
}

/// Ask the server at `address` for its models: as each kind of server is asked, unless the person named one, and
/// with `/v1` too where it was left out. The key goes to that address alone.
pub async fn at(address: String, api: Option<Api>, key: Key) -> Result<Vec<Offer>, Trouble> {
    let bases = bases_of(&address);
    let mut troubles = Vec::new();
    for api in Api::ALL.into_iter().filter(|one| api.is_none_or(|api| api == *one)) {
        for base in &bases {
            let asked = Settings { api: api.name().into(), base: base.clone(), needs_key: key.is_set(), key: key.clone(), ..Settings::default() };
            match chat::models(&asked).await {
                Ok(models) => return Ok(models.into_iter().map(|model| Offer { base: base.clone(), api, has_key: key.is_set(), model }).collect()),
                // Nothing there is nothing there, however it is asked.
                Err(trouble @ (Trouble::NotAnAddress(_) | Trouble::KeyNeedsHttps(_) | Trouble::NothingAnswers { .. } | Trouble::NotAllowed(_) | Trouble::NeverFromHere(_) | Trouble::PlainFromHttps(_))) => return Err(trouble),
                Err(trouble) => troubles.push(trouble),
            }
        }
    }
    let is_of_the_key = |one: &Trouble| matches!(one, Trouble::KeyRefused { .. });
    let first = troubles.iter().position(is_of_the_key).unwrap_or(0);
    Err(troubles.swap_remove(first))
}

/// Whether an answer says that the server is there and only has no list: then the model's name can be typed.
pub fn has_no_list(trouble: &Trouble) -> bool {
    matches!(trouble, Trouble::Refused { status: 404 | 405 | 501, .. } | Trouble::NotAnAnswer { .. })
}

pub fn why_none(away: &Away, say: &Language) -> Vec<String> {
    let one = |word: Word| vec![say.say(word).to_string()];
    match away {
        Away::Server(trouble) => explained(trouble, false, say),
        Away::AllForbidden => one(word::CONNECT_ALL_FORBIDDEN),
        Away::Never => one(word::CONNECT_NEVER_FROM_HERE),
        Away::NoneHere => one(word::CONNECT_NONE_HERE),
    }
}

/// What is wrong and what to do about it, and the server's own words when it said any.
pub fn explained(trouble: &Trouble, had_key: bool, say: &Language) -> Vec<String> {
    let about = |word: Word, address: &str| say.fill(word, &[("server", address)]);
    let first = match trouble {
        Trouble::NotAnAddress(_) => say.say(word::CONNECT_NOT_AN_ADDRESS).to_string(),
        Trouble::KeyNeedsHttps(address) => about(word::CONNECT_KEY_NEEDS_HTTPS, address),
        Trouble::NothingAnswers { address, .. } if is_here(address) => about(word::CONNECT_NOTHING_HERE, address),
        Trouble::NothingAnswers { address, .. } => about(word::CONNECT_NOTHING_THERE, address),
        Trouble::NotAllowed(address) => about(word::CONNECT_NOT_ALLOWED, address),
        Trouble::NeverFromHere(_) => say.say(word::CONNECT_NEVER_FROM_HERE).to_string(),
        Trouble::PlainFromHttps(address) => about(word::CONNECT_PLAIN_FROM_HTTPS, address),
        Trouble::ClosedToPages { address, origin } => say.fill(word::CONNECT_CLOSED_TO_PAGES, &[("server", address), ("site", origin)]),
        Trouble::Redirected(address) => about(word::CONNECT_REDIRECTED, address),
        Trouble::KeyRefused { address, .. } if !had_key => about(word::CONNECT_KEY_WANTED, address),
        Trouble::KeyRefused { address, .. } => about(word::CONNECT_KEY_REFUSED, address),
        Trouble::Refused { address, status: 404, .. } => about(word::CONNECT_NOT_FOUND, address),
        Trouble::Refused { address, status, .. } => say.fill(word::CONNECT_REFUSED, &[("server", address), ("status", &status.to_string())]),
        Trouble::TooLong { address, .. } => about(word::CONNECT_TOO_LONG, address),
        Trouble::NotAnAnswer { address, .. } => about(word::CONNECT_NOT_AN_ANSWER, address),
        Trouble::NoModels(address) => about(word::CONNECT_NO_MODELS, address),
    };
    let words = match trouble {
        Trouble::KeyRefused { words, .. } | Trouble::Refused { words, .. } | Trouble::NothingAnswers { why: words, .. } => words.as_str(),
        _ => "",
    };
    let said = (!words.is_empty()).then(|| say.fill(word::CONNECT_SAID, &[("words", words)]));
    std::iter::once(first).chain(said).collect()
}

#[cfg(all(test, not(target_family = "wasm")))]
pub mod tests {
    use dry_core::ui::LANGUAGES;

    use super::*;

    /// A server on this computer that answers by what it is asked: the request in small letters.
    pub fn serves(answer: impl Fn(&str) -> (&'static str, &'static str) + Send + 'static) -> String {
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/v1", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                // To its end: a request closed with a part unread is cut off, and its answer with it.
                let (mut asked, mut part) = (String::new(), [0; 4096]);
                while !is_whole(&asked) {
                    match stream.read(&mut part) {
                        Ok(read @ 1..) => asked.push_str(&String::from_utf8_lossy(&part[..read]).to_lowercase()),
                        _ => break,
                    }
                }
                let (status, body) = answer(&asked);
                let _ = write!(stream, "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
            }
        });
        base
    }

    fn is_whole(asked: &str) -> bool {
        let Some((head, body)) = asked.split_once("\r\n\r\n") else { return false };
        let length = head.lines().find_map(|line| line.strip_prefix("content-length:")?.trim().parse().ok()).unwrap_or(0);
        body.len() >= length
    }

    fn listed(names: &[&str]) -> Result<Vec<Listed>, Trouble> {
        Ok(names.iter().map(|name| Listed { name: name.to_string(), makes: Default::default(), holds: None }).collect())
    }

    fn port(port: u16) -> String {
        format!("http://127.0.0.1:{port}/v1")
    }

    #[test]
    fn a_browser_that_forbids_the_whole_network_blames_no_port() {
        let forbidden = |at| (port(at), Err(Trouble::NotAllowed(port(at))));
        let nothing = |at| (port(at), Err(Trouble::NothingAnswers { address: port(at), why: String::new() }));
        let away = looked_here(HERE.map(forbidden).to_vec()).unwrap_err();
        assert_eq!(away, Away::AllForbidden);
        for language in LANGUAGES {
            let words = why_none(&away, language);
            assert_eq!(words.len(), 1);
            assert!(!words[0].contains(|letter: char| letter.is_ascii_digit() || letter == ':'), "{words:?}");
        }
        // One forbidden and one not running is not that.
        assert_eq!(looked_here(vec![forbidden(1), nothing(2)]).unwrap_err(), Away::NoneHere);
    }

    #[test]
    fn of_all_that_was_met_the_first_that_can_be_mended_is_said() {
        let at = |trouble: Trouble| (port(1), Err(trouble));
        let in_order = [
            Trouble::KeyRefused { address: port(1), status: 401, words: String::new() },
            Trouble::ClosedToPages { address: port(1), origin: "https://pages.example".into() },
            Trouble::NoModels(port(1)),
        ];
        for two in in_order.windows(2) {
            assert_eq!(looked_here(vec![at(two[1].clone()), at(two[0].clone())]).unwrap_err(), Away::Server(two[0].clone()));
        }
        let never = at(Trouble::NeverFromHere(port(1)));
        assert_eq!(looked_here(vec![never.clone(), at(in_order[2].clone())]).unwrap_err(), Away::Server(in_order[2].clone()));
        assert_eq!(looked_here(vec![never]).unwrap_err(), Away::Never);
        let a_page = at(Trouble::NotAnAnswer { address: port(1), why: String::new() });
        assert_eq!(looked_here(vec![a_page.clone()]).unwrap_err(), Away::NoneHere, "another program there is no model's server");
        let offers = looked_here(vec![a_page, at(in_order[0].clone()), (port(3), listed(&["m"]))]).unwrap();
        assert_eq!((offers.len(), offers[0].base.as_str()), (1, port(3).as_str()));
    }

    #[test]
    fn an_address_of_either_kind_is_told_apart_with_and_without_its_version() {
        let open = |_: &str| ("200 OK", r#"{"data":[{"id":"small","max_model_len":4096}]}"#);
        let of_messages = |head: &str| if head.contains("x-api-key: dummy-key-1") { ("200 OK", r#"{"data":[{"id":"large","max_input_tokens":200000}]}"#) } else { ("401 Unauthorized", r#"{"error":{"message":"x-api-key is required"}}"#) };
        let under_v1 = |head: &str| if head.starts_with("get /v1/models") { ("200 OK", r#"{"data":[{"id":"small"}]}"#) } else { ("404 Not Found", "") };
        let key = || Key::of("dummy-key-1").unwrap();
        let ask = |base: String, key: Key| pollster::block_on(at(base, None, key)).map(|offers| (offers[0].api, offers[0].base.clone(), offers[0].model.holds));
        let base = serves(open);
        assert_eq!(ask(base.clone(), Key::default()), Ok((Api::Chat, base, Some(4_096))));
        let base = serves(of_messages);
        assert_eq!(ask(base.clone(), key()), Ok((Api::Messages, base.clone(), Some(200_000))));
        assert!(matches!(ask(base, Key::default()), Err(Trouble::KeyRefused { .. })), "that a key is wanted is said, not the last thing tried");
        let base = serves(under_v1);
        assert_eq!(ask(base.trim_end_matches("/v1").to_string(), key()), Ok((Api::Chat, base.clone(), None)));
        let bare = base.trim_end_matches("/v1").trim_start_matches("http://").to_string();
        assert_eq!(ask(bare, Key::default()), Ok((Api::Chat, base, None)));
        let nameless = serves(|_| ("404 Not Found", "{}"));
        assert!(has_no_list(&ask(nameless, Key::default()).unwrap_err()));
    }

    #[test]
    fn an_address_typed_with_its_first_part_left_out_is_this_computers_by_http_and_any_others_by_https() {
        for (typed, meant) in [("127.0.0.1:18101", "http://127.0.0.1:18101"), (" localhost:1/v1", "http://localhost:1/v1"), ("models.example.com", "https://models.example.com"), ("http://models.example", "http://models.example"), ("", "")] {
            assert_eq!(whole(typed), meant);
        }
    }

    #[test]
    fn a_model_no_list_has_is_asked_by_its_name_and_said_not_to_answer_where_it_does_not() {
        let answers = |head: &str| match head {
            _ if head.contains("hidden-1") && head.starts_with("post /v1/chat/completions") => ("200 OK", r#"{"choices":[{"message":{"content":"yes"}}]}"#),
            _ if head.starts_with("post /v1/tokenize") => ("200 OK", r#"{"count":1,"max_model_len":65536}"#),
            _ if head.starts_with("post /v1/") => ("404 Not Found", r#"{"error":{"message":"no such model"}}"#),
            _ => ("404 Not Found", r#"{"error":{"message":"no such page"}}"#),
        };
        let base = serves(answers);
        let short = base.trim_end_matches("/v1").to_string();
        for typed in [base.clone(), short.clone()] {
            let offer = pollster::block_on(named(typed, "hidden-1".into(), None, Key::default())).unwrap();
            assert_eq!((offer.api, offer.base.as_str(), offer.model.holds), (Api::Chat, base.as_str(), Some(65_536)));
        }
        for typed in [base, short] {
            let problem = pollster::block_on(named(typed, "no-such".into(), None, Key::default())).unwrap_err();
            assert!(problem.contains("no such model"), "{problem}");
        }
    }

    #[test]
    fn every_trouble_says_what_to_do_in_every_language() {
        let at = || port(1234);
        let troubles = [
            Trouble::NotAnAddress(at()),
            Trouble::KeyNeedsHttps(at()),
            Trouble::NothingAnswers { address: at(), why: String::new() },
            Trouble::NotAllowed(at()),
            Trouble::NeverFromHere(at()),
            Trouble::PlainFromHttps(at()),
            Trouble::ClosedToPages { address: at(), origin: "https://pages.example".into() },
            Trouble::Redirected(at()),
            Trouble::KeyRefused { address: at(), status: 401, words: "no".into() },
            Trouble::Refused { address: at(), status: 404, words: "no".into() },
            Trouble::Refused { address: at(), status: 500, words: "no".into() },
            Trouble::TooLong { address: at(), holds: None },
            Trouble::NotAnAnswer { address: at(), why: String::new() },
            Trouble::NoModels(at()),
        ];
        for language in LANGUAGES {
            for trouble in &troubles {
                let lines = explained(trouble, true, language);
                assert!(!lines[0].is_empty() && lines.iter().all(|line| !line.contains('{')), "{trouble:?}: {lines:?}");
            }
            assert!(explained(&troubles[6], true, language)[0].contains("https://pages.example"), "what to set in the server is named");
        }
    }
}
