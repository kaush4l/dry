//! far.rs: the same page for whoever looks from another computer, a phone or a paired browser: the computer that works
//! on the missions says what its page shows, with what is open there, and hears what is pressed.
//!
//! ```text
//!   what is open here ─► path ─► GET /v1/mission-page ─► HELD ─► the page's records (`follow.rs` looks again and again)
//!   a press ─► posts ─► POST /v1/missions/{name}/… ─► and it is looked at again
//! ```
//!
//! No mission is begun from there, forgotten, or has what it made started: the server has no way for that.

use std::sync::{Mutex, PoisonError};

use dry_core::remote::{Code, Problem};
use dry_core::ui::{Language, word};
use serde_json::{Value, json};

use crate::instances::pictures::{self, Way};
use crate::tasks::{Opened, Shown};

/// What the other computer said last, and why a press came to nothing there, or why it has not said anything.
static HELD: Mutex<(Option<Shown>, Option<String>)> = Mutex::new((None, None));

/// What the page shows of the other computer's missions, as far as it is known here.
pub fn shown(say: &'static Language) -> Shown {
    let (shown, problem) = HELD.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let mut shown = shown.unwrap_or_else(|| Shown { said: vec![("note".into(), say.say(word::QUESTS_FAR_NOT_YET).into())], ..Shown::default() });
    if let Some(problem) = problem {
        shown.said.retain(|(name, _)| name != "note");
        shown.said.push(("note".into(), problem));
    }
    shown
}

/// Whether the other computer has said what its page shows.
#[cfg(not(target_family = "wasm"))]
pub fn is_known() -> bool {
    HELD.lock().unwrap_or_else(PoisonError::into_inner).0.is_some()
}

/// Forgets it all: another computer is looked at, or none.
pub fn forget() {
    *HELD.lock().unwrap_or_else(PoisonError::into_inner) = (None, None);
}

/// Letters that mean something in an address are written by their number.
fn plain(words: &str) -> String {
    words.bytes().map(|byte| if byte.is_ascii_alphanumeric() || b"-_.".contains(&byte) { (byte as char).to_string() } else { format!("%{byte:02X}") }).collect()
}

/// Where the page is asked for, with this open.
pub fn path(opened: &Opened, say: &Language) -> String {
    let word = |name: &str, words: &Option<String>| words.as_ref().map(|words| format!("&{name}={}", plain(words))).unwrap_or_default();
    let step = opened.step.map(|step| step.to_string());
    let more = [word("quest", &opened.quest), word("item", &opened.item), word("page", &opened.page), word("step", &step), word("file", &opened.file)].concat();
    format!("/v1/mission-page?language={}{more}{}", plain(say.code), if opened.all { "&all=yes" } else { "" })
}

/// Asks for it, and says whether it is another than before. It waits for a network: not on a window's thread.
pub async fn look(way: &Way, path: &str) -> bool {
    came(pictures::asked::<Shown>(way, path).await)
}

/// Keeps what came of a look, and says whether the page is another for it.
fn came(came: Result<Shown, Problem>) -> bool {
    let mut held = HELD.lock().unwrap_or_else(PoisonError::into_inner);
    match came {
        Ok(came) => {
            // (Why nothing had come counts no more; why a press came to nothing still does.)
            if held.0.is_none() {
                held.1 = None;
            }
            let is_new = held.0.as_ref() != Some(&came);
            held.0 = Some(came);
            is_new
        }
        // Not let see them, say, or no longer: an empty page would look as if nobody worked there, and the one from
        // before as if it were so now.
        Err(why) if held.0.is_none() || matches!(why.code, Code::SeeingOff | Code::NotPaired) => {
            let had = held.0.take().is_some();
            held.1.replace(why.error.clone()) != Some(why.error) || had
        }
        // (What is shown stays, over a network that is gone for a moment.)
        Err(_) => false,
    }
}

/// What a press sends there, one or more; none for a tool that has no way there.
pub fn posts(tool: &str, with: &Value) -> Option<Vec<(String, Value)>> {
    let word = |name: &str| with[name].as_str().unwrap_or_default().to_string();
    let to = |mission: &str, what: &str| format!("/v1/missions/{}/{what}", plain(mission));
    let mission = word("mission");
    Some(match tool.replace('-', "_").as_str() {
        "say_to_mission" => vec![(to(&mission, "say"), json!({ "words": word("words"), "agent": word("agent") }))],
        "answer_mission" => vec![(to(&mission, "answer"), json!({ "question": word("question").parse::<usize>().unwrap_or(1), "answer": word("answer") }))],
        "go_on_with_mission" => vec![(to(&mission, "go-on"), json!({}))],
        // (Each by its name: for all at once there is no way.)
        "stop_mission" if mission == "every" => {
            let held = HELD.lock().unwrap_or_else(PoisonError::into_inner);
            let going = held.0.iter().flat_map(|shown| shown.going.iter().filter(|task| !shown.stopped.contains(&task.id)));
            going.map(|task| (to(&task.id, "stop"), json!({}))).collect()
        }
        "stop_mission" => vec![(to(&mission, "stop"), json!({}))],
        _ => return None,
    })
}

/// Sends them, one after the other, and keeps the first refusal to be shown.
pub async fn send(way: &Way, posts: Vec<(String, Value)>) {
    let mut refused = None;
    for (path, body) in posts {
        if let Err(problem) = pictures::told(way, &path, &body).await {
            refused = refused.or(Some(problem));
        }
    }
    HELD.lock().unwrap_or_else(PoisonError::into_inner).1 = refused;
}

/// What this computer says to one that asks for its page: without what cannot be done from there, or be seen.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub fn page(store: &dyn crate::store::Store, asked: &std::collections::BTreeMap<String, String>) -> Result<Shown, String> {
    let word = |name: &str| asked.get(name).filter(|words| !words.is_empty()).cloned();
    let say = dry_core::ui::LANGUAGES.iter().find(|language| Some(language.code) == asked.get("language").map(String::as_str)).unwrap_or(&dry_core::ui::LANGUAGES[0]);
    let opened = Opened { quest: word("quest"), item: word("item"), page: word("page"), step: word("step").and_then(|step| step.parse().ok()), file: word("file"), all: word("all").as_deref() == Some("yes") };
    let mut shown = super::shown(store, &opened, false, None, say, &mut Vec::new());
    const NOT_THERE: [&str; 8] = ["run", "end", "forget", "link", "address", "picture", "picture-about", "folder"];
    for records in [&mut shown.going, &mut shown.done, &mut shown.lines, &mut shown.asks, &mut shown.open_asks] {
        for record in records.iter_mut() {
            // (A server that a mission started is ended there; the mission itself, with all it started, from here too.)
            let is_a_run = record.some("folder").is_some();
            record.values.retain(|(name, _)| !NOT_THERE.contains(&name.as_str()) && !(is_a_run && name == "stop"));
        }
    }
    Ok(shown)
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;

    #[test]
    fn what_is_open_goes_into_the_address_and_nothing_of_it_is_read_as_more() {
        let opened = Opened { quest: Some("a-shop".into()), file: Some("docs/a b&all=yes.md".into()), step: Some(3), ..Opened::default() };
        assert_eq!(path(&opened, &dry_core::ui::LANGUAGES[0]), "/v1/mission-page?language=en&quest=a-shop&step=3&file=docs%2Fa%20b%26all%3Dyes.md");
    }

    #[cfg(not(target_os = "ios"))] // (A phone has none of it.)
    #[test]
    fn whoever_looks_from_there_reads_no_file_beside_the_folder_and_has_no_button_that_does_nothing() {
        let root = std::env::temp_dir().join(format!("dry-far-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let home = root.join("home");
        let store = crate::store::Files::new(&root.join("state"));
        crate::store::Store::write_bytes(&store, crate::place::WISH, &serde_json::to_vec(&json!({ "home": home.display().to_string(), "place": "computer" })).unwrap()).unwrap();
        let files = crate::store::Store::agents(&store).unwrap();
        let mission = chat::mission::begin(&files, "A shop", None, chat::mission::May::default(), Vec::new(), None).unwrap();
        chat::mission::change(&files, &mission.name, |mission| {
            mission.opens = "python3 server.py".into();
            Ok(())
        })
        .unwrap();
        let folder = home.join(&mission.folder);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("a.txt"), "in it\n").unwrap();
        std::fs::write(folder.join("../beside.txt"), "not for you\n").unwrap();
        let shows = |more: &[(&str, &str)]| {
            let asked = [("quest", mission.name.as_str())].iter().chain(more).map(|(name, words)| (name.to_string(), words.to_string())).collect();
            json!(page(&store, &asked).unwrap()).to_string()
        };
        assert!(shows(&[("page", "files")]).contains("a.txt"));
        assert!(shows(&[("page", "files"), ("file", "a.txt")]).contains("in it"));
        for file in ["../beside.txt", "/etc/hosts", "docs/../../beside.txt"] {
            let said = shows(&[("page", "files"), ("file", file)]);
            assert!(!said.contains("not for you") && !said.contains("localhost"), "{file}: {said}");
        }
        let here = json!(super::super::shown(&store, &Opened { quest: Some(mission.name.clone()), page: Some("preview".into()), ..Opened::default() }, false, None, &dry_core::ui::LANGUAGES[0], &mut Vec::new())).to_string();
        assert!(here.contains("[\"run\","), "{here}");
        assert!(!shows(&[("page", "preview")]).contains("[\"run\","));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_page_that_is_refused_says_why_until_something_comes_and_then_stays_over_a_lost_network() {
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        forget();
        let note = || shown(&dry_core::ui::LANGUAGES[0]).said.into_iter().find(|(name, _)| name == "note").map(|(_, words)| words);
        let page = Shown { stopped: vec!["a-shop".into()], ..Shown::default() };
        let refused = || Err(Problem::new(Code::SeeingOff, "Not let see them."));
        assert!(came(refused()));
        assert_eq!(note().as_deref(), Some("Not let see them."));
        assert!(!came(refused()), "the same again is nothing new to draw");
        assert!(came(Ok(page.clone())));
        assert_eq!((note(), shown(&dry_core::ui::LANGUAGES[0]) == page), (None, true));
        assert!(!came(Err(Problem::new(Code::Unknown, "No network."))));
        assert_eq!((note(), shown(&dry_core::ui::LANGUAGES[0]) == page), (None, true));
        // Seeing is switched off meanwhile: what was seen before is no longer shown as if it were so.
        assert!(came(refused()) && !came(refused()));
        assert_eq!((note().as_deref(), shown(&dry_core::ui::LANGUAGES[0]).stopped.len()), (Some("Not let see them."), 0));
        assert!(came(Ok(page.clone())) && note().is_none());
        // What a press was refused for stays through the looks after it.
        HELD.lock().unwrap().1 = Some("Not yours to stop.".into());
        assert!(!came(Ok(page)));
        assert_eq!(note().as_deref(), Some("Not yours to stop."));
        forget();
    }

    /// `HELD` is one for all: a test that writes it is alone with it.
    static ONE: Mutex<()> = Mutex::new(());

    #[test]
    fn a_press_goes_to_the_mission_it_is_of_and_what_has_no_way_is_none() {
        let one = |tool: &str, with: Value| posts(tool, &with);
        assert_eq!(one("answer-mission", json!({ "mission": "a-shop", "question": "2", "answer": "yes" })), Some(vec![("/v1/missions/a-shop/answer".into(), json!({ "question": 2, "answer": "yes" }))]));
        assert_eq!(one("say_to_mission", json!({ "mission": "a-shop", "words": "Blue.", "agent": "page" })), Some(vec![("/v1/missions/a-shop/say".into(), json!({ "words": "Blue.", "agent": "page" }))]));
        for tool in ["begin_mission", "forget-mission", "run-made", "stop-run"] {
            assert_eq!(one(tool, json!({ "mission": "a-shop" })), None, "{tool}");
        }
        // One press stops each that goes on.
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let going = |id: &str| dry_core::Record { id: id.into(), values: Vec::new() };
        HELD.lock().unwrap().0 = Some(Shown { going: vec![going("a-shop"), going("old"), going("b")], stopped: vec!["old".into()], ..Shown::default() });
        let all: Vec<String> = one("stop-mission", json!({ "mission": "every" })).unwrap().into_iter().map(|(path, _)| path).collect();
        assert_eq!(all, ["/v1/missions/a-shop/stop", "/v1/missions/b/stop"]);
        forget();
    }
}
