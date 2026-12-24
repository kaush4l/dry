//! speed.rs: one small job of an agent, timed in both places it can work in (`sessions/work.rs`): 200
//! files written, a Python program that adds ten million numbers, and a small suite of tests.
//!
//! Each step goes the way an agent's does: the same JSON to `act`, in the sandbox through the machine's
//! page, on this computer through `crate::computer`, in a folder of the system's temporary one. The
//! middle one of three rounds is told, so what is only slow the first time is not; the sum has one round,
//! for in the sandbox it takes about a minute.

use std::time::Instant;

use serde_json::{Value, json};

const FILES: usize = 200;
const ADDS: &str = "total = 0\nfor number in range(10_000_000):\n    total += number\nprint(total)\n";
const TESTS: &str = "import unittest\n\n\nclass Sums(unittest.TestCase):\n    pass\n\n\ndef made(number):\n    return lambda self: self.assertEqual(sum(range(number)), number * (number - 1) // 2)\n\n\nfor number in range(40):\n    setattr(Sums, f'test_{number}', made(number))\n";

/// Does the acts of a place: what is done, and what it is given.
pub type Does<'a> = &'a dyn Fn(&str, &str) -> Result<String, String>;

/// The job in the folder `folder` of a place: each step's name, and its milliseconds.
pub fn job(folder: &str, does: Does) -> Result<Vec<(&'static str, f64)>, String> {
    let act = |what: &str, mut given: Value| {
        given["folder"] = json!(folder);
        let came: Value = serde_json::from_str(&does(what, &given.to_string())?).map_err(|problem| problem.to_string())?;
        if came["failed"] == false { Ok(came["words"].as_str().unwrap_or_default().to_string()) } else { Err(format!("{what}: {came}")) }
    };
    let holds = |words: String, wanted: &str| if words.contains(wanted) { Ok(()) } else { Err(format!("{words:?} has no {wanted}")) };
    act("write", json!({ "path": "adds.py", "text": ADDS }))?;
    act("write", json!({ "path": "test_sums.py", "text": TESTS }))?;
    let files = || (0..FILES).try_for_each(|number| act("write", json!({ "path": format!("many/{number}.txt"), "text": format!("file {number}\n") })).map(drop));
    let run = |command: &str, wanted: &str| holds(act("run", json!({ "command": command }))?, wanted);
    let steps: [(&str, usize, &dyn Fn() -> Result<(), String>); 4] = [
        ("write 200 files", 3, &files),
        ("run `true`", 3, &|| run("true", "[exit 0]")),
        ("add ten million numbers in Python", 1, &|| run("python3 adds.py", "49999995000000")),
        ("python3 -m unittest, 40 tests", 3, &|| run("python3 -m unittest", "OK")),
    ];
    let timed = steps.map(|(name, times, step)| {
        let took = middle(times, step)?;
        println!("{folder}: {name}, {took:.0} ms");
        Ok((name, took))
    });
    timed.into_iter().collect()
}

/// The milliseconds of the middle round.
fn middle(times: usize, step: &dyn Fn() -> Result<(), String>) -> Result<f64, String> {
    let mut rounds = Vec::new();
    for _ in 0..times {
        let began = Instant::now();
        step()?;
        rounds.push(began.elapsed().as_secs_f64() * 1000.0);
    }
    rounds.sort_by(f64::total_cmp);
    Ok(rounds[times / 2])
}

/// The same job on this computer, in a folder made for it and removed again.
pub fn on_this_computer() -> Result<Vec<(&'static str, f64)>, String> {
    let home = std::env::temp_dir().join(format!("dry-speed-{}", std::process::id()));
    let written = home.to_string_lossy().into_owned();
    let does = |what: &str, given: &str| pollster::block_on(crate::host::on_this_computer(&written, None, what, given));
    let came = job(&format!("{written}/dev/tries"), &does);
    let _ = std::fs::remove_dir_all(&home); // the system empties its own folder in the end
    came
}

/// Both, a line for each step.
pub fn told(sandbox: &[(&'static str, f64)], computer: &[(&'static str, f64)]) -> String {
    let line = |((step, there), (_, here)): (&(&str, f64), &(&str, f64))| format!("{step}: this computer {here:.0} ms, sandbox {there:.0} ms ({:.1} times)", there / here);
    sandbox.iter().zip(computer).map(line).collect::<Vec<_>>().join("\n")
}
