//! programs.rs: the programs on this computer that think: which there are, whether each is ready, and whether the
//! person said yes to it. What one is asked with is in its file (`models/fm/model.md`), and nothing of it here.
//!
//! What runs one for an answer is `engine::inference::program`; nothing here gives a program a prompt.

use std::path::{Path, PathBuf};
use std::sync::{Once, OnceLock};

use dry_core::engine::Endpoint;
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
use dry_core::engine::{Program, split};

/// Where programs are besides the PATH, which is short for an app opened from the Finder: `~` is the home folder.
const FOLDERS: [&str; 6] = ["/usr/bin", "/usr/local/bin", "/opt/homebrew/bin", "~/.local/bin", "~/.cargo/bin", "~/bin"];

pub use engine::inference::program::CAN_BE_RUN;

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
    find_in(name, std::env::split_paths(&path).chain(usual)).or_else(|| find_in(name, from_the_shell().iter().cloned()))
}

static OF_THE_SHELL: OnceLock<Vec<PathBuf>> = OnceLock::new();

/// The folders where the person's own shell looks for programs: asked of it once, and only when one was not
/// found otherwise. That takes seconds, so nobody waits here: until it has answered there are none.
fn from_the_shell() -> &'static [PathBuf] {
    static ASKS: Once = Once::new();
    ASKS.call_once(|| {
        #[cfg(not(any(target_family = "wasm", target_os = "ios")))]
        std::thread::spawn(|| OF_THE_SHELL.get_or_init(asked_of_the_shell));
    });
    OF_THE_SHELL.get().map(Vec::as_slice).unwrap_or_default()
}

#[cfg(all(unix, not(target_os = "ios"), not(test)))]
fn asked_of_the_shell() -> Vec<PathBuf> {
    // (Started from a terminal, the app has the shell's PATH already.)
    let shell = std::env::var("SHELL").ok().filter(|_| std::env::var_os("TERM").is_none());
    shell.map(|shell| asked_of(&shell)).unwrap_or_default()
}
#[cfg(all(not(target_family = "wasm"), any(not(unix), test), not(target_os = "ios")))]
fn asked_of_the_shell() -> Vec<PathBuf> {
    Vec::new()
}

/// What one shell says. One that has not answered after a few seconds is not waited for.
#[cfg(all(unix, not(target_os = "ios")))]
fn asked_of(shell: &str) -> Vec<PathBuf> {
    use std::io::Read as _;
    use std::os::unix::process::CommandExt as _;
    use std::process::{Command, Stdio};
    /// Around the answer: the person's own files may write something too.
    const MARK: &str = "<dry-path>";
    let mut command = Command::new(shell);
    command.args(["-l", "-i", "-c", &format!("printf '%s' \"{MARK}$PATH{MARK}\"")]).stdin(Stdio::null()).stderr(Stdio::null());
    // (A group of its own: it may not take the terminal that the app was started from.)
    let Ok(mut asked) = command.stdout(Stdio::piped()).process_group(0).spawn() else { return Vec::new() };
    let (tell, told) = std::sync::mpsc::channel();
    let output = asked.stdout.take();
    std::thread::spawn(move || {
        let mut said = Vec::new();
        let _ = output.map(|mut output| output.read_to_end(&mut said));
        tell.send(said)
    });
    let said = told.recv_timeout(std::time::Duration::from_secs(4)).unwrap_or_default();
    let _ = asked.kill();
    let _ = asked.wait();
    let said = String::from_utf8_lossy(&said).into_owned();
    said.split(MARK).nth(1).map(|path| std::env::split_paths(path).collect()).unwrap_or_default()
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

/// Whether it says that it is ready: its file names what to ask and how the line begins that says so. The exit code is not
/// used. One whose file names nothing to ask is taken to be.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub fn is_ready(program: &Program, file: &Path) -> bool {
    if program.check.is_empty() {
        return true;
    }
    let said = std::process::Command::new(file).args(split(&program.check)).stdin(std::process::Stdio::null()).output();
    // (More may stand after it on that line: `✓ system (the model's own name)`.)
    let is_it = |line: &str| line.trim().strip_prefix(&program.check_says).is_some_and(|more| more.is_empty() || more.starts_with(char::is_whitespace));
    said.is_ok_and(|said| String::from_utf8_lossy(&said.stdout).lines().any(is_it))
}

/// Those of the app's that can think for an agent, are on this computer and ready. It starts them to ask, so off the page's thread.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub fn there() -> Vec<&'static Endpoint> {
    let is_there = |preset: &&'static Endpoint| preset.program.as_ref().is_some_and(|program| find(&program.file).is_some_and(|file| is_ready(program, &file)));
    if dry_core::models::presets().iter().filter_map(|preset| preset.program.as_ref()).any(|program| find(&program.file).is_none()) {
        OF_THE_SHELL.get_or_init(asked_of_the_shell);
    }
    dry_core::models::presets().iter().filter(|preset| !preset.only_steps).filter(is_there).collect()
}
/// Every program the app knows, there or not, for a paired device to pick from.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub fn known() -> Vec<(&'static Endpoint, dry_core::remote::Thinker)> {
    let ready = there();
    let presets = dry_core::models::presets().iter().filter(|preset| !preset.only_steps && preset.program.is_some());
    // (Asked at once: each may take a second.)
    std::thread::scope(|scope| {
        let ready = &ready;
        let asked: Vec<_> = presets.map(|preset| scope.spawn(move || (preset, said_of(preset, ready.iter().any(|one| one.name == preset.name))))).collect();
        asked.into_iter().filter_map(|one| one.join().ok()).collect()
    })
}

/// What a short command of a program writes, and whether it ended well; none when it takes too long. With `reads`
/// false its words are not even taken: who is signed in is not this app's to know.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
fn answered(file: &Path, given: &[String], reads: bool) -> Option<(String, bool)> {
    use std::io::Read as _;
    use std::process::{Command, Stdio};
    let out = if reads { Stdio::piped() } else { Stdio::null() };
    let mut child = Command::new(file).args(given).stdin(Stdio::null()).stdout(out).stderr(Stdio::null()).spawn().ok()?;
    let since = std::time::Instant::now();
    let ended = loop {
        match child.try_wait() {
            Ok(Some(ended)) => break ended,
            Ok(None) if since.elapsed() < std::time::Duration::from_secs(8) => std::thread::sleep(std::time::Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    let mut said = String::new();
    // (A little is enough: it is one line that is read.)
    let _ = child.stdout.take().map(|out| out.take(4_096).read_to_string(&mut said));
    Some((said, ended.success()))
}

/// What one says of itself.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
fn said_of(preset: &Endpoint, is_ready: bool) -> dry_core::remote::Thinker {
    let program = preset.program.clone().unwrap_or_default();
    let file = find(&program.file).filter(|_| is_ready);
    let asked = |given: &str, reads: bool| file.as_ref().filter(|_| !given.is_empty()).and_then(|file| answered(file, &split(given), reads));
    let version = asked(&program.version, true).map(|(said, _)| said.lines().next().unwrap_or_default().trim().chars().take(60).collect()).unwrap_or_default();
    dry_core::remote::Thinker { picked: false, name: preset.name.clone(), line: program.line(), there: is_ready, version, signed_in: asked(&program.signed_in, false).map(|(_, well)| well), agreed: false, holds: preset.holds, sees_pictures: preset.sees_pictures }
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
    fn a_shell_says_where_it_looks_whatever_else_it_writes() {
        let folder = std::env::temp_dir().join(format!("dry-shell-{}", std::process::id()));
        let shell = stand_in(&folder, "shell", "echo 'Welcome back'\nPATH='/one:/a b/two'\neval \"$4\"");
        assert_eq!(asked_of(&shell.to_string_lossy()), [PathBuf::from("/one"), PathBuf::from("/a b/two")]);
        assert_eq!(asked_of("/no/such/shell"), [PathBuf::new(); 0]);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_program_is_found_by_its_file_and_is_ready_by_its_line_whatever_it_ends_with() {
        let folder = std::env::temp_dir().join(format!("dry-programs-{}", std::process::id()));
        let file = stand_in(&folder, "thinks", "echo '  ✗ other  (not here)'\necho '  ✓ system (Its Name 3)'\nexit 1");
        std::fs::write(folder.join("words"), "no program").unwrap();
        let in_it = |name: &str| find_in(name, std::iter::once(folder.clone()));
        assert_eq!(in_it("thinks"), Some(file.clone()));
        assert_eq!((in_it("words"), in_it("../thinks"), in_it("")), (None, None, None));
        let asks = |says: &str| Program { file: "thinks".into(), check: "models".into(), check_says: says.into(), ..Program::default() };
        assert!(is_ready(&asks("✓ system"), &file) && !is_ready(&asks("✓ other"), &file) && !is_ready(&asks("✓ sys"), &file));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
