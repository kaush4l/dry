//! `dry --check-senses`, as a person runs it: in an empty folder, with nothing asked of them.
#![cfg(target_os = "macos")]

use std::process::Command;

#[test]
fn the_check_says_what_each_sense_can_do_and_a_voice_makes_sound_nobody_hears() {
    let folder = std::env::temp_dir().join(format!("dry-senses-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let ran = Command::new(env!("CARGO_BIN_EXE_dry")).envs(dry_agent::shell::of_a_test()).arg("--check-senses").current_dir(&folder).output().unwrap();
    let said = String::from_utf8_lossy(&ran.stdout).to_string();
    let kept = std::fs::read_dir(&folder).unwrap().count();
    std::fs::remove_dir_all(&folder).unwrap();
    assert!(ran.status.success(), "{said}");
    // A program built by cargo is no app, so macOS would end it if it asked.
    assert!(said.contains("listener (en-US): not here: The app runs outside an app folder"), "{said}");
    assert!(said.contains("speaker: ready"), "{said}");
    // The same words at three speeds: each faster than the one before.
    let lasts: Vec<f32> = said.lines().filter_map(|line| line.trim().strip_prefix("at ")?.split_once(": ")?.1.strip_suffix(" s of sound")?.parse().ok()).collect();
    assert_eq!(lasts.len(), 3, "{said}");
    assert!(lasts[0] > lasts[1] * 1.2 && lasts[1] > lasts[2] * 1.6, "{said}");
    assert_eq!(kept, 0, "it keeps nothing");
}
