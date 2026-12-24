//! Alerts: telling the person, outside the window, that an instance needs
//! them. Only while they are not looking at the app: in the window itself,
//! the instance's card already says it.
//!
//! ```text
//!   reload ──► tell(cards) ──► news(before, now) ──► one Alert per instance
//!                                                        │
//!              the window is not in front ───────────────┴──► the system's notice
//!              a click on it ──► the app comes forward, on that instance
//! ```
//!
//! | an instance went …                        | the notice says |
//! |-------------------------------------------|-----------------|
//! | from anything to asking                   | what it wants to run |
//! | from anything to failed                   | why |
//! | from thinking or working to waiting       | the model's last words |
//!
//! Where a notice can be shown:
//!
//! | built for      | how |
//! |----------------|-----|
//! | a computer     | the system's notices. macOS shows them only for an app in a bundle (`mac/build-app.sh`); started with `cargo run` it shows none, and `begin` says so. Windows shows them only for a program that says who it is (`IDENTITY`) |
//! | a browser page | the tab's title counts the instances that need the person: `(1) dry` |
//! | a phone        | none: a phone pauses the app when it leaves the screen, so it could not know |
//!
//! Whether notices show at all, and how, is the system's own setting for
//! the app; this app keeps no second switch for it.

use dry_core::ui::{Language, word};
use dry_core::instances::{Doing, Summary};
use gpui::{App, Global};

/// One thing to tell the person.
#[derive(Clone, Debug, PartialEq)]
pub struct Alert {
    /// The instance it is about. A newer alert about the same instance
    /// takes the older one's place.
    pub id: String,
    pub title: String,
    pub body: String,
}

/// The cards as they were at the last reload, to see what changed.
struct Before(Vec<Summary>);

impl Global for Before {}

/// What happened between two looks at the instances that the person should
/// know. An instance not seen before tells nothing: when the app starts,
/// or connects to a server, what was already so is no news.
pub fn news(before: &[Summary], now: &[Summary], language: &Language) -> Vec<Alert> {
    let mut alerts = Vec::new();
    for card in now {
        let Some(was) = before.iter().find(|one| one.id == card.id) else { continue };
        if was.doing == card.doing && was.asks == card.asks {
            continue;
        }
        let (title, body) = match &card.doing {
            Doing::Asking => (language.fill(word::ALERTS_ASKS, &[("name", &card.name)]), asked(card, language)),
            Doing::Failed { why } => (language.fill(word::ALERTS_FAILED, &[("name", &card.name)]), why.clone()),
            Doing::Waiting if was_busy(&was.doing) => (language.fill(word::ALERTS_DONE, &[("name", &card.name)]), card.last.clone()),
            Doing::Waiting | Doing::Thinking | Doing::Working { .. } | Doing::Stopped => continue,
        };
        alerts.push(Alert { id: card.id.clone(), title, body });
    }
    alerts
}

/// Whether it was at work by itself.
fn was_busy(doing: &Doing) -> bool {
    matches!(doing, Doing::Thinking | Doing::Working { .. })
}

/// What an instance asks, in a line: the tool, never what it would do. A
/// notice is cut short by the system, and half a command must not look like
/// the whole: the window shows all of it, and the yes is given there.
fn asked(card: &Summary, language: &Language) -> String {
    match &card.asks {
        Some(call) => language.fill(word::ALERTS_MAY_DO, &[("do", &crate::tools::may::does(&call.name, language))]),
        None => language.say(word::ALERTS_WAITS).to_string(),
    }
}

/// How many instances wait for the person to put something right or answer.
#[cfg(any(test, target_family = "wasm"))]
fn in_need(cards: &[Summary]) -> usize {
    cards.iter().filter(|card| matches!(card.doing, Doing::Asking | Doing::Failed { .. })).count()
}

/// Look at the instances after a reload, and tell the person what is new.
pub fn tell(cx: &mut App, cards: &[Summary]) {
    let before = cx.try_global::<Before>().map(|before| before.0.clone()).unwrap_or_default();
    cx.set_global(Before(cards.to_vec()));
    let alerts = news(&before, cards, crate::chat::ink::language(cx));
    show(cx, cards, &alerts);
}

/// What the app calls itself to the system: Windows shows no notice of a
/// program that does not say. As in `mac/Info.plist`, where a Mac reads it.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
const IDENTITY: (&str, &str) = ("local.dry.desktop", "dry");

/// Have a click on a notice bring the app forward on the notice's instance,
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
        let opens = serde_json::json!({ "page": "instance", "instance": clicked.tag.to_string() });
        if let Err(problem) = crate::call_and_show("set_preferences", opens, cx) {
            crate::report(&problem);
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

    fn titles(was: Doing, is: Doing) -> Vec<String> {
        news(&[card(was)], &[card(is)], &LANGUAGES[0]).into_iter().map(|alert| alert.title).collect()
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
        assert!(news(&[], &[card(Doing::Asking)], &LANGUAGES[0]).is_empty());
    }

    /// A yes, then at once another question, with no step seen between.
    #[test]
    fn a_second_question_is_told_too() {
        let was = card(Doing::Asking);
        let mut is = was.clone();
        if let Some(call) = &mut is.asks {
            call.id = "call-2".into();
        }
        assert_eq!(news(&[was], &[is], &LANGUAGES[0]).len(), 1);
    }

    /// A notice is cut by the system, so it never shows part of a command.
    #[test]
    fn a_notice_names_the_tool_and_never_the_command() {
        let alerts = news(&[card(Doing::Thinking)], &[card(Doing::Asking)], &LANGUAGES[0]);
        assert!(alerts[0].body.starts_with("May it run shell?"), "{}", alerts[0].body);
        assert!(!alerts[0].body.contains("ls"), "{}", alerts[0].body);
    }

    #[test]
    fn only_those_that_need_the_person_are_counted() {
        assert_eq!(in_need(&[card(Doing::Asking), card(Doing::Thinking), card(Doing::Failed { why: "down".into() })]), 2);
    }
}
