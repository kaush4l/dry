//! programs.rs: the programs on this computer that think: which there are, whether each is ready, and whether the
//! person said yes to it. What one is asked with is in its file (`models/fm/model.md`), and nothing of it here.
//!
//! What runs one for an answer is `chat::program`; nothing here gives a program a prompt.

use std::path::{Path, PathBuf};

use dry_core::engine::Endpoint;
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
use dry_core::engine::{Program, split};

/// Where programs are besides the PATH, which is short for an app opened from the Finder: `~` is the home folder.
const FOLDERS: [&str; 6] = ["/usr/bin", "/usr/local/bin", "/opt/homebrew/bin", "~/.local/bin", "~/.cargo/bin", "~/bin"];

/// Whether programs can be run where the app is: not in a page, nor on a phone.
pub const CAN_BE_RUN: bool = cfg!(not(any(target_family = "wasm", target_os = "ios")));

/// The file of a program, by its name: never an alias of a shell's.
pub fn find(name: &str) -> Option<PathBuf> {
    if !CAN_BE_RUN {
        return None;
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let usual = FOLDERS.iter().filter_map(|folder| match folder.strip_prefix("~/") {
        Some(inside) => home.as_ref().map(|home| home.join(inside)),
        None => Some(PathBuf::from(folder)),
    });
    let path = std::env::var_os("PATH").unwrap_or_default();
    find_in(name, std::env::split_paths(&path).chain(usual))
}

fn find_in(name: &str, folders: impl Iterator<Item = PathBuf>) -> Option<PathBuf> {
    let is_a_name = !name.is_empty() && Path::new(name).components().count() == 1;
    folders.filter(|_| is_a_name).map(|folder| folder.join(name)).find(|file| is_a_program(file))
}

#[cfg(unix)]
fn is_a_program(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    file.metadata().is_ok_and(|about| about.is_file() && about.permissions().mode() & 0o111 != 0)
}
#[cfg(not(unix))]
fn is_a_program(file: &Path) -> bool {
    file.is_file()
}

/// Whether it says that it is ready: its file names what to ask and the line that says so. The exit code is not
/// used. One whose file names nothing to ask is taken to be.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub fn is_ready(program: &Program, file: &Path) -> bool {
    if program.check.is_empty() {
        return true;
    }
    let said = std::process::Command::new(file).args(split(&program.check)).stdin(std::process::Stdio::null()).output();
    said.is_ok_and(|said| String::from_utf8_lossy(&said.stdout).lines().any(|line| line.trim() == program.check_says))
}

/// Those of the app's that are on this computer and ready. It starts them to ask, so off the page's thread.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub fn there() -> Vec<&'static Endpoint> {
    let is_there = |preset: &&'static Endpoint| preset.program.as_ref().is_some_and(|program| find(&program.file).is_some_and(|file| is_ready(program, &file)));
    dry_core::models::presets().iter().filter(is_there).collect()
}
#[cfg(any(target_family = "wasm", target_os = "ios"))]
pub fn there() -> Vec<&'static Endpoint> {
    Vec::new()
}

#[cfg(all(test, unix, not(target_os = "ios")))]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;

    fn stand_in(folder: &Path, name: &str, script: &str) -> PathBuf {
        std::fs::create_dir_all(folder).unwrap();
        let file = folder.join(name);
        std::fs::write(&file, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        file
    }

    #[test]
    fn a_program_is_found_by_its_file_and_is_ready_by_its_line_whatever_it_ends_with() {
        let folder = std::env::temp_dir().join(format!("dry-programs-{}", std::process::id()));
        let file = stand_in(&folder, "thinks", "echo '✗ other'\necho '✓ system'\nexit 1");
        std::fs::write(folder.join("words"), "no program").unwrap();
        let in_it = |name: &str| find_in(name, std::iter::once(folder.clone()));
        assert_eq!(in_it("thinks"), Some(file.clone()));
        assert_eq!((in_it("words"), in_it("../thinks"), in_it("")), (None, None, None));
        let asks = |says: &str| Program { file: "thinks".into(), check: "models".into(), check_says: says.into(), ..Program::default() };
        assert!(is_ready(&asks("✓ system"), &file) && !is_ready(&asks("✓ other"), &file));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
