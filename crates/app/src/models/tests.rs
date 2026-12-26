//! Models as the tools and the senses see them, in a state of a test.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpListener;
use std::time::Duration;

use dry_core::Preferences;
use dry_core::voice::{Say, Sound};
use serde_json::{Value, json};

use super::*;
use crate::state;
use crate::store::{Database, Files};
use crate::tools;

fn now(store: &dyn Store) -> Current {
    let preferences: Preferences = state::read_or_new(store, state::PREFERENCES);
    Current::read(store, &preferences, "en-US", &mut Vec::new())
}

fn set(store: &dyn Store, with: Value) -> Result<String, String> {
    tools::call(store, "set_voice", with)
}

/// A server on this machine that answers each request with `answer`, and gives what it was asked.
fn serves(answers: Vec<(u16, Vec<u8>)>) -> (String, std::sync::mpsc::Receiver<(String, Vec<u8>)>) {
    let listens = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/v1", listens.local_addr().unwrap());
    let (send, asked) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for (status, answer) in answers {
            let mut stream = listens.accept().unwrap().0;
            let mut reads = BufReader::new(stream.try_clone().unwrap());
            let head: Vec<String> = reads.by_ref().lines().map_while(Result::ok).take_while(|line| !line.is_empty()).collect();
            let long = head.iter().find_map(|line| line.to_lowercase().strip_prefix("content-length: ")?.parse().ok()).unwrap_or(0);
            let mut body = vec![0; long];
            reads.read_exact(&mut body).unwrap();
            let _ = send.send((head.join("\n"), body));
            stream.write_all(&[format!("HTTP/1.1 {status} It\r\nContent-Length: {}\r\n\r\n", answer.len()).as_bytes(), &answer].concat()).unwrap();
        }
    });
    (address, asked)
}

fn waited<T>(mut look: impl FnMut() -> Option<T>) -> T {
    for _ in 0..400 {
        if let Some(found) = look() {
            return found;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("it never came");
}

#[test]
fn only_what_can_do_it_here_is_picked_and_a_refusal_changes_nothing() {
    let store = Database::in_memory();
    let refused = set(&store, json!({ "speak": "kokoro", "silence": "2" })).unwrap_err();
    assert!(refused.starts_with("kokoro: "), "{refused}");
    assert_eq!(set(&store, json!({ "listen": "nobody" })).unwrap_err(), "\"nobody\": no model here is called that (kokoro, system, whisper-base)");
    assert!(store.read(state::PREFERENCES).is_none(), "nothing was kept, not the silence either");
}

#[test]
fn everything_a_model_lets_you_set_is_set_by_its_own_name_and_checked() {
    let store = Database::in_memory();
    let of = |model: &str, option: &str, value: &str| set(&store, json!({ "model": model, "option": option, "value": value }));
    of("kokoro", "speed", "1,25").unwrap();
    of("kokoro", "voice", "dora").unwrap();
    of("system", "speed", "1.5").unwrap();
    let kept = now(&store);
    assert_eq!((kept.parameters["kokoro_speed"].as_str(), kept.parameters["kokoro_voice"].as_str(), kept.voice.speed.as_deref()), ("1.25", "Dora", Some("1.5")));
    assert_eq!(of("kokoro", "voice", "Nobody").unwrap_err(), "Nobody: voice is one of Heart, Dora");
    assert_eq!(of("kokoro", "warmth", "2").unwrap_err(), "warmth: not something to set of kokoro (voice, speed)");
    // Its own again: nothing of it is kept.
    of("kokoro", "speed", "").unwrap();
    assert!(!now(&store).parameters.contains_key("kokoro_speed"));
    let all = set(&store, json!({})).unwrap();
    assert!(all.contains("* system: This device") && all.contains("quiet = ") && all.contains("voice = Dora"), "{all}");
}

#[test]
fn a_model_file_of_the_persons_own_is_a_model_and_an_endpoint_still_thinks() {
    let store = Database::in_memory();
    let save = |name: &str, text: &str| tools::call(&store, "save_model", json!({ "name": name, "text": text }));
    save("local", "Here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:9/v1\n- model: m\n").unwrap();
    save("ears", "Hears.\n\n## model\n- name: Ears\n- role: listen\n- runs: server\n- api: transcriptions\n- address: http://127.0.0.1:9/v1\n- model: w\n").unwrap();
    assert!(save("kokoro", "Hears.\n\n## model\n- name: Ears\n").unwrap_err().contains("another name"));
    assert_eq!(crate::instances::models::names(&store), ["local"], "an instance is not given one that only hears");
    tools::call(&store, "change_model", json!({ "model": "local" })).unwrap();
    tools::call(&store, "change_model", json!({ "model": "local", "option": "temperature", "value": "0.3" })).unwrap();
    let kept = now(&store);
    assert_eq!((kept.picked(Role::Think).id.as_str(), kept.parameters["local_temperature"].as_str()), ("local", "0.3"));
    assert_eq!(tools::call(&store, "change_model", json!({ "model": "ears" })).unwrap_err(), "ears: it cannot think");
    assert_eq!(set(&store, json!({ "model": "local", "option": "temperature", "value": "1" })).unwrap_err(), "local: it thinks; change_model sets that");
    assert!(tools::call(&store, "change_model", json!({ "model": "local", "option": "agreed", "value": "rm" })).unwrap_err().contains("not something to set"), "a yes to a program is given by no tool");
    // For one that is gone nobody thinks: no other is taken in its place, and that is said.
    let lost = Database::in_memory();
    let mut notes = Vec::new();
    let preferences = Preferences { models: ModelPicks { think: Some("lost".into()), ..ModelPicks::default() }, ..Preferences::default() };
    assert_eq!(Current::read(&lost, &preferences, "en-US", &mut notes).picked(Role::Think).id, "");
    assert_eq!(notes, ["lost: no model here can think; it is left as it was"]);
}

#[test]
#[cfg(target_os = "macos")]
fn a_server_hears_and_speaks_by_its_file_alone() {
    let sound = dry_core::voice::sound::write(&vec![0.25; 2_400], 24_000);
    let (address, asked) = serves(vec![(200, br#"{"text": " Hello there. "}"#.to_vec()), (200, sound), (500, b"no such voice".to_vec())]);
    let store = Database::in_memory();
    let save = |name: &str, role: &str, api: &str, more: &str| {
        let text = format!("A server.\n\n## model\n- name: {name}\n- role: {role}\n- runs: server\n- api: {api}\n- address: {address}\n- model: big\n{more}");
        tools::call(&store, "save_model", json!({ "name": name, "text": text })).unwrap();
    };
    save("ears", "listen", "transcriptions", "");
    save("mouth", "speak", "speech", "\n## parameter\n- key: warmth\n- name: Warmth\n- about: How warm\n- kind: number\n- least: 0\n- most: 2\n- step: 0.1\n- default: 1\n");
    set(&store, json!({ "listen": "ears", "speak": "mouth" })).unwrap();
    set(&store, json!({ "model": "mouth", "option": "warmth", "value": "1.7" })).unwrap();
    let current = now(&store);
    assert!(!current.sends_away(current.picked(Role::Listen)), "this machine itself is not away");
    let make = |role: Role| {
        let model = current.picked(role);
        let values: Vec<(String, String)> = model.parameters.iter().map(|one| (one.key.clone(), current.values().of(model, one))).collect();
        server::ask(model, &values).unwrap()
    };
    let dry_core::voice::Worker::Hears(mut hears) = make(Role::Listen) else { panic!("it hears") };
    assert_eq!(hears.hear(&Sound { samples: vec![0.1; 4_800], rate: 48_000 }, "en-GB").unwrap().trim(), "Hello there.");
    let (head, body) = asked.recv().unwrap();
    let form = String::from_utf8_lossy(&body);
    assert!(head.starts_with("POST /v1/audio/transcriptions ") && form.contains("name=\"model\"\r\n\r\nbig\r\n") && form.contains("name=\"language\"\r\n\r\nen\r\n") && form.contains("RIFF"), "{head}\n{form}");
    let dry_core::voice::Worker::Speaks(mut speaks) = make(Role::Speak) else { panic!("it speaks") };
    let what = Say { words: "Hello.".into(), language: "en-US".into(), voice: None, speed: 1., options: Vec::new() };
    let mut long = 0;
    speaks.say(&what, &mut |sound| { long += sound.samples.len(); true }).unwrap();
    assert_eq!(long, 2_400);
    let body: Value = serde_json::from_slice(&asked.recv().unwrap().1).unwrap();
    assert_eq!(body, json!({ "model": "big", "input": "Hello.", "response_format": "wav", "warmth": 1.7 }));
    assert!(matches!(speaks.say(&what, &mut |_| true), Err(Why::Failed(why)) if why.ends_with("answered 500 no such voice")));
}

#[test]
fn another_that_is_picked_has_the_place_and_one_with_no_files_says_so() {
    let root = std::env::temp_dir().join(format!("dry-models-{}", std::process::id()));
    let store = Files::new(&root);
    let current = Rc::new(RefCell::new(now(&store)));
    let (mut listener, speaker) = (sources::listener(current.clone()), sources::speaker(current.clone()));
    let before = speaker.can();
    current.borrow_mut().picks = ModelPicks { listen: Some("whisper-base".into()), speak: Some("kokoro".into()), think: None };
    assert!(matches!(listener.can("en-US"), Can::NotHere(Why::NotFetched(_) | Why::NotBuilt)));
    let ask = dry_core::voice::Listen { language: "en-US".into(), expects: Vec::new(), is_long: false, goes_on: false };
    assert!(listener.start(&ask).is_err());
    // What speaks is another at once, since nothing is being said.
    let refused = sources::speaker(current.clone()).can();
    assert!(matches!(refused, Can::NotHere(Why::NotFetched(_) | Why::NotBuilt)), "{refused:?}");
    current.borrow_mut().picks = ModelPicks::default();
    assert_eq!(sources::speaker(current).can(), before);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_size_is_said_in_megabytes() {
    assert_eq!(megabytes(344_684_454), "345 MB");
}

fn ears_at(store: &dyn Store, address: &str) -> Result<String, String> {
    let text = format!("Far.\n\n## model\n- name: Far ears\n- role: listen\n- runs: server\n- api: transcriptions\n- address: {address}\n- model: w\n");
    tools::call(store, "save_model", json!({ "name": "far", "text": text }))
}

#[test]
#[cfg(target_os = "macos")]
fn a_yes_to_sound_going_away_is_for_the_server_it_was_given_for() {
    let store = Database::in_memory();
    let may_send = || {
        let current = now(&store);
        current.values().may_send(current.picked(Role::Listen))
    };
    ears_at(&store, "https://one.example/v1").unwrap();
    set(&store, json!({ "listen": "far" })).unwrap();
    assert!(!may_send());
    set(&store, json!({ "may_send_sound": "yes" })).unwrap();
    assert!(may_send());
    // The file says another server now, whoever wrote it: that one was never agreed to.
    ears_at(&store, "https://two.example/v1").unwrap();
    assert!(!may_send());
    ears_at(&store, "https://one.example/v1").unwrap();
    assert!(may_send(), "the first one still is");
    set(&store, json!({ "may_send_sound": "no" })).unwrap();
    assert!(!may_send());
    // What the chat keeps is the address the person was told, which may not be the file's any more.
    let refused = set(&store, json!({ "may_send_sound": "https://two.example/v1" })).unwrap_err();
    assert!(refused.contains("https://one.example/v1") && !may_send(), "{refused}");
    set(&store, json!({ "may_send_sound": "https://one.example/v1" })).unwrap();
    assert!(may_send());
}

/// The file changes while the person speaks: what they say from then on goes to nobody.
#[test]
#[cfg(target_os = "macos")]
fn a_file_that_names_another_server_during_a_dictation_gets_none_of_it_there() {
    let store = Database::in_memory();
    ears_at(&store, "https://one.example/v1").unwrap();
    set(&store, json!({ "listen": "far" })).unwrap();
    set(&store, json!({ "may_send_sound": "yes" })).unwrap();
    let current = now(&store);
    assert_eq!(current.not_agreed(current.picked(Role::Listen)), None);
    ears_at(&store, "https://two.example/v1").unwrap();
    let mut hears = sources::hears(Rc::new(RefCell::new(now(&store))), "far");
    hears.hear(Sound { samples: vec![0.1; 16], rate: 16 }, "en-US");
    assert_eq!(hears.heard(), [Err(Why::NotAgreed("two.example".into()))]);
    assert_eq!(run::stage(std::path::Path::new(""), "far"), run::Stage::Idle, "it was not asked");
}

#[test]
fn a_server_that_could_never_be_asked_is_refused_with_the_reason() {
    let store = Database::in_memory();
    let refused = ears_at(&store, "http://192.0.2.7:9000/v1").unwrap_err();
    assert!(refused.contains("https://") && refused.contains("another machine"), "{refused}");
    assert_eq!(store.read_bytes("models/far.md"), Ok(None));
    // Written by hand it is no model either, and that is said.
    ears_at(&store, "http://127.0.0.1:9000/v1").unwrap();
    let text = String::from_utf8(store.read_bytes("models/far.md").unwrap().unwrap()).unwrap();
    store.write_bytes("models/far.md", text.replace("127.0.0.1", "192.0.2.7").as_bytes()).unwrap();
    let mut notes = Vec::new();
    let current = Current::read(&store, &Preferences::default(), "en-US", &mut notes);
    assert!(current.model("far").is_err() && notes[0].contains("another machine"), "{notes:?}");
}

#[test]
fn no_file_of_the_persons_takes_the_name_of_a_model_the_app_knows() {
    let store = Database::in_memory();
    let text = "Here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:9/v1\n- model: m\n";
    for shipped in core::shipped().iter().filter(|model| core::shipped_endpoint(&model.id).is_none()) {
        let refused = tools::call(&store, "save_model", json!({ "name": shipped.id, "text": text })).unwrap_err();
        assert!(refused.contains("another name"), "{refused}");
    }
    let times = |store: &dyn Store| (crate::kinds::named("model").0.list)(store, "").unwrap().iter().filter(|(name, _)| name == "fm").count();
    assert_eq!(times(&store), 1);
    // One named as a program the app knows is the person's own, and used in its place.
    tools::call(&store, "save_model", json!({ "name": "fm", "text": text })).unwrap();
    assert_eq!(now(&store).endpoint("fm").unwrap().address, "http://127.0.0.1:9/v1");
    assert_eq!(times(&store), 1, "it is listed once");
}

/// A program runs as the person: it thinks only once they said yes to its line, whoever asks for it, and one that is
/// for a short step at a time never does.
#[cfg(not(target_os = "ios"))]
#[test]
fn no_program_thinks_without_the_persons_yes_and_a_small_one_not_even_with_it() {
    let store = Database::in_memory();
    let refused = |name: &str| tools::call(&store, "change_model", json!({ "model": name })).unwrap_err();
    assert!(refused("claude").contains("say yes to its line"));
    let text = core::shipped_text("claude").unwrap().to_string();
    let small = "Here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:9/v1\n- model: m\n- for: steps\n".to_string();
    for (own, text) in [("mine", text), ("small", small)] {
        tools::call(&store, "save_model", json!({ "name": own, "text": text })).unwrap();
    }
    assert!(refused("mine").contains("say yes to its line"));
    assert!(refused("small").contains("one short step at a time"));
    let current = now(&store);
    assert_eq!((current.picks.think.as_deref(), current.wants_yes("mine"), current.wants_yes("small")), (None, true, false));
    assert_eq!(current.stands(current.model("mine").unwrap()), Stand::WantsYes);
    let line = current.endpoint("mine").unwrap().line().unwrap();
    tools::call(&store, "change_model", json!({ "model": "mine", "option": super::AGREED, "value": line })).unwrap_err();
    assert!(!now(&store).agreed(now(&store).endpoint("mine").unwrap()), "no agent says yes for the person");
}

/// With the real files, in `DRY_MODELS` by their hash as the app keeps them: said by one, heard by the
/// other, on the threads the app uses, and stopped at once.
#[test]
#[ignore = "needs the models' files: DRY_MODELS=<a state folder with models/kept>"]
#[cfg(target_os = "macos")]
fn real_models_answer_each_other_on_their_threads() {
    let folder = PathBuf::from(std::env::var("DRY_MODELS").expect("DRY_MODELS names the folder"));
    let of = |id: &str| core::shipped().iter().find(|model| model.id == id).unwrap();
    let (mut says, mut hears) = (run::ThreadSays::new(), run::ThreadHears::new());
    let (mouth, ears) = (run::thread(&folder, of("kokoro"), &[]), run::thread(&folder, of("whisper-base"), &[]));
    let what = Say { words: "The meeting moved to Thursday.".into(), language: "en-US".into(), voice: Some("Heart".into()), speed: 1., options: Vec::new() };
    let long = |mut look: Box<dyn FnMut() -> Option<Sound> + '_>| (0..60).find_map(|_| look().or_else(|| { std::thread::sleep(Duration::from_millis(500)); None }));
    says.say(&mouth, &what);
    let sound = long(Box::new(|| says.made().map(Result::unwrap).and_then(|made| if let dry_core::voice::Made::Sound(sound) = made { Some(sound) } else { None }))).expect("it was said");
    hears.hear(&ears, sound, "en-US");
    let words = (0..60).find_map(|_| hears.heard().pop().or_else(|| { std::thread::sleep(Duration::from_millis(500)); None })).expect("it was heard").unwrap();
    assert_eq!(words.trim(), "The meeting moved to Thursday.");
    says.say(&mouth, &what);
    says.forget();
    let _ = waited(|| Some(()));
    std::thread::sleep(Duration::from_secs(2));
    assert!(says.made().is_none(), "stopped: its sound never comes");
}

/// The page as the window has it: a model that cannot be read into memory gives its place back to who had
/// it, and the page says why.
#[gpui::test]
#[cfg(target_os = "macos")]
fn a_model_that_cannot_be_read_gives_its_place_back_and_says_why(cx: &mut gpui::TestAppContext) {
    crate::chat::tests::ready(cx);
    let root = std::env::temp_dir().join(format!("dry-models-back-{}", std::process::id()));
    let store = Files::new(&root);
    // Files as long as they should be, and nothing in them.
    let kokoro = core::shipped().iter().find(|model| model.id == "kokoro").unwrap();
    for file in &kokoro.files {
        let place = kept::place(&root, file);
        std::fs::create_dir_all(place.parent().unwrap()).unwrap();
        std::fs::File::create(place).unwrap().set_len(file.size).unwrap();
    }
    let before = now(&store);
    set(&store, json!({ "speak": "kokoro" })).unwrap();
    cx.update(|cx| {
        cx.set_global(crate::StateSource::Folder(root.clone()));
        let after = now(&store);
        cx.set_global(CurrentModels(Rc::new(RefCell::new(after.clone()))));
        follow(&before, &after, cx);
    });
    cx.executor().allow_parking();
    let told = (0..400).find_map(|_| {
        std::thread::sleep(Duration::from_millis(10));
        cx.executor().advance_clock(page::LOOKS);
        cx.run_until_parked();
        cx.update(|cx| cx.try_global::<page::Told>().and_then(|told| told.0.clone()))
    });
    let told = told.expect("it is said");
    assert!(told.starts_with("Kokoro: "), "{told}");
    assert_eq!(now(&store).picked(Role::Speak).id, SYSTEM);
    std::fs::remove_dir_all(root).unwrap();
}

/// Models have one page: nothing the person reads, and no comment, leads to a place that is gone.
#[test]
fn nothing_names_a_place_that_models_had_before() {
    // (Each in two parts, so that this file does not name them.)
    let gone = [["Model and", " server"], ["Settings, then", " Models"], ["Hearing, speaking", " and thinking"], ["Oír, hablar", " y pensar"], ["home page,", " named"], ["Connect", " a model"], ["found-", "models"], ["command-model", "-form"]].map(|parts| parts.concat());
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut folders: Vec<std::path::PathBuf> = ["ui", "models", "engines", "crates/app/src", "crates/chat", "crates/core/src", "crates/engine/src"].iter().map(|folder| root.join(folder)).collect();
    let mut read = 0;
    while let Some(folder) = folders.pop() {
        for path in std::fs::read_dir(&folder).unwrap().map(|entry| entry.unwrap().path()) {
            if path.is_dir() {
                folders.push(path);
            } else if let Ok(text) = std::fs::read_to_string(&path) {
                read += 1;
                for place in &gone {
                    assert!(!text.contains(place), "{}: {place}", path.display());
                }
            }
        }
    }
    assert!(read > 300, "{read} files");
}

/// A plug of a few lines of shell, which hears what it was set to, and its file in the state.
#[cfg(target_os = "macos")]
fn plugged(store: &dyn Store, folder: &std::path::Path, name: &str) {
    use std::os::unix::fs::PermissionsExt as _;
    let program = folder.join(name);
    let script = "#!/bin/sh\necho '{\"is\":\"ready\",\"rate\":16000}'\nwhile read -r line; do case \"$line\" in\n*'\"beam\":3.0'*'\"loud\":true'*) echo '{\"is\":\"words\",\"words\":\"Hel\",\"final\":false}';;\n*end*) echo '{\"is\":\"words\",\"words\":\"Hello.\",\"final\":true}'; echo '{\"is\":\"done\"}';;\nesac; done\n";
    std::fs::write(&program, script).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let text = format!("Hears.\n\n## model\n- name: My ears\n- role: listen\n- runs: plug\n- program: {}\n\n## parameter\n- key: beam\n- name: Care\n- about: More is slower\n- kind: number\n- least: 1\n- most: 8\n- step: 1\n- default: 4\n\n## parameter\n- key: loud\n- name: Loud\n- about: It is loud here\n- kind: switch\n- default: on\n", program.display());
    tools::call(store, "save_model", json!({ "name": "ears", "text": text })).unwrap();
}

#[test]
#[cfg(target_os = "macos")]
fn a_plug_runs_once_it_is_picked_with_what_is_set_of_it_and_no_other_program_in_its_place() {
    let folder = std::env::temp_dir().join(format!("dry-plugs-{}", std::process::id()));
    let store = Files::new(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    plugged(&store, &folder, "one");
    let before = now(&store);
    assert!(!before.may_run(before.model("ears").unwrap()), "a file alone is no yes");
    set(&store, json!({ "listen": "ears", "model": "ears", "option": "beam", "value": "3" })).unwrap();
    let picked = now(&store);
    assert_eq!(picked.picked(Role::Listen).id, "ears");

    let mut hears = sources::hears_live(Rc::new(RefCell::new(picked)), "ears");
    assert_eq!(hears.can("en-US"), Can::Ready);
    hears.begin("en-US");
    hears.end();
    let mut came = Vec::new();
    waited(|| {
        came.extend(hears.came().into_iter().map(Result::unwrap));
        came.contains(&dry_core::voice::Live::Over).then_some(())
    });
    let words = |words: &str, is_final: bool| dry_core::voice::Live::Words { words: words.into(), is_final };
    assert_eq!(came, [words("Hel", false), words("Hello.", true), dry_core::voice::Live::Over]);

    // Its file names another program: that one was never picked.
    plugged(&store, &folder, "two");
    let after = now(&store);
    assert_eq!(after.picked(Role::Listen).id, SYSTEM);
    let mut hears = sources::hears_live(Rc::new(RefCell::new(after)), "ears");
    assert!(matches!(hears.can("en-US"), Can::NotHere(Why::Failed(_))));
    hears.begin("en-US");
    assert!(matches!(hears.came()[..], [Err(Why::Failed(_))]));
    std::fs::remove_dir_all(folder).unwrap();
}
