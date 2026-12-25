//! What the table of permissions is held to: that nothing the app can do is left out of it, that what a
//! row says is so, and that no row offers what would do nothing.

use dry_core::ui::LANGUAGES;

use super::*;
use crate::store::Database;
use crate::targets::{self, Ability};
#[cfg(target_family = "wasm")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// The row of each ability. A new one does not compile until it is given one.
fn of_the_ability(ability: Ability) -> What {
    match ability {
        Ability::KeepFiles => What::Storage,
        Ability::Serve => What::Server,
        Ability::Connect => What::Connect,
        Ability::RunAgents => What::RunAgents,
        Ability::Sandbox => What::Sandbox,
        Ability::ThisComputer => What::Commands,
        Ability::StartPrograms => What::Programs,
        Ability::ChooseFolder => What::Folders,
        Ability::Terminal => What::Terminal,
        Ability::ShowServedPage => What::Preview,
        Ability::Listen => What::SpeechToText,
        Ability::Speak => What::Speaking,
        Ability::RunModels => What::Models,
    }
}

fn of_the_permission(permission: Permission) -> What {
    match permission {
        Permission::Microphone => What::Microphone,
        Permission::Recognition => What::SpeechToText,
        Permission::Notices => What::Notices,
        Permission::KeptStorage => What::Storage,
    }
}

fn of_the_place(place: chat::Machine) -> What {
    match place {
        chat::Machine::Sandbox => What::Sandbox,
        chat::Machine::Computer => What::Commands,
    }
}

fn row(what: What) -> &'static Row {
    TABLE.iter().find(|row| row.what == what).unwrap_or_else(|| panic!("{what:?}: no row says it (TABLE in permissions.rs)"))
}

fn read(wish: &Wish, marks: &Marks, server: &ServerCard, language: &'static Language) -> Vec<Record> {
    records(&Asked { wish, marks, voice: &Settings::default(), models: &Current::default(), server, networked: &[], language })
}

/// This app as a server that is switched on, or not, with nothing known of whether it listens.
fn switched(on: bool) -> ServerCard {
    ServerCard { wish: crate::network::Wish { on, ..Default::default() }, ..ServerCard::default() }
}

fn as_shipped() -> Vec<Record> {
    read(&Wish::default(), &Marks::default(), &switched(false), &LANGUAGES[0])
}

fn has(record: &Record, name: &str) -> bool {
    record.some(name).is_some()
}

#[test]
fn every_ability_every_permission_and_every_place_has_a_row() {
    for ability in targets::abilities() {
        row(of_the_ability(ability));
    }
    for permission in Permission::EVERY {
        assert_eq!(row(of_the_permission(permission)).gives, Gives::Outside(permission), "{permission:?}");
    }
    for place in chat::Machine::EVERY {
        row(of_the_place(place));
    }
    for (at, row) in TABLE.iter().enumerate() {
        assert!(!TABLE[..at].iter().any(|before| before.what == row.what || before.id == row.id), "{:?} is there twice", row.what);
    }
}

/// What the Mac app says it wants, in its Info.plist, is a row too.
#[cfg(target_os = "macos")]
#[test]
fn what_the_mac_app_says_it_wants_has_a_row() {
    let plist = include_str!("../../mac/Info.plist");
    for key in plist.split("<key>").filter_map(|rest| rest.split("</key>").next()).filter(|key| key.ends_with("UsageDescription")) {
        let what = match key {
            "NSMicrophoneUsageDescription" => What::Microphone,
            "NSSpeechRecognitionUsageDescription" => What::SpeechToText,
            "NSLocalNetworkUsageDescription" => What::Server,
            other => panic!("{other}: the app asks for it, and no row of permissions.rs says so"),
        };
        row(what);
    }
}

async fn what_is_not_here_is_so() {
    let records = as_shipped();
    // (Whether a listener or a speaker may be used is more than whether one is built: `host::found`.)
    for ability in targets::abilities().filter(|ability| !matches!(ability, Ability::Listen | Ability::Speak)) {
        let row = row(of_the_ability(ability));
        let record = records.iter().find(|record| record.id == row.id).unwrap();
        assert_eq!(has(record, "not-here"), host::found(ability).await.is_err(), "{ability:?}: {record:?}");
    }
}
#[cfg(not(target_family = "wasm"))]
#[test]
fn what_the_app_cannot_do_here_is_not_here_and_all_else_is() {
    pollster::block_on(what_is_not_here_is_so());
}
#[cfg(target_family = "wasm")]
#[wasm_bindgen_test::wasm_bindgen_test]
async fn what_the_app_cannot_do_here_is_not_here_and_all_else_is() {
    what_is_not_here_is_so().await;
}

#[test]
fn each_row_says_one_state_why_and_from_what_in_every_language() {
    for language in LANGUAGES {
        for record in read(&Wish::default(), &Marks::default(), &switched(true), language) {
            let states: Vec<&str> = ["ready", "will-ask", "refused", "not-here"].into_iter().filter(|state| has(&record, state)).collect();
            assert_eq!(states.len(), 1, "{}: {states:?}", record.id);
            assert!(record.words("about").ends_with('.') && !record.words("about").contains('{'), "{record:?}");
            assert!(!record.words("source").is_empty() && !record.words("name").is_empty(), "{record:?}");
            // Nothing to press where nothing is, nor where it is given.
            assert!(!(has(&record, "not-here") && (has(&record, "ask") || has(&record, "settings"))), "{record:?}");
            assert!(!(has(&record, "ask") && !has(&record, "will-ask")), "{record:?}");
        }
    }
}

#[test]
fn the_app_does_not_list_a_camera_which_it_does_not_use() {
    assert!(as_shipped().iter().all(|record| !record.words("name").to_lowercase().contains("camera")));
}

#[test]
fn a_model_kept_in_the_app_is_said_by_its_name() {
    assert_eq!(Source::Model("Ears".into()).said(&LANGUAGES[0]), "From the model Ears.");
    assert_eq!((Source::System.said(&LANGUAGES[0]), Source::Browser.said(&LANGUAGES[0])), ("From this device's system.".into(), "From the browser.".into()));
}

/// Who hears is whoever is picked: this device, or a model, with where the sound goes and why it cannot.
#[test]
fn the_row_of_hearing_follows_who_is_picked() {
    let store = crate::store::Database::in_memory();
    for (name, key) in [("far", ""), ("shut", "- key: DRY_A_KEY_NO_TEST_SETS\n")] {
        let text = format!("Far.\n\n## model\n- name: Ears {name}\n- role: listen\n- runs: server\n- api: transcriptions\n- address: https://ears.example/v1\n- model: w\n{key}");
        crate::tools::call(&store, "save_model", serde_json::json!({ "name": name, "text": text })).unwrap();
    }
    let mut models = Current::read(&store, &dry_core::Preferences::default(), "en-US", &mut Vec::new());
    let mut hearing = |id: &str| {
        models.picks.point(Role::Listen, id);
        speech_to_text(&Asked { wish: &Wish::default(), marks: &Marks::default(), voice: &Settings::default(), models: &models, server: &switched(false), networked: &[], language: &LANGUAGES[0] })
    };
    assert_eq!(hearing("system").1, host::THE_SYSTEM);
    let (stand, source) = hearing("far");
    assert_eq!(source, Source::Model("Ears far".into()));
    let (shut, _) = hearing("shut");
    if host::no_models().is_none() {
        assert_eq!(stand, Stand::Ready("What you give it goes to ears.example.".into()));
        assert!(matches!(&shut, Stand::NotHere(why) if why.contains("DRY_A_KEY_NO_TEST_SETS")), "{shut:?}");
    } else {
        assert!(matches!((&stand, &shut), (Stand::NotHere(_), Stand::NotHere(_))), "{stand:?} {shut:?}");
    }
}

#[cfg(all(unix, not(target_os = "ios")))]
#[test]
fn a_command_here_stands_as_the_person_has_it() {
    let said = |place: &str, asks: Asks| {
        let wish = Wish { place: place.into(), asks, ..Wish::default() };
        read(&wish, &Marks::default(), &switched(false), &LANGUAGES[0]).into_iter().find(|record| record.id == "commands").unwrap()
    };
    assert!(has(&said("computer", Asks::EveryCommand), "will-ask") && has(&said("computer", Asks::OnceARequest), "will-ask"));
    let never = said("computer", Asks::Never);
    assert!(has(&never, "ready") && never.words("about").contains("nobody asks you"), "{never:?}");
    // (Where no Linux machine runs, the record says that instead.)
    if host::sandbox().is_ok() {
        assert!(said("sandbox", Asks::Never).words("about").contains("Agents work in the sandbox now"));
    }
}

#[test]
fn the_app_is_a_server_only_while_it_listens() {
    let said = |server: ServerCard| read(&Wish::default(), &Marks::default(), &server, &LANGUAGES[0]).into_iter().find(|record| record.id == "server").unwrap();
    if host::CANNOT_SERVE.is_some() {
        return;
    }
    let reaches = |record: &Record| record.words("about").contains("the devices you paired reach this app");
    let on = said(ServerCard { listening: Some("192.168.1.20:8443".into()), ..switched(true) });
    assert!(has(&on, "ready") && reaches(&on), "{on:?}");
    // Off, not started yet, and one that could not: its port is another program's.
    let failed = said(ServerCard { problem: Some("Port taken.".into()), ..switched(true) });
    assert!(failed.words("about").contains("Port taken."), "{failed:?}");
    for record in [said(switched(false)), said(switched(true)), failed] {
        assert!(has(&record, "refused") && !reaches(&record), "{record:?}");
    }
}

/// Each switch that lets something reach further is told in a row: a new one fails here until it has one.
#[test]
fn every_switch_of_the_persons_has_a_row() {
    for tool in crate::tools::list().iter().filter(|tool| tool.name.starts_with("allow_")) {
        match tool.name {
            "allow_answering" | "allow_opening_sessions" | "allow_seeing_sessions" | "allow_starting" | "allow_typing" => row(What::Server),
            "allow_machine_network" => row(What::MachineNetwork),
            other => panic!("{other}: no row of permissions.rs says how it stands"),
        };
    }
}

/// The whole way: the person's yes for one machine, then the page.
#[cfg(target_os = "macos")]
#[test]
fn a_sandbox_that_was_let_reach_a_network_is_said_and_no_row_says_otherwise() {
    let store = Database::in_memory();
    let id = crate::sessions::start_in(&store, "shell", Some("embedded"), None).unwrap().id;
    let rows = || crate::state::load(&store, &[]).data.records("permissions").to_vec();
    let row = |id: &str| rows().into_iter().find(|record| record.id == id).unwrap();
    assert!(has(&row("machine-network"), "refused"));
    crate::tools::call(&store, "allow_machine_network", serde_json::json!({ "id": id, "answer": "yes" })).unwrap();
    let on = row("machine-network");
    assert!(has(&on, "ready") && on.words("about").contains(&crate::sessions::read(&store, &id).unwrap().name()), "{on:?}");
    assert!(rows().iter().all(|record| !record.words("about").contains("reaches no network")), "{:?}", rows());
}

/// Where there is no sandbox none is spoken of: an agent works nowhere until the person picks the computer.
#[test]
fn where_the_agents_work_now_is_said_as_it_is() {
    assert_eq!(works_elsewhere(true, true), None);
    assert_eq!(works_elsewhere(true, false), None);
    assert_eq!(works_elsewhere(false, true), Some(word::PERMISSIONS_COMMANDS_ELSEWHERE));
    assert_eq!(works_elsewhere(false, false), Some(word::PERMISSIONS_COMMANDS_NOWHERE));
}

#[test]
fn a_press_is_refused_where_there_is_nothing_to_ask_for() {
    let store = Database::in_memory();
    let press = |what: &str, act: &str| crate::tools::call(&store, "permission", serde_json::json!({ "what": what, "act": act }));
    assert!(press("camera", "ask").unwrap_err().contains("no row"));
    for what in ["commands", "sandbox", "speaking"] {
        assert!(press(what, "ask").unwrap_err().contains("nothing outside this app"), "{what}");
    }
    // The tests are no app in a folder of its own: the system is asked for nothing, and no settings open.
    #[cfg(target_os = "macos")]
    for (what, act) in [("microphone", "ask"), ("microphone", "settings"), ("speech-to-text", "ask"), ("notices", "ask"), ("notices", "settings")] {
        assert!(press(what, act).unwrap_err().contains("scripts/app.sh"), "{what}, {act}");
    }
}

/// The page can be put at the press's end: each button of a row calls the tool with what it takes.
#[test]
fn the_page_and_its_list_are_the_apps_own() {
    let ui = dry_core::ui::Ui::shipped();
    assert!(ui.page(PAGE).is_ok());
    assert!(ui.place("permissions").unwrap().live && ui.place("tool-marks").unwrap().live);
    assert_eq!((crate::live::tool_behind("permissions"), crate::live::tool_behind("tool-marks")), (None, Some("set_mark")));
}

/// Where agents cannot work on this computer there is nothing to pick, so nothing to press is shown.
#[test]
fn where_the_agents_work_is_offered_only_where_there_is_a_choice() {
    let page = dry_core::ui::Ui::shipped().page(PAGE).unwrap();
    let shown = |is_possible: bool| {
        let card = crate::place::card_where(&Wish::default(), is_possible, &LANGUAGES[0]);
        let ui = dry_core::ui::Ui::shipped();
        let mut data = dry_core::ui::Data::new(ui, |_| Vec::new());
        data.fill_live(ui, |place, _| if place.name == "agents-work" { vec![card.clone()] } else { Vec::new() });
        format!("{:?}", page.fill(&data).nodes)
    };
    for control in ["Agents work in", "Ask before a command", "Folder on this computer", "Agents may ask for this computer"] {
        assert!(shown(true).contains(control), "{control}");
        assert!(!shown(false).contains(control), "{control}");
    }
    assert_eq!(crate::place::card(&Wish::default(), &LANGUAGES[0]).some("heading").is_some(), host::CANNOT_USE_THIS_COMPUTER.is_none());
}

/// While the page is shown it is looked again, so a row changes when the person has answered the system.
#[cfg(not(target_family = "wasm"))]
mod looked_again {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::TestAppContext;

    use super::*;
    use crate::StateSource;

    /// The folder of the app's state, there until the test ends: what changed is read from it again.
    struct State(std::path::PathBuf);

    impl Drop for State {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0); // the system empties its own folder in the end
        }
    }

    /// The app on the page `page`.
    fn shows(page: &str, state: &State, cx: &mut TestAppContext) {
        let folder = state.0.clone();
        let store = crate::state::open(&folder).unwrap();
        crate::tools::call(store.as_ref(), "set_preferences", serde_json::json!({ "page": page })).unwrap();
        cx.update(|cx| {
            if !cx.has_global::<StateSource>() {
                gpui_component::init(cx);
                cx.set_global(StateSource::Folder(folder));
            }
            crate::reload(cx).unwrap();
        });
    }

    #[gpui::test]
    fn it_begins_with_the_page_and_ends_with_it(cx: &mut TestAppContext) {
        let state = &State(std::env::temp_dir().join(format!("dry-looks-{}", std::process::id())));
        shows("dashboard", state, cx);
        assert!(!LOOKING.get());
        shows(PAGE, state, cx);
        assert!(LOOKING.get(), "nothing looks again while the page is shown");
        cx.executor().advance_clock(EVERY * 3);
        assert!(LOOKING.get());
        shows("dashboard", state, cx);
        cx.executor().advance_clock(EVERY);
        assert!(!LOOKING.get());
    }

    #[gpui::test]
    fn what_changed_is_shown_once(cx: &mut TestAppContext) {
        let page = dry_core::ui::Ui::shipped().page(PAGE).unwrap().clone();
        cx.update(|cx| cx.set_global(view::CurrentSource(page)));
        let (allowed, shown) = (Rc::new(Cell::new(false)), Rc::new(Cell::new(0)));
        let (now, counted) = (allowed.clone(), shown.clone());
        cx.update(|cx| look_again(cx, move || now.get(), move |_| counted.set(counted.get() + 1)));
        cx.executor().advance_clock(EVERY * 2);
        assert_eq!(shown.get(), 0);
        allowed.set(true);
        cx.executor().advance_clock(EVERY * 3);
        assert_eq!(shown.get(), 1);
    }
}
