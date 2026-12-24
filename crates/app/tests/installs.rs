//! `dry --check-installs` as a person runs it: the program itself, started
//! in a folder of its own, with no window. A real Linux machine in a
//! hidden web view of the system's, with its network on, fetches python3
//! from Alpine's own mirror through the app's relay, is stopped, is
//! started again with no network, and still has it; what it may not reach
//! is refused and counted; its disk is deleted at the end.
//!
//! ```text
//!   dry --check-installs ──► apk add python3 ──► 42
//!                            example.com, this Mac, an address, another port ──► refused, counted
//!                            stopped, started again on its disk, no network ──► 42
//!                            its disk deleted ──► "DONE", exit code 0
//! ```
//!
//! Run by hand, since it needs the network (about 16 MB from
//! dl-cdn.alpinelinux.org, into the machine), a Mac whose web view has
//! what the kernel needs (macOS 27), and the kernel's files in the project:
//!
//!   cargo test -p dry --test installs -- --ignored --nocapture
//!
//! The program ends by itself; should it hang, it is ended here after five
//! minutes.

// A Mac's only: nowhere else has the app a web view to keep machines in.
#![cfg(target_os = "macos")]

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The program built for this test run.
const DRY: &str = env!("CARGO_BIN_EXE_dry");

#[test]
#[ignore = "a real Linux machine fetches a package from Alpine's mirror: run by hand, with --ignored"]
fn a_linux_machine_installs_a_package_and_still_has_it_after_a_stop_and_a_start() {
    let folder = std::env::temp_dir().join(format!("dry-installs-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let mut check = Command::new(DRY).envs(dry_agent::shell::of_a_test()).arg("--check-installs").current_dir(&folder).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let began = Instant::now();
    // (`try_wait`: whether it has ended, without waiting for it.)
    while check.try_wait().unwrap().is_none() {
        if began.elapsed() > Duration::from_secs(300) {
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
        "its machine is up, on a new disk",
        "    reached dl-cdn.alpinelinux.org: ",
        "    refused example.com: 1 times",
        "    refused 192.168.1.1: 1 times",
        "    refused 1.1.1.1: 1 times",
        "    refused dl-cdn.alpinelinux.org:8080: 1 times",
        "This host has no tool named allow_machine_network",
        "started again on its disk, and python3 answered",
        "with its network off it reached nothing, and the app was asked for nothing",
        "its disk is deleted",
        "DONE: every step did what it should",
    ] {
        assert!(said.contains(line), "not said: {line}\n{said}");
    }
    // Python answered 42 twice: once after it was fetched, once after the stop and the start.
    assert_eq!(said.matches("    | 42").count(), 2, "{said}");
    // It kept nothing in the folder it was started in.
    assert!(!folder.join("state").exists());
}
