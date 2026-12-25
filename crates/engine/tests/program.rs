//! A program as a model: what goes in and comes out, what it is told when it does not go well, and that Stop
//! ends it with all it started. A small script of the shell stands in for one.
#![cfg(all(unix, not(target_os = "ios")))]

use std::future::Future;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Waker};
use std::time::{Duration, Instant};

use engine::inference::length::Told;
use engine::inference::line::{Rank, Stand};
use engine::inference::program::{ByProgram, Program};
use engine::tool::{Tool, at_once};
use engine::{Error, Inference, Markdown, Memory, Picture, ReactEngine, Toolbox, read};

const REACT: &str = include_str!("../../chat/shipped/responses/React.md");

/// A folder of this test's own, gone with it.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Folder {
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let folder = std::env::temp_dir().join(format!("dry-stands-in-{}-{}", std::process::id(), MADE.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&folder).unwrap();
        Folder(folder)
    }

    /// A program whose file is `script`, with `name` as its name.
    fn program(&self, name: &str, script: &str) -> ByProgram {
        let file = self.0.join(name);
        std::fs::write(&file, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        let program = Program { file: file.to_string_lossy().into_owned(), ..Program::default() };
        ByProgram { program, max_tokens: 2_048, told: Told { file: Some(8_192), ..Told::default() }, stand: Stand::default() }
    }

    fn written(&self, name: &str) -> String {
        std::fs::read_to_string(self.0.join(name)).unwrap_or_default()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn asked(program: &ByProgram, prompt: &str) -> Result<String, String> {
    pollster::block_on(program.ask(prompt, None)).map_err(|problem| problem.to_string())
}

/// Waits until `is_so`, or fails.
fn until(what: &str, is_so: impl Fn() -> bool) {
    let began = Instant::now();
    while !is_so() {
        assert!(began.elapsed() < Duration::from_secs(60), "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn is_running(process: &str) -> bool {
    std::process::Command::new("/bin/kill").args(["-0", process.trim()]).output().is_ok_and(|asked| asked.status.success())
}

/// Nothing that could mean something to a shell does, in an argument or in the prompt; and the folder it runs in
/// is new, empty and gone after it.
#[test]
fn what_it_is_given_is_never_a_command_and_what_is_said_is_never_an_argument() {
    let folder = Folder::new();
    let odd = "it's \"one\"; touch made $(touch made) `touch made` | cat > made\n--help";
    let mut program = folder.program("thinks", "for one in \"$@\"; do printf '<%s>' \"$one\"; done\nls -A | wc -l | tr -d ' '\npwd > \"$(dirname \"$0\")/ran-in\"\ncat");
    program.program.arguments = vec!["-p".into(), String::new(), odd.into()];
    assert_eq!(asked(&program, odd).unwrap(), format!("<-p><><{odd}>0\n{odd}"));
    let ran_in = folder.written("ran-in");
    assert!(!ran_in.trim().is_empty() && !Path::new(ran_in.trim()).exists(), "{ran_in}");
    assert!(!folder.0.join("made").exists());
}

/// The picture is a file while it runs, named in its arguments or in what is said to it; one that fails with it is
/// asked in words, and one that has no way to be shown it too.
#[test]
fn a_picture_is_shown_in_its_own_way_and_else_told_of_in_words() {
    let folder = Folder::new();
    let picture = Picture { address: "data:image/png;base64,c2Vlbg==".into() };
    let asked = |program: &ByProgram| pollster::block_on(program.ask("hello", Some(&picture))).unwrap();
    let mut program = folder.program("sees", "cat \"$2\"; echo; echo \"$2\"; cat");
    program.program.picture = vec!["--image".into(), "{file}".into()];
    let said = asked(&program);
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!((lines[0], lines[2]), ("seen", "hello"));
    assert!(lines[1].ends_with("/picture.png") && !Path::new(lines[1]).exists());
    let mut program = folder.program("told", "cat");
    program.program.picture_says = "@{file}".into();
    let said = asked(&program);
    assert!(said.starts_with("hello\n\n@/") && said.ends_with("/picture.png"), "{said}");
    let mut program = folder.program("fails", "[ $# -eq 0 ] || exit 2\ncat");
    assert!(asked(&program).contains("could not be shown to you"));
    program.program.picture = vec!["{file}".into()];
    assert!(asked(&program).contains("could not be shown to you"));
}

/// As `codex` is: a script for a program that lies in the same folder.
#[test]
fn it_finds_the_program_that_lies_beside_it() {
    let folder = Folder::new();
    folder.program("beside-it", "echo 'from beside'");
    assert_eq!(asked(&folder.program("thinks", "beside-it"), "hello").unwrap(), "from beside");
}

#[test]
fn a_long_prompt_and_a_long_answer_pass_each_other() {
    let folder = Folder::new();
    // It writes more than a pipe holds before it reads the first letter.
    let program = folder.program("writes-first", "head -c 300000 /dev/zero | tr '\\0' 'x'\nwc -c | tr -d ' '");
    let answer = asked(&program, &"y".repeat(300_000)).unwrap();
    assert_eq!((answer.len(), &answer[300_000..]), (300_006, "300000"));
}

#[test]
fn what_went_wrong_is_told_in_plain_words() {
    let folder = Folder::new();
    let told = |script: &str| asked(&folder.program("thinks", script), "hello").unwrap_err();
    assert!(told("echo 'you are not  signed in' >&2; exit 3").ends_with("thinks ended with an error (3). It said: you are not signed in"));
    assert!(told("echo 'no such model'; exit 1").ends_with("thinks ended with an error (1). It said: no such model"), "some say it on their output");
    assert!(told("exit 0").ends_with("thinks gave no answer."));
    assert!(told("kill -9 $$").ends_with("thinks was ended before it answered."));
    assert!(told("echo \"Error: The session's transcript exceeded the model's context size.\" >&2; exit 1").contains("too long for thinks: the prompt and its answer together were more than the 8192 tokens"));
    let mut gone = folder.program("gone", "");
    std::fs::remove_file(&gone.program.file).unwrap();
    assert!(asked(&gone, "hello").unwrap_err().contains("gone is not on this computer any more"));
    gone.program.file = folder.0.to_string_lossy().into_owned();
    assert!(asked(&gone, "hello").unwrap_err().contains("could not be started"));
}

/// Its file says how much it holds; where it names less itself, that holds from then on.
#[test]
fn it_holds_what_its_file_says_until_it_names_another_length() {
    let folder = Folder::new();
    let program = folder.program("names-it", "echo 'maximum context length is 4096 tokens' >&2; exit 1");
    assert_eq!(program.window(), Some(8_192));
    assert!(asked(&program, "hello").unwrap_err().contains("it holds 4096 tokens"));
    assert_eq!(program.window(), Some(4_096));
}

#[test]
fn it_counts_where_its_file_says_how_and_it_does_not_get_what_is_kept_from_it() {
    let folder = Folder::new();
    let mut program = folder.program("counts", "[ \"$1\" = count ] && { wc -w; exit; }\necho \"[$HOME][$USER]\"");
    let count = |program: &ByProgram| pollster::block_on(program.count("one two three"));
    assert_eq!(count(&program), None);
    program.program.count = vec!["count".into()];
    assert_eq!(count(&program), Some(3));
    let home = std::env::var("HOME").unwrap();
    assert!(asked(&program, "").unwrap().starts_with(&format!("[{home}]")));
    program.program.without = vec!["HOME".into()];
    assert!(asked(&program, "").unwrap().starts_with("[]"));
}

/// Neither it nor what it started listens to the first word, and still both are ended; and the next one is asked
/// only then.
#[test]
fn whoever_stops_it_ends_all_it_started_and_only_then_is_the_next_one_asked() {
    let folder = Folder::new();
    let mut program = folder.program("goes-on", "trap '' TERM\ncd \"$(dirname \"$0\")\"\nsh -c 'trap \"\" TERM; echo $$ > child; while :; do sleep 0.1; done' &\necho $$ > itself\nwhile :; do sleep 0.1; done");
    program.stand = Stand { rank: Rank::Person, at_once: Some(1), ..Stand::default() };
    let mut cx = Context::from_waker(Waker::noop());
    let mut asking = Box::pin(program.ask("hello", None));
    assert!(asking.as_mut().poll(&mut cx).is_pending());
    until("both run", || !folder.written("child").trim().is_empty() && !folder.written("itself").trim().is_empty());
    let (itself, child) = (folder.written("itself"), folder.written("child"));
    assert!(is_running(&itself) && is_running(&child));

    let mut next = pin!(program.stand.turn("goes-on"));
    assert!(next.as_mut().poll(&mut cx).is_pending());
    drop(asking);
    assert!(next.as_mut().poll(&mut cx).is_pending(), "it still runs, so its place is not free");
    let began = Instant::now();
    while next.as_mut().poll(&mut cx).is_pending() {
        assert!(began.elapsed() < Duration::from_secs(60), "it was not ended");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!is_running(&itself), "itself");
    until("the child is gone", || !is_running(&child));
}

/// What it leaves behind ends with it, and its answer does not wait for that.
#[test]
fn what_it_leaves_running_ends_with_it() {
    let folder = Folder::new();
    let program = folder.program("leaves", "sh -c 'echo $$ > '\"$(dirname \"$0\")\"'/child; while :; do sleep 0.1; done' &\nwhile [ ! -s \"$(dirname \"$0\")/child\" ]; do sleep 0.01; done\necho done");
    assert_eq!(asked(&program, "hello").unwrap(), "done");
    let child = folder.written("child");
    until("it is gone", || !is_running(&child));
}

/// The whole way: a call that the program writes is made as any other model's, and what came of it is in its next
/// prompt; and the engine's Stop ends the program.
#[test]
fn its_calls_are_read_as_any_other_models() {
    let folder = Folder::new();
    let engine = |program: ByProgram| {
        let say = Tool { name: "say".into(), description: "Says it loudly.".into(), args: vec!["words".into()], call: at_once(|words| Ok(words.to_uppercase())) };
        let files = Arc::new(Markdown::new(Arc::new(Memory::of([("responses/React.md", REACT), ("agents/helper/agent.md", "---\ntools: say\n---\nYou help.\n"), ("cycles/request.md", "---\n---\n")]))));
        ReactEngine::new(read(files.as_ref(), "helper").unwrap(), Arc::new(program), files.clone(), &Toolbox::of([say.into()])).unwrap()
    };
    let speaks = folder.program("speaks", "prompt=$(cat)\ncase \"$prompt\" in *HELLO*) printf 'think [It was said.]\\nact [reply(\"I said HELLO.\")]' ;; *) printf 'think [I say it.]\\nact [say(\"hello\")]' ;; esac");
    assert_eq!(pollster::block_on(engine(speaks).run("Say it.")).unwrap(), "I said HELLO.");

    let mut stopped = engine(folder.program("waits", "echo $$ > \"$(dirname \"$0\")/waits-is\"\nwhile :; do sleep 0.1; done"));
    let stop = stopped.stop.clone();
    let presses = std::thread::spawn({
        let written = folder.0.join("waits-is");
        move || {
            until("it runs", || std::fs::read_to_string(&written).is_ok_and(|process| !process.trim().is_empty()));
            stop.now();
        }
    });
    assert!(matches!(pollster::block_on(stopped.run("Say it.")), Err(Error::ByPerson)));
    presses.join().unwrap();
    until("the program is gone", || !is_running(&folder.written("waits-is")));
}
