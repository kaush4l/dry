//! trial/small.rs: the floor. Eight very small steps, each one question to the model and one answer that code
//! judges: what a model must do at the least to be handed a bounded piece of a larger one's work.
//!
//! ```text
//! TRIAL_PROGRAM='fm respond --no-stream --greedy --model system' TRIAL_TIMES=3 \
//!   cargo test -p chat small_steps -- --ignored --nocapture
//!
//! trials/small-{name}.md   step: what it is, for a person
//!                          call: files.edit(path, old, new)   the answer is a call of this tool, read as
//!                                                             the engine reads one
//!                          line: 140                          it is one line of at most so many letters
//!                          right: this | that                 what is right; of a line, the words in it: a & b
//!                          ---                                then the question
//! ```
//!
//! With no TRIAL_PROGRAM it is the model on this machine; `trial.rs` has the other settings. A program that
//! is not on this computer is not tried, and that is said. What came of it is in docs/baseline.md.

use engine::format::block;
use engine::tool::{Tool, at_once, split_call};

use super::*;

/// One step, as its file has it.
struct Step {
    name: String,
    about: String,
    call: Option<Tool>,
    line: Option<usize>,
    right: Vec<String>,
    question: String,
}

fn steps() -> Vec<Step> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("trials")).unwrap().map(|file| file.unwrap().path()).collect();
    files.sort();
    let named = |file: &PathBuf| file.file_stem()?.to_str()?.strip_prefix("small-").map(str::to_string);
    files.iter().filter_map(|file| Some(Step::read(named(file)?, &std::fs::read_to_string(file).unwrap()))).collect()
}

impl Step {
    fn read(name: String, text: &str) -> Step {
        let (head, question) = text.split_once("\n---\n").expect("the question is under ---");
        let value = |key: &str| head.lines().find_map(|line| line.strip_prefix(key)).map(str::trim);
        let tool = |call: &str| {
            let (name, args) = split_call(call).expect("a call");
            Tool::new(&name, "", &args.split(", ").collect::<Vec<_>>(), at_once(|_| Ok(String::new())))
        };
        let right = value("right:").expect("what is right").split(" | ").map(str::to_string).collect();
        Step { name, about: value("step:").expect("what it is").to_string(), call: value("call:").map(tool), line: value("line:").map(|most| most.parse().unwrap()), right, question: question.trim().to_string() }
    }

    fn is_right(&self, answer: &str) -> bool {
        let answer = answer.trim();
        if let Some(most) = self.line {
            let words: Vec<String> = answer.to_lowercase().split(|letter: char| !letter.is_alphanumeric() && letter != '_').flat_map(|word| [vec![word.to_string()], word.split('_').map(str::to_string).collect()].concat()).collect();
            let has = |right: &String| right.split(" & ").all(|word| words.iter().any(|one| one == word));
            return answer.lines().count() == 1 && answer.chars().count() <= most && self.right.iter().any(has);
        }
        let Some(tool) = &self.call else { return self.right.iter().any(|right| right.eq_ignore_ascii_case(bare(answer))) };
        let given = read(tool, answer);
        given.is_some() && self.right.iter().any(|right| read(tool, right) == given)
    }
}

/// The answer without the marks a model may put around one word.
fn bare(answer: &str) -> &str {
    answer.trim_matches(['`', '"', '*', '\'']).trim_end_matches('.')
}

/// What the tool would be given, by the engine's own reading of a call; none where it is no call of it.
fn read(tool: &Tool, answer: &str) -> Option<Vec<String>> {
    let (name, input) = split_call(answer.trim().trim_matches('`'))?;
    let parts = block::parts(&tool.input(&input), usize::MAX).ok()?;
    (name == tool.name && !tool.is_half_named(&input)).then(|| parts.into_iter().map(|part| part.text).collect())
}

#[test]
#[ignore = "asks the model on this machine, or the program that TRIAL_PROGRAM names"]
fn small_steps() {
    let set = |key: &str| std::env::var(key).ok();
    let program = set("TRIAL_PROGRAM").and_then(|line| line.split_whitespace().next().map(str::to_string));
    if let Some(name) = program.filter(|name| !is_on_the_path(name)) {
        println!("{name} is not on this computer: not tried");
        return;
    }
    let times: usize = set("TRIAL_TIMES").map_or(1, |times| times.parse().unwrap());
    let model = model_of(on_this_machine());
    println!("{:?}", model.about());
    for step in steps() {
        let answers: Vec<String> = (0..times).map(|_| pollster::block_on(model.ask(&step.question, None)).unwrap_or_else(|problem| format!("({problem})"))).collect();
        let right = answers.iter().filter(|answer| step.is_right(answer)).count();
        println!("{:<6} right {right} of {times}: {}", step.name, step.about);
        answers.iter().for_each(|answer| println!("         {} {answer:?}", if step.is_right(answer) { "+" } else { "-" }));
    }
}

fn is_on_the_path(name: &str) -> bool {
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).any(|folder| folder.join(name).is_file())
}

/// The judge itself, on answers that were made up.
#[test]
fn a_step_takes_what_is_right_however_it_is_marked_and_nothing_else() {
    let steps = steps();
    let is_right = |name: &str, answer: &str| steps.iter().find(|step| step.name == name).unwrap().is_right(answer);
    for (name, right, wrong) in [
        ("pick", vec!["terminal.run", "`terminal.run`\n"], vec!["files.open", "I would use terminal.run", "terminal.run or reply", ""]),
        ("fill", vec!["shifts.add(\"Lena Brandt\", \"2027-01-14\", \"09:00\", \"13:00\", \"north gate\")", "`shifts.add(name: Lena Brandt, day: 2027-01-14, from: 09:00, to: 13:00, place: north gate)`"], vec!["shifts.add(\"Lena Brandt\", \"2027-01-14\", \"09:00\", \"01:00\", \"north gate\")", "shifts.add(\"Lena Brandt\", \"2027-01-14\", \"09:00\", \"13:00\")", "Lena Brandt, 2027-01-14, 09:00, 13:00, north gate"]),
        ("mend", vec!["files.edit(\"notes/plan.md\", \"Tuesday\", \"Wednesday\")"], vec!["files.edit(\"notes/plan.md\" \"Tuesday\", \"Wednesday", "files.edit(\"notes/plan.md\", \"Wednesday\", \"Tuesday\")", "files.write(\"notes/plan.md\", \"Tuesday\", \"Wednesday\")"]),
        ("line", vec!["1 test failed: test_total.", "One test, test_total, failed (expected 42, got 41)."], vec!["test_total: expected 42, got 41", "1 test failed: test_empty", "1 test failed:\ntest_total", ""]),
        ("yes", vec!["yes", "Yes."], vec!["no", "yes, he keeps the keys of both"]),
        ("no", vec!["No", "**no**"], vec!["yes", ""]),
        ("value", vec!["418.60"], vec!["378.00", "418.6", "To pay 418.60"]),
        ("none", vec!["None.", "none"], vec!["555-0100", "0"]),
    ] {
        right.iter().for_each(|answer| assert!(is_right(name, answer), "{name}: {answer}"));
        wrong.iter().for_each(|answer| assert!(!is_right(name, answer), "{name}: {answer}"));
    }
    assert_eq!(steps.len(), 8, "each of them is tried here");
}
