//! What `scripts/check-targets.sh` says of itself: its table and its exit
//! code, with programs of the test's own in place of cargo, rustc and
//! xcrun, so nothing is compiled and no simulator is turned on.
//!
//! ```text
//!   exit 0   every target asked for was tried, and nothing failed
//!   exit 1   something failed (a test filter that matched nothing, too)
//!   exit 3   nothing failed, and something was not tried
//! ```

// (Bash, and a phone starts no program.)
#![cfg(all(unix, not(target_os = "ios")))]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Every test of a cargo that finds three to run.
const THREE_PASS: &str = "echo 'test result: ok. 3 passed; 0 failed'";

/// A compiler that has every target: it names a folder that is there.
const HAS_EVERY_TARGET: &str = "echo /";

/// The one iPhone there is, turned off.
const PHONE: &str = "AAAAAAAA-0000-4000-8000-AAAAAAAAAAAA";

/// A copy of the script in a folder of its own, with the programs it calls.
struct Checked {
    folder: PathBuf,
}

/// How the script ended, the lines of its table, and all it said.
struct Said {
    code: i32,
    table: String,
    all: String,
}

impl Checked {
    fn new(test: &str) -> Checked {
        let folder = std::env::temp_dir().join(format!("dry-check-targets-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("scripts")).unwrap();
        fs::create_dir_all(folder.join("programs")).unwrap();
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/check-targets.sh");
        fs::copy(script, folder.join("scripts/check-targets.sh")).unwrap();
        let checked = Checked { folder };
        checked.program("cargo", THREE_PASS);
        checked.program("rustc", HAS_EVERY_TARGET);
        checked.program("arch", "exit 0");
        checked.program("zig", "exit 0");
        checked.phones("exit 0");
        checked
    }

    /// Put a program the script calls in place: these lines of shell.
    fn program(&self, name: &str, lines: &str) {
        let file = self.folder.join("programs").join(name);
        fs::write(&file, format!("#!/bin/sh\n{lines}\n")).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// The simulators: one iPhone, off, which `turned_on` turns on. Every
    /// ask is kept in the file `asked`.
    fn phones(&self, turned_on: &str) {
        let asked = self.folder.join("asked");
        let lines = format!(
            "echo \"$*\" >> '{}'\ncase \"$*\" in\n  *booted*) ;;\n  *available*) echo '    iPhone 17 ({PHONE}) (Shutdown)' ;;\n  *bootstatus*) {turned_on} ;;\nesac",
            asked.display()
        );
        self.program("xcrun", &lines);
    }

    fn run(&self, targets: &[&str]) -> Said {
        let path = format!("{}:/usr/bin:/bin:/usr/sbin:/sbin", self.folder.join("programs").display());
        let ran = Command::new("bash").arg(self.folder.join("scripts/check-targets.sh")).args(targets).env("PATH", path).stdin(Stdio::null()).output().unwrap();
        let said = String::from_utf8_lossy(&ran.stdout).to_string();
        let table = said.split_once("\n\n").map(|(_, table)| table.to_string()).unwrap_or_default();
        Said { code: ran.status.code().unwrap(), table, all: format!("{said}{}", String::from_utf8_lossy(&ran.stderr)) }
    }

    /// Every ask made of the simulators.
    fn asked_of_the_phones(&self) -> String {
        fs::read_to_string(self.folder.join("asked")).unwrap_or_default()
    }
}

impl Drop for Checked {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn when_every_target_was_tried_and_passes_the_script_ends_well() {
    let checked = Checked::new("good");
    let said = checked.run(&["mac-arm64", "mac-x64", "browser", "wasi", "simulator", "iphone", "linux-x64", "linux-arm64", "windows", "android"]);
    assert_eq!(said.code, 0, "{}", said.all);
    assert!(said.table.contains("3 passed") && !said.all.contains("not tried"), "{}", said.all);
}

#[test]
fn a_target_that_is_not_installed_was_not_tried_and_the_script_does_not_end_well() {
    let checked = Checked::new("absent");
    checked.program("rustc", "echo /no/such/folder");
    for target in ["mac-x64", "browser", "wasi", "simulator", "iphone", "linux-x64", "linux-arm64", "windows", "android"] {
        let said = checked.run(&[target]);
        assert_eq!(said.code, 3, "{target}: {}", said.all);
        assert!(said.table.contains("not tried"), "{target}: {}", said.all);
        assert!(said.all.contains(&format!("Not everything was tried: {target}.")), "{target}: {}", said.all);
    }
}

#[test]
fn a_target_whose_c_compiler_is_missing_was_not_tried() {
    let checked = Checked::new("no-zig");
    fs::remove_file(checked.folder.join("programs/zig")).unwrap();
    let said = checked.run(&["windows"]);
    assert_eq!(said.code, 3, "{}", said.all);
    assert!(said.table.contains("not tried (zig is not installed)"), "{}", said.all);
}

#[test]
fn tests_that_cannot_run_here_were_not_tried_though_the_target_compiles() {
    let checked = Checked::new("no-phone");
    checked.phones("exit 1");
    checked.program("arch", "exit 1");
    let said = checked.run(&["mac-x64", "simulator"]);
    assert_eq!(said.code, 3, "{}", said.all);
    assert!(said.all.contains("Not everything was tried: mac-x64 simulator."), "{}", said.all);
}

#[test]
fn a_test_filter_that_matches_nothing_is_a_failure() {
    let checked = Checked::new("nothing-ran");
    checked.program("cargo", "echo 'test result: ok. 0 passed; 0 failed; 9 filtered out'");
    for target in ["mac-arm64", "mac-x64", "browser", "wasi", "simulator"] {
        let said = checked.run(&[target]);
        assert_eq!(said.code, 1, "{target}: {}", said.all);
        assert!(said.table.contains("NO (no test ran"), "{target}: {}", said.all);
    }
}

#[test]
fn no_cell_says_yes_when_nothing_compiles() {
    let checked = Checked::new("broken");
    checked.program("cargo", "echo 'error: broken' >&2; exit 101");
    for target in ["mac-arm64", "mac-x64", "browser", "wasi", "simulator", "iphone", "linux-x64", "windows"] {
        let said = checked.run(&[target]);
        assert_eq!(said.code, 1, "{target}: {}", said.all);
        // The table's last line is the target's: its cells after the name.
        let row = said.table.lines().last().unwrap();
        assert!(row.starts_with(target) && !row.contains("yes"), "{target}: {row}");
        // At least what is compiled and what is tested, or compiled twice.
        assert!(row.matches("NO (").count() >= 2, "{target}: {row}");
    }
}

#[test]
fn a_simulator_turned_on_is_turned_off_again_even_when_it_did_not_come_up() {
    let turned_off = format!("simctl shutdown {PHONE}");
    let checked = Checked::new("comes-up");
    checked.run(&["simulator"]);
    assert!(checked.asked_of_the_phones().contains(&turned_off), "{}", checked.asked_of_the_phones());

    let checked = Checked::new("stays-down");
    checked.phones("exit 1");
    checked.run(&["simulator"]);
    assert!(checked.asked_of_the_phones().contains(&turned_off), "{}", checked.asked_of_the_phones());
}
