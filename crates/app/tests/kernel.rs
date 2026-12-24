//! `dry --check-kernel` as a person runs it: the program itself, started
//! in a folder of its own, with no window. It starts real Linux machines
//! in a hidden web view of the system's, and takes a few seconds.
//!
//! ```text
//!   dry --check-kernel ──► two machines, a shell in each, typed into and read back;
//!                          one stopped, a size changed, a tool run, a shell left,
//!                          and a third started after the web view was let go of ──► "DONE", exit code 0
//! ```
//!
//! Run by hand, since it needs a Mac whose web view has what the kernel
//! needs (macOS 27), and the kernel's files in the project:
//!
//!   cargo test -p dry --test kernel -- --ignored --nocapture
//!
//! The program ends by itself, and the system ends the web view's
//! processes with it; should it hang, it is ended here after two minutes.

// A Mac's only: nowhere else has the app a web view to keep machines in.
#![cfg(target_os = "macos")]

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The program built for this test run.
const DRY: &str = env!("CARGO_BIN_EXE_dry");

#[test]
#[ignore = "starts real Linux machines in a hidden web view: run by hand, with --ignored"]
fn a_linux_machine_runs_inside_the_program_with_no_window() {
    let folder = std::env::temp_dir().join(format!("dry-kernel-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let mut check = Command::new(DRY).envs(dry_agent::shell::of_a_test()).arg("--check-kernel").current_dir(&folder).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let began = Instant::now();
    // (`try_wait`: whether it has ended, without waiting for it.)
    while check.try_wait().unwrap().is_none() {
        if began.elapsed() > Duration::from_secs(120) {
            let _ = check.kill();
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let ended = check.wait_with_output().unwrap();
    let (said, errors) = (String::from_utf8_lossy(&ended.stdout), String::from_utf8_lossy(&ended.stderr));
    println!("{said}{errors}");
    let _ = std::fs::remove_dir_all(&folder);
    assert_eq!(ended.status.code(), Some(0), "{said}{errors}");
    for line in [
        "t-1: its screen shows it-is-42 and Linux",
        "    | it-is-42",
        "    | Linux aarch64",
        "kernels: t-1 (",
        "t-1 stopped; kernels: t-2 (",
        "stty size says 30 100",
        "stty size says 43 132",
        "t-2: exit 7 typed; its document says it ended with exit code 7",
        "kernels: none",
        "t-3: asked for with no web view left; its screen shows again-42",
        "t-3 stopped; kernels: none",
        "DONE: every step did what it should",
    ] {
        assert!(said.contains(line), "not said: {line}\n{said}");
    }
    // It kept nothing in the folder it was started in.
    assert!(!folder.join("state").exists());
}
