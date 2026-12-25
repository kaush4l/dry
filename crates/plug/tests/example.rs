//! The example, run as the app runs a plug.

use std::time::Duration;

use dry_plug::{Options, Problem, Program, Words};
use serde_json::json;

fn start(which: &str) -> Program {
    Program::start(&[env!("CARGO_BIN_EXE_dry-plug-example").to_string(), which.to_string()]).unwrap()
}

fn options(given: serde_json::Value) -> Options {
    given.as_object().unwrap().clone()
}

fn said(voice: &mut Program, words: &str, given: serde_json::Value) -> Vec<Vec<f32>> {
    let mut pieces = Vec::new();
    voice.say(words, &options(given), &mut |piece| {
        pieces.push(piece);
        true
    }).unwrap();
    pieces
}

#[test]
fn what_one_says_the_other_hears_while_it_is_said() {
    let (mut voice, mut ears) = (start("voice"), start("ears"));
    let pieces = said(&mut voice, "one two three", json!({ "speed": 1 }));
    assert_eq!(pieces.len(), 3, "each word comes as soon as it is made");
    ears.begin(&Options::new()).unwrap();
    let mut heard = ears.sound(&pieces.concat()).unwrap();
    for _ in 0..200 {
        if heard.len() == 3 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
        heard.extend(ears.sound(&[]).unwrap());
    }
    assert_eq!(heard.last(), Some(&Words { words: "3 sounds".into(), is_final: false }), "before the end was said");
    assert_eq!(ears.end().unwrap(), [Words { words: "3 sounds".into(), is_final: true }]);
}

#[test]
fn what_is_set_reaches_the_model_and_nothing_between_knows_it() {
    let mut voice = start("voice");
    let long = |voice: &mut Program, speed: f64| said(voice, "one", json!({ "speed": speed })).concat().len();
    assert_eq!(long(&mut voice, 1.), long(&mut voice, 2.) * 2);
    let mut ears = start("ears");
    ears.begin(&options(json!({ "threshold": 0.5 }))).unwrap();
    ears.sound(&[0.3; 1_000]).unwrap();
    assert_eq!(ears.end().unwrap(), [], "all of it was under the threshold");
}

#[test]
fn a_stop_ends_what_is_said_and_the_next_is_said_whole() {
    let mut voice = start("voice");
    let words = vec!["word"; 5_000].join(" ");
    let mut pieces = 0;
    voice.say(&words, &Options::new(), &mut |_| {
        pieces += 1;
        false
    }).unwrap();
    assert_eq!(pieces, 1);
    assert_eq!(said(&mut voice, "one two", json!({})).len(), 2);
}

#[test]
fn one_that_cannot_be_asked_says_why() {
    let gone = |words: &[&str]| match Program::start(&words.iter().map(|word| word.to_string()).collect::<Vec<_>>()) {
        Err(Problem::Gone(why)) => why,
        Err(other) => panic!("{other:?}"),
        Ok(_) => panic!("it started"),
    };
    assert!(gone(&["/no/such/program"]).contains("/no/such/program"));
    assert_eq!(gone(&[env!("CARGO_BIN_EXE_dry-plug-example")]), "it ended by itself");
    let mut voice = start("voice");
    assert_eq!(voice.begin(&Options::new()), Ok(()));
    assert!(matches!(voice.say("one", &Options::new(), &mut |_| true), Err(Problem::Failed(why)) if why.contains("begin")));
}

#[test]
fn it_writes_its_own_model_file_with_the_line_that_runs_it() {
    let written = std::process::Command::new(env!("CARGO_BIN_EXE_dry-plug-example")).args(["voice", "about"]).output().unwrap();
    let text = String::from_utf8(written.stdout).unwrap();
    assert!(text.contains("- runs: plug\n- program: ") && text.contains(" voice\n") && text.contains("- key: speed\n"), "{text}");
}
