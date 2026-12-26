//! Alerts: telling the person, outside the window, that an instance or a
//! mission needs them. Only while they are not looking at the app: in the
//! window itself, its card already says it.
//!
//! ```text
//!   reload ──► tell(standings) ──► news(before, now) ──► one Alert for each
//!                                                             │
//!              the window is not in front ────────────────────┴──► the system's notice
//!              a click on it ──► the app comes forward, on that instance or mission
//! ```
//!
//! | it went …                                 | the notice says |
//! |-------------------------------------------|-----------------|
//! | from anything to asking, or asking more   | an instance: the kind of tool; a mission: its question, or that it wants to run a command |
//! | from anything to failed                   | why |
//! | from being at work to resting             | an instance: the model's last words; a mission: that it is done, or that nobody works on it |
//!
//! Where a notice can be shown:
//!
//! | built for      | how |
//! |----------------|-----|
//! | a computer     | the system's notices. macOS shows them only for an app in a bundle (`mac/build-app.sh`); started with `cargo run` it shows none, and `begin` says so. Windows shows them only for a program that says who it is (`IDENTITY`) |
//! | a browser page | the tab's title counts the instances that need the person: `(1) dry`. One that is paired is also sent notices by its computer, open or closed (`serve/push.rs`, `phone.js`) |
//! | a phone        | the app itself none: a phone pauses it when it leaves the screen, so it could not know. The page on its home screen is sent them |
//!
//! A chat that asks before it runs something is told by none: it goes on only
//! in the window it was written in, and is answered there.
//!
//! Whether notices show at all, and how, is the system's own setting for
//! the app; this app keeps no second switch for it.

use chat::mission::{self, Mission, State};
use dry_core::instances::{Doing, Summary};
use dry_core::ui::{Language, word};
use gpui::{App, Global};

use crate::quests::missions::{is_done, title};
use crate::store::Store;

/// One thing to tell the person.
#[derive(Clone, Debug, PartialEq)]
pub struct Alert {
    /// What it is about (`Standing::id`). A newer alert about the same
    /// takes the older one's place.
    pub id: String,
    pub title: String,
    pub body: String,
}

/// How an instance or a mission stands, as far as the person is told of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Standing {
    /// An instance's own id; a mission's name after `MISSION`.
    pub id: String,
    name: String,
    how: How,
}

/// Before the name of a mission, where an id may also be an instance's.
const MISSION: &str = "mission:";

#[derive(Clone, Debug, PartialEq)]
enum How {
    AtWork,
    /// Each thing it asks, by what no other is called, and the last of them in words.
    Asks { which: Vec<String>, what: Asked },
    Failed(String),
    /// It goes on when the person says something. None: a mission that nobody works on, and is not done.
    Rests(Option<String>),
    Stopped,
}

#[derive(Clone, Debug, PartialEq)]
enum Asked {
    /// Whether it may use this tool; never what it would do with it. A
    /// notice is cut short by the system, and half a command must not look
    /// like the whole: the window shows all of it, and the yes is given there.
    Tool(String),
    Command,
    Question(String),
    AYes,
}

impl From<&Summary> for Standing {
    fn from(card: &Summary) -> Standing {
        let how = match &card.doing {
            Doing::Thinking | Doing::Working { .. } => How::AtWork,
            Doing::Asking => How::Asks { which: card.asks.iter().map(|call| call.id.clone()).collect(), what: card.asks.as_ref().map_or(Asked::AYes, |call| Asked::Tool(call.name.clone())) },
            Doing::Failed { why } => How::Failed(why.clone()),
            Doing::Waiting => How::Rests(Some(card.last.clone())),
            Doing::Stopped => How::Stopped,
        };
        Standing { id: card.id.clone(), name: card.name.clone(), how }
    }
}

impl From<&Mission> for Standing {
    fn from(mission: &Mission) -> Standing {
        let asks: Vec<_> = mission.open_questions().collect();
        let how = match (&mission.state, asks.last()) {
            (State::Stopped(why), _) if why.is_empty() => How::Stopped,
            (State::Stopped(why), _) => How::Failed(why.clone()),
            (_, Some((_, question))) => {
                let what = if question.command.is_some() { Asked::Command } else { Asked::Question(question.what.clone()) };
                How::Asks { which: asks.iter().map(|(n, _)| n.to_string()).collect(), what }
            }
            (State::AtWork, None) => How::AtWork,
            (State::Waits(_), None) => How::Rests(is_done(mission).then(String::new)),
        };
        Standing { id: format!("{MISSION}{}", mission.name), name: title(mission), how }
    }
}

/// The missions kept with this state. (One that cannot be read is said where the missions are shown.)
#[cfg_attr(any(target_family = "wasm", target_os = "ios"), allow(dead_code))]
pub fn of_missions(store: &dyn Store) -> Vec<Standing> {
    let Ok(files) = store.agents() else { return Vec::new() };
    mission::missions(&files).unwrap_or_default().iter().filter_map(|name| Some(Standing::from(&mission::mission(&files, name).ok()?))).collect()
}

/// As they were at the last reload, to see what changed.
struct Before(Vec<Standing>);

impl Global for Before {}

/// What happened between two looks that the person should know. What was
/// not seen before tells nothing: when the app starts, or connects to a
/// server, what was already so is no news.
pub fn news(before: &[Standing], now: &[Standing], language: &Language) -> Vec<Alert> {
    let mut alerts = Vec::new();
    for one in now {
        let Some(was) = before.iter().find(|was| was.id == one.id) else { continue };
        let named = [("name", one.name.as_str())];
        let (title, body) = match (&one.how, &was.how) {
            // (One of several was answered: the others were told.)
            (How::Asks { which, .. }, How::Asks { which: told, .. }) if which.iter().all(|one| told.contains(one)) => continue,
            (How::Asks { what, .. }, _) => (language.fill(word::ALERTS_ASKS, &named), what.said(language)),
            (How::Failed(why), was) if *was != How::Failed(why.clone()) => (language.fill(word::ALERTS_FAILED, &named), why.clone()),
            (How::Rests(Some(last)), How::AtWork) => (language.fill(word::ALERTS_DONE, &named), last.clone()),
            (How::Rests(None), How::AtWork) => (language.fill(word::ALERTS_RESTS, &named), language.say(word::ALERTS_GOES_ON).to_string()),
            _ => continue,
        };
        alerts.push(Alert { id: one.id.clone(), title, body });
    }
    alerts
}

/// What stood at the first look and stands so no longer, by id: what was told of it is not so any more.
#[cfg_attr(any(target_family = "wasm", target_os = "ios"), allow(dead_code))]
pub fn moved_on(before: &[Standing], now: &[Standing]) -> Vec<String> {
    let is_so = |was: &Standing| now.iter().any(|one| one.id == was.id && std::mem::discriminant(&one.how) == std::mem::discriminant(&was.how));
    before.iter().filter(|was| !is_so(was)).map(|was| was.id.clone()).collect()
}

impl Asked {
    fn said(&self, language: &Language) -> String {
        match self {
            Asked::Tool(name) => language.fill(word::ALERTS_MAY_DO, &[("do", &crate::tools::may::does(name, language))]),
            Asked::Command => language.say(word::ALERTS_MAY_RUN).to_string(),
            Asked::Question(what) => what.clone(),
            Asked::AYes => language.say(word::ALERTS_WAITS).to_string(),
        }
    }
}

/// How many instances wait for the person to put something right or answer.
#[cfg(any(test, target_family = "wasm"))]
fn in_need(cards: &[Summary]) -> usize {
    cards.iter().filter(|card| matches!(card.doing, Doing::Asking | Doing::Failed { .. })).count()
}

/// Look at the instances and the missions after a reload, and tell the person what is new.
pub fn tell(cx: &mut App, cards: &[Summary], missions: Vec<Standing>) {
    let now: Vec<Standing> = cards.iter().map(Standing::from).chain(missions).collect();
    let before = cx.try_global::<Before>().map(|before| before.0.clone()).unwrap_or_default();
    let alerts = news(&before, &now, crate::chat::ink::language(cx));
    cx.set_global(Before(now));
    show(cx, cards, &alerts);
}

/// What opens what a notice was about, each a tool with what it is given.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
fn opens(id: &str) -> Vec<(&'static str, serde_json::Value)> {
    match id.strip_prefix(MISSION) {
        Some(mission) => vec![("open_quest", serde_json::json!({ "quest": mission })), ("set_preferences", serde_json::json!({ "page": crate::running::TASKS_PAGE }))],
        None => vec![("set_preferences", serde_json::json!({ "page": "instance", "instance": id }))],
    }
}

/// What the app calls itself to the system: Windows shows no notice of a
/// program that does not say. As in `mac/Info.plist`, where a Mac reads it.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
const IDENTITY: (&str, &str) = ("local.dry.desktop", "dry");

/// Have a click on a notice bring the app forward on what it was about,
/// and say when no notice can be shown. Once, as the window opens.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub fn begin(cx: &mut App) {
    cx.set_app_identity(IDENTITY.0, IDENTITY.1);
    if !in_a_bundle() {
        eprintln!("notices outside the window are off: macOS shows them only for an app in a bundle (crates/app/mac/build-app.sh)");
        return;
    }
    cx.on_system_notification_response(|clicked, cx| {
        cx.activate(true);
        for (tool, with) in opens(&clicked.tag) {
            if let Err(problem) = crate::call_and_show(tool, with, cx) {
                crate::report(&problem);
            }
        }
    });
}

/// Whether the app may show notices: on macOS, when the program lies in an
/// app bundle (`dry.app/Contents/MacOS/dry`). Other systems ask nothing.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub fn in_a_bundle() -> bool {
    if !cfg!(target_os = "macos") {
        return true;
    }
    // (`is_ok_and`: the program's own path is known, and it fits.)
    std::env::current_exe().is_ok_and(|program| program.to_string_lossy().contains(".app/Contents/MacOS/"))
}

/// Show the alerts as the system's notices, unless one of the app's windows
/// is in front: then the person is looking already.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
fn show(cx: &mut App, _cards: &[Summary], alerts: &[Alert]) {
    if cx.active_window().is_some() {
        return;
    }
    for alert in alerts {
        cx.show_system_notification(gpui::SystemNotification {
            tag: alert.id.clone().into(),
            title: alert.title.clone().into(),
            body: alert.body.clone().into(),
            actions: Vec::new(),
        });
    }
}

/// Put how many instances need the person in the tab's title. A page may
/// show the system's notices only after the person allowed it; a title
/// needs no leave, and says as much.
#[cfg(target_family = "wasm")]
fn show(_cx: &mut App, cards: &[Summary], _alerts: &[Alert]) {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else { return };
    match in_need(cards) {
        0 => document.set_title("dry"),
        some => document.set_title(&format!("({some}) dry")),
    }
}

/// A phone shows none: see the table above.
#[cfg(target_os = "ios")]
fn show(_cx: &mut App, _cards: &[Summary], _alerts: &[Alert]) {}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use dry_core::ui::LANGUAGES;
    use super::*;
    use dry_core::instances::fixture;

    /// The fixture's instance, doing something else.
    fn card(doing: Doing) -> Summary {
        let mut card = fixture::asking().instance;
        if doing != Doing::Asking {
            card.asks = None;
        }
        card.doing = doing;
        card
    }

    fn told(was: &Summary, is: &Summary) -> Vec<Alert> {
        news(&[was.into()], &[is.into()], &LANGUAGES[0])
    }

    fn titles(was: Doing, is: Doing) -> Vec<String> {
        told(&card(was), &card(is)).into_iter().map(|alert| alert.title).collect()
    }

    #[test]
    fn an_instance_that_begins_to_need_the_person_is_told() {
        assert_eq!(titles(Doing::Thinking, Doing::Asking), ["first asks"]);
        assert_eq!(titles(Doing::Working { tool: "read".into() }, Doing::Failed { why: "down".into() }), ["first failed"]);
        assert_eq!(titles(Doing::Thinking, Doing::Waiting), ["first is done"]);
    }

    /// Without it Windows shows none, and Linux shows them as from nobody.
    #[cfg(not(target_os = "ios"))]
    #[gpui::test]
    fn the_system_is_told_whose_the_notices_are(cx: &mut gpui::TestAppContext) {
        cx.update(begin);
        let (identifier, name) = cx.app_identity().expect("the app says who it is");
        let plist = include_str!("../mac/Info.plist");
        assert!([identifier, name].iter().all(|words| plist.contains(&format!("<string>{words}</string>"))), "as the Mac app calls itself");
    }

    #[test]
    fn what_the_person_did_or_already_knows_is_not_told() {
        assert!(titles(Doing::Asking, Doing::Asking).is_empty());
        assert!(titles(Doing::Thinking, Doing::Stopped).is_empty());
        assert!(titles(Doing::Stopped, Doing::Waiting).is_empty());
        assert!(titles(Doing::Waiting, Doing::Thinking).is_empty());
    }

    #[test]
    fn what_was_so_before_the_app_looked_is_no_news() {
        assert!(news(&[], &[(&card(Doing::Asking)).into()], &LANGUAGES[0]).is_empty());
    }

    /// A yes, then at once another question, with no step seen between.
    #[test]
    fn a_second_question_is_told_too() {
        let was = card(Doing::Asking);
        let mut is = was.clone();
        if let Some(call) = &mut is.asks {
            call.id = "call-2".into();
        }
        assert_eq!(told(&was, &is).len(), 1);
    }

    /// A notice is cut by the system, so it never shows part of a command.
    #[test]
    fn a_notice_names_the_tool_and_never_the_command() {
        let alerts = told(&card(Doing::Thinking), &card(Doing::Asking));
        assert!(alerts[0].body.starts_with("May it run shell?"), "{}", alerts[0].body);
        assert!(!alerts[0].body.contains("ls"), "{}", alerts[0].body);
    }

    #[test]
    fn only_those_that_need_the_person_are_counted() {
        assert_eq!(in_need(&[card(Doing::Asking), card(Doing::Thinking), card(Doing::Failed { why: "down".into() })]), 2);
    }

    use chat::mission::Question;
    use chat::mission::list::{Item, Mark};

    fn mission(state: State, asked: &[(&str, Option<&str>)], marks: &[Mark]) -> Standing {
        let mut mission = Mission { name: "a-shop".into(), state, ..Mission::default() };
        mission.paper.mission = "A shop. With a till.".into();
        mission.paper.ideas = marks.iter().map(|mark| Item { mark: *mark, ..Item::default() }).collect();
        mission.asked = asked.iter().map(|(what, command)| Question { what: what.to_string(), command: command.map(str::to_string), ..Question::default() }).collect();
        (&mission).into()
    }

    /// The page of the missions is not looked at for hours: what one waits for is told as an instance's is.
    #[test]
    fn a_mission_is_told_of_as_an_instance_is() {
        let told = |was: &Standing, is: &Standing| news(std::slice::from_ref(was), std::slice::from_ref(is), &LANGUAGES[0]).into_iter().map(|alert| format!("{}: {}", alert.title, alert.body)).collect::<Vec<_>>();
        let waits = || State::Waits("a question".into());
        let at_work = mission(State::AtWork, &[], &[Mark::AtWork]);
        let asks = mission(waits(), &[("Which colour?", None)], &[Mark::AtWork]);
        assert_eq!(told(&at_work, &asks), ["A shop asks: Which colour?"]);
        assert_eq!(told(&asks, &mission(waits(), &[("Which colour?", None), ("How big?", None)], &[Mark::AtWork])), ["A shop asks: How big?"]);
        assert_eq!(told(&at_work, &mission(waits(), &[], &[Mark::Made])), ["A shop is done: "]);
        assert_eq!(told(&at_work, &mission(waits(), &[], &[Mark::Open])).len(), 1, "nobody works on it");
        assert_eq!(told(&at_work, &mission(State::Stopped("no room on the disk".into()), &[], &[])), ["A shop failed: no room on the disk"]);
        // (The person stopped it.)
        assert_eq!(told(&at_work, &mission(State::Stopped(String::new()), &[], &[])), [""; 0]);
        let command = told(&at_work, &mission(State::AtWork, &[("May it run this?", Some("rm -r build"))], &[Mark::AtWork]));
        assert!(command.len() == 1 && command[0].starts_with("A shop asks: May it run a command?") && !command[0].contains("rm"), "{command:?}");
    }

    #[test]
    fn a_question_that_stays_while_another_is_answered_is_not_told_again() {
        let (two, one) = (vec!["0".to_string(), "1".to_string()], vec!["0".to_string()]);
        let asks = |which: Vec<String>| Standing { id: "mission:a".into(), name: "A".into(), how: How::Asks { which, what: Asked::Question("Which?".into()) } };
        assert!(news(&[asks(two)], &[asks(one)], &LANGUAGES[0]).is_empty());
    }

    #[cfg(not(any(target_family = "wasm", target_os = "ios")))]
    #[test]
    fn a_notice_opens_what_it_is_about() {
        assert_eq!(opens("helper-1"), [("set_preferences", serde_json::json!({ "page": "instance", "instance": "helper-1" }))]);
        assert_eq!(opens("mission:a-shop")[0], ("open_quest", serde_json::json!({ "quest": "a-shop" })));
    }
}
