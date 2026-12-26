//! hold.rs: a command that nobody is asked about, held to its folder by the system itself. It may write there and
//! nowhere else, reads nothing of the person's own but what a program needs to be built, and reaches no
//! other computer unless that was allowed.
//!
//! ```text
//!   Given.held ─► a Mac: sandbox-exec, with the rules below ─┐
//!                 Linux: bwrap, a view of the disk of its own ├─► /bin/sh -c 'PATH; command', without the person's shell files
//!                 neither is there ─► an error: whoever asked asks the person for each command instead
//! ```
//!
//! On Linux the view is read-only but for its folder: what is written elsewhere is refused, as on a Mac, and is not
//! written into the air. `~/.cache` takes what a program puts there and forgets it with the command; `/tmp` is the
//! folder for what is temporary, so the next command finds it again.
//!
//! What is opened to a command is named by whoever asks, and stands in a folder that no command writes in. A path below
//! one it may write in is never mounted or opened: by the next command it could be a link to anywhere.
//!
//! What it does not hold: a program may still be asked over a port of this computer to do something, and what is
//! read outside the home folder is not hidden. (The person's shell files are not read, since keys may stand there.)

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Deserialize;

/// What a held command may do beyond its own folder.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Held {
    /// Whole paths it may write in, beside its folder.
    pub writes: Vec<PathBuf>,
    /// How git keeps its folder is not for it to change: a hook or a setting put there would be run by whoever uses git
    /// there next, who is held to nothing.
    pub keeps_git: bool,
    /// Whether it may ask other computers, to fetch a package.
    pub network: bool,
    /// Whole paths it cannot read: the app's own state.
    pub closed: Vec<PathBuf>,
}

/// Of the home folder, what programs are built and found with. All else there is the person's. (Of a folder that many
/// programs keep things in, only what is known to hold packages: beside it lies what signs the person in somewhere.)
const FOR_BUILDING: [&str; 52] = [
    ".cargo", ".rustup", ".bun/bin", ".bun/install", ".nvm", ".volta", ".fnm", ".asdf", ".pyenv", ".rbenv", ".sdkman", ".deno/bin", ".local/bin", ".local/lib", ".local/share/fnm", ".local/share/pnpm", ".local/share/uv/python", ".local/share/uv/tools", ".local/share/mise/installs", ".local/share/mise/plugins", ".local/share/mise/shims", ".npm/_cacache", ".npm/_npx",
    ".cache/uv", ".cache/pip", ".cache/pnpm", ".cache/yarn", ".cache/deno", ".cache/go-build", ".cache/node", ".cache/node-gyp", ".cache/ms-playwright", ".cache/puppeteer", ".cache/typescript",
    "go/bin", "go/pkg", "Library/Caches/uv", "Library/Caches/pip", "Library/Caches/pnpm", "Library/Caches/Yarn", "Library/Caches/deno", "Library/Caches/go-build", "Library/Caches/node", "Library/Caches/node-gyp", "Library/Caches/ms-playwright", "Library/Caches/typescript", "Library/Caches/bun",
    "Library/Python", "Library/pnpm", "Library/Developer/CommandLineTools", "miniconda3", "anaconda3",
];
/// In those, what signs the person in somewhere.
const KEYS: [&str; 9] = [".cargo/credentials.toml", ".cargo/credentials", ".rustup/credentials", ".bun/install/global/.npmrc", ".asdf/.npmrc", ".volta/.npmrc", ".pyenv/.pypirc", "miniconda3/.condarc", "anaconda3/.condarc"];

/// It was seen to hold one. (Only a yes is kept: what stands in the way may be mended while this app runs.)
static HOLDS: AtomicBool = AtomicBool::new(false);

/// Tried anew: why this computer cannot hold one, in plain words; none where it can.
pub fn why_it_cannot_hold() -> Option<String> {
    let why = if cfg!(target_os = "macos") {
        let came = Command::new("/usr/bin/sandbox-exec").args(["-p", "(version 1)(allow default)", "/usr/bin/true"]).output();
        why_not("sandbox-exec", came, false)
    } else if cfg!(target_os = "linux") {
        // (All kinds of mounts that a held command has: one that this bwrap does not know is seen here.)
        let tried = ["--unshare-pid", "--unshare-ipc", "--cap-drop", "ALL", "--ro-bind", "/", "/", "--dev", "/dev", "--proc", "/proc", "--tmpfs", "/tmp", "--remount-ro", "/tmp", "true"];
        let is_restricted = std::fs::read_to_string("/proc/sys/kernel/apparmor_restrict_unprivileged_userns").is_ok_and(|set| set.trim() == "1");
        why_not("bwrap", Command::new("bwrap").args(tried).output(), is_restricted)
    } else {
        Some("on this system there is no program that dry knows for it.".to_string())
    };
    HOLDS.store(why.is_none(), Ordering::Relaxed);
    why
}

/// What a try of that program says. `is_restricted`: this system lets nobody make a view of the disk of their own but
/// for programs that have an AppArmor profile (Ubuntu since 23.10).
fn why_not(program: &str, came: std::io::Result<Output>, is_restricted: bool) -> Option<String> {
    match came {
        Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => Some(format!("the program {program} is not on this computer.")),
        Err(problem) => Some(format!("{program} could not be started: {problem}.")),
        Ok(came) if came.status.success() => None,
        Ok(came) => {
            let said = String::from_utf8_lossy(&came.stderr);
            let said: String = said.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("it says nothing").chars().take(200).collect();
            let profile = if is_restricted { " Only programs with an AppArmor profile may do that on this system, and it seems to have none." } else { "" };
            Some(format!("{program} is there, and the system refuses it ({said}).{profile}"))
        }
    }
}

/// Whether this bwrap can give what it mounts its rights (since 0.5): without, a closed folder looks empty.
fn knows_perms() -> bool {
    static KNOWS: OnceLock<bool> = OnceLock::new();
    *KNOWS.get_or_init(|| Command::new("bwrap").arg("--help").output().is_ok_and(|came| [came.stdout, came.stderr].iter().any(|said| String::from_utf8_lossy(said).contains("--perms"))))
}

/// The program that holds it and what stands before the shell's own words. `home`: the person's.
pub(super) fn held(held: &Held, folder: &Path, home: &Path) -> Result<Command, String> {
    if !HOLDS.load(Ordering::Relaxed)
        && let Some(why) = why_it_cannot_hold()
    {
        return Err(format!("this computer cannot hold a command to its folder: {why}"));
    }
    // (A rule is of real paths: `/tmp` is a link on a Mac.)
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    is_no_link(folder)?;
    let writes: Vec<PathBuf> = std::iter::once(folder).chain(held.writes.iter().map(PathBuf::as_path)).map(real).collect();
    let closed: Vec<PathBuf> = held.closed.iter().map(|path| real(path)).collect();
    let git = if held.keeps_git { writes.as_slice() } else { &[] };
    if cfg!(target_os = "linux") {
        gits_places(git)?;
    }
    if cfg!(target_os = "macos") {
        looked_up();
    }
    Ok(if cfg!(target_os = "macos") { on_a_mac(held.network, &writes, git, &closed, &real(home)) } else { on_linux(held.network, &writes, git, &closed, &real(home), knows_perms()) })
}

/// A folder that is to be opened to a command, and is a link by now, would open what it leads to.
pub(super) fn is_no_link(folder: &Path) -> Result<(), String> {
    let is_link = folder.symlink_metadata().is_ok_and(|is| is.is_symlink());
    if is_link { Err(format!("{}: this is a link, and a command is held to a folder", folder.display())) } else { Ok(()) }
}

/// The folder for what is temporary, where there is one beside those that are worked in: git keeps nothing there.
fn apart(writes: &[PathBuf]) -> Option<&PathBuf> {
    writes.last().filter(|_| writes.len() > 1)
}

/// On Linux only what is there can be closed. So git's place is made where there is none, empty: git takes it for none,
/// and no command can put there a repository of its own, or a link that the next one would have opened to it.
fn gits_places(git: &[PathBuf]) -> Result<(), String> {
    for place in git.iter().filter(|path| Some(*path) != apart(git)).map(|path| path.join(".git")) {
        match std::fs::create_dir(&place) {
            Err(problem) if problem.kind() != std::io::ErrorKind::AlreadyExists => return Err(format!("{}: {problem}", place.display())),
            _ => is_no_link(&place)?,
        }
    }
    Ok(())
}

/// A Mac's git, compiler and others only stand for the real ones: where those are is looked up, and kept in a file that
/// a held command may not write (it could name another program there, for the person's own shell to run). So it is
/// looked up once out here: else each held command does it again, and says each time that it could not keep it.
fn looked_up() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let said = |program: &str, word: &str| Command::new(program).arg(word).env_clear().stdin(std::process::Stdio::null()).output().is_ok_and(|came| came.status.success());
        // (Where there are none, to call one would ask the person to install them.)
        if said("/usr/bin/xcode-select", "-p") {
            for name in ["git", "python3", "cc", "c++", "make"] {
                said(&format!("/usr/bin/{name}"), "--version");
            }
        }
    });
}

/// The last rule that fits is the one that holds.
fn on_a_mac(network: bool, writes: &[PathBuf], git: &[PathBuf], closed: &[PathBuf], home: &Path) -> Command {
    let quoted = |path: &Path| format!("\"{}\"", path.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\""));
    let all = |paths: &mut dyn Iterator<Item = PathBuf>| paths.map(|path| format!(" (subpath {})", quoted(&path))).collect::<String>();
    let mut rules = String::from("(version 1)(allow default)");
    if !network {
        rules += "(deny network*)(allow network-bind (local ip \"localhost:*\"))(allow network-inbound (local ip \"localhost:*\"))(allow network-outbound (remote ip \"localhost:*\"))";
    }
    // (Behind a socket in the file system may be one that does anything it is asked, as Docker's: only names are looked up so.)
    rules += "(deny network-outbound (remote unix-socket))(allow network-outbound (literal \"/private/var/run/mDNSResponder\"))";
    // (What it would have another program do is not held: so it can ask none.)
    rules += "(deny appleevent-send)(deny lsopen)(deny job-creation)(deny process-exec* (literal \"/usr/bin/crontab\") (literal \"/usr/bin/at\"))";
    rules += "(deny mach-lookup (global-name \"com.apple.SecurityServer\") (global-name \"com.apple.securityd.xpc\") (global-name \"com.apple.pasteboard.1\"))";
    rules += &format!("(deny file-read* (subpath {}))(allow file-read-metadata (subpath {}))", quoted(home), quoted(home));
    rules += &format!("(allow file-read*{})", all(&mut FOR_BUILDING.iter().map(|name| home.join(name))));
    rules += &format!("(deny file-read*{})", all(&mut KEYS.iter().map(|name| home.join(name))));
    rules += &format!("(allow file-read*{})", all(&mut writes.iter().cloned()));
    rules += &format!("(deny file-write*)(allow file-write*{} (literal \"/dev/null\") (literal \"/dev/tty\") (literal \"/dev/dtracehelper\") (regex #\"^/dev/fd/\"))", all(&mut writes.iter().cloned()));
    // (The folder itself stays: with a link in its place the next command would be let in wherever that leads.)
    rules += &format!("(deny file-write-unlink{})", writes.iter().map(|path| format!(" (literal {})", quoted(path))).collect::<String>());
    if !git.is_empty() {
        // (Also where there is none yet, at any depth, and by another name first: to move one there writes this very path. What a program tries in its temporary folder is its own.)
        let plain = |path: &Path| path.to_string_lossy().chars().map(|letter| if letter.is_ascii_alphanumeric() || letter == '/' || !letter.is_ascii() { letter.to_string() } else { format!("[{letter}]") }).collect::<String>();
        rules += &format!("(deny file-write*{})", git.iter().map(|path| format!(" (regex #\"^{}/(.*/)?[.]git(/.*)?$\")", plain(path))).collect::<String>());
        rules += &format!("(allow file-write*{})", all(&mut git.last().iter().map(|path| path.join(super::shell::TEMPORARY))));
    }
    if !closed.is_empty() {
        rules += &format!("(deny file-read* file-write*{})", all(&mut closed.iter().cloned()));
    }
    rules += "(deny signal)(allow signal (target self))(allow signal (target pgrp))(allow signal (target children))";
    let mut command = Command::new("/usr/bin/sandbox-exec");
    command.args(["-p", &rules]);
    command
}

/// Mounts, one over the other: the last that holds a path is the one that counts.
fn on_linux(network: bool, writes: &[PathBuf], git: &[PathBuf], closed: &[PathBuf], home: &Path, has_perms: bool) -> Command {
    let mut command = Command::new("bwrap");
    command.args(["--die-with-parent", "--unshare-pid", "--unshare-ipc", "--cap-drop", "ALL", "--ro-bind", "/", "/", "--dev", "/dev", "--proc", "/proc"]);
    // Those that hold nothing, and take nothing once all has its place in them.
    let mut empty: Vec<&Path> = Vec::new();
    // (Another user's programs listen under these two, and would do what they are asked.)
    let run = Path::new("/run/user");
    if run.exists() {
        command.arg("--tmpfs").arg(run);
        empty.push(run);
    }
    // (Some programs look for no other place than /tmp. Where one of the folders is in there, it has to stay apart.)
    let tmp = Path::new("/tmp");
    let is_within = writes.iter().chain(closed).map(PathBuf::as_path).chain([home]).any(|path| path.starts_with(tmp));
    match apart(writes).filter(|_| !is_within) {
        Some(temporary) => drop(command.arg("--bind").arg(temporary).arg(tmp)),
        None => {
            command.arg("--tmpfs").arg(tmp);
            empty.push(tmp);
        }
    }
    command.arg("--tmpfs").arg(home);
    empty.push(home);
    // (What is no more there the next time is what a cache may be.)
    command.arg("--tmpfs").arg(home.join(".cache"));
    for path in FOR_BUILDING.iter().map(|name| home.join(name)).filter(|path| path.exists()) {
        command.arg("--ro-bind").arg(&path).arg(&path);
    }
    for path in KEYS.iter().map(|name| home.join(name)).filter(|path| path.exists()) {
        command.arg("--ro-bind").arg("/dev/null").arg(&path);
    }
    for path in writes {
        command.arg("--bind").arg(path).arg(path);
    }
    for path in git.iter().filter(|path| Some(*path) != apart(git)).map(|path| path.join(".git")) {
        command.arg("--ro-bind").arg(&path).arg(&path);
    }
    for path in closed.iter().filter(|path| path.exists()) {
        if has_perms {
            command.args(["--perms", "0000"]);
        }
        command.arg("--tmpfs").arg(path).arg("--remount-ro").arg(path);
    }
    // Now nothing more is put into these: a write there is refused, and does not only seem to be done. (One that is in
    // a folder it may write in is that folder's.)
    for path in empty.into_iter().filter(|path| !writes.iter().any(|folder| path.starts_with(folder))) {
        command.arg("--remount-ro").arg(path);
    }
    // (A network of its own would also keep the person's preview from its server: so only its name lookup goes. Said in the docs.)
    if !network && Path::new("/etc/resolv.conf").exists() {
        command.args(["--ro-bind", "/dev/null", "/etc/resolv.conf"]);
    }
    command
}

/// What can be seen of the view on any computer: which mount comes after which.
#[cfg(test)]
mod views {
    use super::*;
    use crate::scratch::Scratch;

    fn mounts(writes: &[PathBuf], closed: &[PathBuf], home: &Path, has_perms: bool) -> String {
        let words: Vec<String> = on_linux(false, writes, &[], closed, home, has_perms).get_args().map(|word| word.to_string_lossy().into_owned()).collect();
        words.join(" ").replace(" --", "\n--") + "\n"
    }

    #[test]
    fn on_linux_the_home_folder_and_a_closed_one_take_nothing_once_the_folders_are_in_their_places() {
        let home = Path::new("/home/dry-test");
        let (folder, closed) = (home.join("shop"), PathBuf::from("/"));
        let view = mounts(std::slice::from_ref(&folder), &[closed], home, true);
        let at = |line: &str| view.find(&format!("{line}\n")).unwrap_or_else(|| panic!("{line}: {view}"));
        assert!(at("--tmpfs /home/dry-test") < at("--bind /home/dry-test/shop /home/dry-test/shop"));
        assert!(at("--bind /home/dry-test/shop /home/dry-test/shop") < at("--remount-ro /home/dry-test"));
        assert!(at("--perms 0000") < at("--tmpfs /") && at("--tmpfs /") < at("--remount-ro /"));
        // Its caches still take something, and `/tmp` is no place of its own that nobody finds again.
        assert!(at("--tmpfs /home/dry-test") < at("--tmpfs /home/dry-test/.cache") && !view.contains("--remount-ro /home/dry-test/.cache"));
        assert!(!mounts(std::slice::from_ref(&folder), &[], home, false).contains("--perms"), "an older bwrap knows no rights");
        // (Of a home folder that it may write in nothing is closed.)
        assert!(!mounts(&[home.to_path_buf()], &[], home, true).contains("--remount-ro /home/dry-test\n"));
    }

    #[test]
    fn what_is_temporary_is_found_again_by_the_next_command() {
        let (home, copy) = (Path::new("/home/dry-test"), Path::new("/home/dry-test/shop.copies/w1"));
        let view = mounts(&[copy.join("own"), copy.join("tmp")], &[], home, true);
        assert!(view.contains(&format!("--bind {}/tmp /tmp\n", copy.display())) && !view.contains("--remount-ro /tmp\n"), "{view}");
        // Where there is no folder for it alone, or one of them is in there, it holds nothing.
        for writes in [vec![copy.join("own")], vec!["/tmp/own".into(), "/tmp/tmp".into()]] {
            let view = mounts(&writes, &[], home, true);
            assert!(view.contains("--tmpfs /tmp\n") && view.contains("--remount-ro /tmp\n"), "{view}");
        }
    }

    /// What a command can put a link in the place of would open to the next one whatever that link leads to.
    #[test]
    fn nothing_is_mounted_that_a_command_could_have_replaced() {
        let scratch = Scratch::new("hold-mounts");
        let writes = ["own", "tmp"].map(|name| scratch.path.join(name));
        writes.iter().for_each(|path| std::fs::create_dir_all(path).unwrap());
        gits_places(&writes).unwrap();
        assert!(writes[0].join(".git").is_dir() && !writes[1].join(".git").exists());
        let words: Vec<PathBuf> = on_linux(false, &writes, &writes, &[], Path::new("/home/dry-test"), true).get_args().map(PathBuf::from).collect();
        let below = |path: &&PathBuf| writes.iter().any(|folder| path.starts_with(folder) && *path != folder);
        // (Git's place is closed in each view from the first on, so no command ever replaced it.)
        assert_eq!(words.iter().filter(below).collect::<Vec<_>>(), [&writes[0].join(".git"); 2], "{words:?}");
        std::fs::remove_dir(writes[0].join(".git")).unwrap();
        std::os::unix::fs::symlink(&writes[1], writes[0].join(".git")).unwrap();
        assert!(gits_places(&writes).unwrap_err().contains("this is a link"));
    }

    #[test]
    fn why_a_computer_holds_nothing_is_said_in_plain_words() {
        let says = |command: &str, is_restricted| why_not("bwrap", Command::new("/bin/sh").args(["-c", command]).output(), is_restricted);
        assert_eq!(says("true", true), None);
        let why = says("echo 'bwrap: setting up uid map: Permission denied' >&2; exit 1", true).unwrap();
        assert!(why.starts_with("bwrap is there, and the system refuses it (bwrap: setting up uid map: Permission denied). Only programs with an AppArmor profile"), "{why}");
        assert!(!says("exit 1", false).unwrap().contains("AppArmor"));
        assert_eq!(why_not("bwrap", Command::new("/no/such/bwrap").output(), true).unwrap(), "the program bwrap is not on this computer.");
    }
}

/// On a Linux that can hold one. (Where it cannot, nothing is tried, and that is written.)
#[cfg(all(test, target_os = "linux"))]
mod on_linux {
    use super::*;
    use crate::computer::shell::{Shell, ended, has_ended, started};
    use crate::scratch::Scratch;

    #[test]
    fn a_held_command_is_refused_what_it_would_write_elsewhere_and_what_is_closed() {
        if let Some(why) = why_it_cannot_hold() {
            eprintln!("not tried: {why}");
            return;
        }
        let scratch = Scratch::new("hold-linux");
        let (folder, closed) = (scratch.path.join("in"), scratch.path.join("state"));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::create_dir_all(&closed).unwrap();
        std::fs::write(closed.join("key"), "secret").unwrap();
        let said = |command: &str| {
            let held = Held { closed: vec![closed.clone()], ..Held::default() };
            let shell = Shell { program: "/bin/sh".into(), path: "/usr/bin:/bin".into(), held: Some(held) };
            let (mut child, tail) = started(&mut shell.in_folder(command, &folder).unwrap()).unwrap();
            while !has_ended(&child) {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            (ended(&mut child), tail.closed())
        };
        for command in ["echo x > ~/dry-held-test", "echo x > ../b.txt", "mkdir ~/dry-held-test", "echo x > ../state/new", "echo x > /etc/dry-held-test"] {
            let (code, words) = said(command);
            assert!(code != Some(0) && (words.contains("Read-only file system") || words.contains("ermission denied")), "{command}: {words}");
        }
        let (code, words) = said("ls ../state");
        assert!(!words.contains("key") && (!knows_perms() || code != Some(0) && words.contains("ermission denied")), "{words}");
        let (code, words) = said("echo one > a.txt && cat a.txt && echo x > $TMPDIR/x && mkdir -p ~/.cache/dry-test && echo x > ~/.cache/dry-test/x && echo well");
        assert_eq!((code, words.as_str()), (Some(0), "one\nwell\n"));
        assert_eq!(said("cat $TMPDIR/x").1, "x\n", "the next command finds it again");
        assert!(folder.join("a.txt").exists() && !scratch.path.join("b.txt").exists());
    }

    /// Links in the place of all that is its own to write lead the next command nowhere it could not go before. (In a home
    /// folder of the test's own, outside `/tmp`, where a mission's is.)
    #[test]
    fn a_link_that_one_command_left_opens_nothing_to_the_next() {
        if let Some(why) = why_it_cannot_hold() {
            eprintln!("not tried: {why}");
            return;
        }
        let Some(theirs) = std::env::var_os("DRY_TEST_HOLD").map(PathBuf::from) else {
            eprintln!("not tried: DRY_TEST_HOLD names no folder outside /tmp to try it in");
            return;
        };
        let (home, copy) = (theirs.join("home"), theirs.join("home/shop.copies/w1"));
        let writes = [copy.join("own"), copy.join("tmp")];
        writes.iter().chain([&home.join(".ssh")]).for_each(|path| std::fs::create_dir_all(path).unwrap());
        std::fs::write(home.join(".ssh/key"), "secret").unwrap();
        let said = |command: &str| {
            let to = Held { writes: writes.to_vec(), keeps_git: true, ..Held::default() };
            std::fs::create_dir_all(writes[1].join(".tmp")).map_err(|problem| problem.to_string())?;
            let came = held(&to, &writes[0], &home)?.args(["/bin/sh", "-c", command]).current_dir(&writes[0]).env("TMPDIR", writes[1].join(".tmp")).output().unwrap();
            Ok::<_, String>((came.status.success(), String::from_utf8_lossy(&[came.stdout, came.stderr].concat()).into_owned()))
        };
        let key = home.join(".ssh/key");
        assert!(said("echo kept > /tmp/kept; cat ../tmp/kept").unwrap().1 == "kept\n" && said("cat /tmp/kept").unwrap().1 == "kept\n");
        for link in ["rm -rf $TMPDIR; ln -s ../../../.ssh $TMPDIR", &format!("rm -rf $TMPDIR; ln -s {} $TMPDIR", key.parent().unwrap().display()), "rm -rf ../tmp/.git; ln -s ../../.. ../tmp/.git", "rm -rf .git; ln -s ../../.. .git", "rm -rf ../tmp; ln -s ../../.ssh ../tmp", "rm -rf ../own; ln -s ../../.ssh ../own"] {
            let _ = said(link);
            for next in [format!("cat {}", key.display()), "cat /tmp/key; echo changed > /tmp/key; echo added > /tmp/added".into(), "cat /tmp/.tmp/key $TMPDIR/key .git/.ssh/key".into()] {
                let words = said(&next).map_or_else(|why| why, |(_, words)| words);
                assert!(!words.contains("secret"), "{link}, then {next}: {words}");
            }
            assert_eq!((std::fs::read_to_string(&key).unwrap().as_str(), std::fs::read_dir(home.join(".ssh")).unwrap().count()), ("secret", 1), "{link}");
            let _ = std::fs::remove_file(writes[1].join(".tmp")); // for the next: a link, or nothing
        }
        assert!(!said("mkdir .git/hooks").unwrap().0 && !said("mv .git old").unwrap().0, "git's place is closed, also where there was none");
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use crate::computer::shell::{Shell, ended, has_ended, started};
    use crate::scratch::Scratch;

    /// What a held command says and how it ends, in `in/` of the scratch, with `state/` closed to it.
    fn said(scratch: &Scratch, command: &str, network: bool) -> (Option<i32>, String) {
        let (folder, closed) = (scratch.path.join("in"), scratch.path.join("state"));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::create_dir_all(&closed).unwrap();
        std::fs::write(closed.join("key"), "secret").unwrap();
        let shell = Shell { program: "/bin/sh".into(), path: "/usr/bin:/bin:/usr/sbin:/sbin".into(), held: Some(Held { closed: vec![closed], network, ..Held::default() }) };
        let (mut child, tail) = started(&mut shell.in_folder(command, &folder).unwrap()).unwrap();
        while !has_ended(&child) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        (ended(&mut child), tail.closed())
    }

    #[test]
    fn a_held_command_writes_in_its_folder_and_in_no_other() {
        let scratch = Scratch::new("hold-writes");
        assert_eq!(said(&scratch, "echo one > a.txt && cat a.txt && echo > $TMPDIR/x", false), (Some(0), "one\n".into()));
        for command in ["echo x > ../b.txt", "echo x > /tmp/dry-held-test", "touch ~/dry-held-test", "ln -s .. up; echo x > up/b.txt", "python3 -c \"open('../b.txt','w')\""] {
            let (code, words) = said(&scratch, command, true);
            assert!(code != Some(0) && words.contains("not permitted"), "{command}: {words}");
        }
        assert!(!scratch.path.join("b.txt").exists());
        let (code, words) = said(&scratch, "git init -q && git add -A && git -c user.name=dry -c user.email=dry@localhost commit -qm one && git log --format=%s", false);
        assert_eq!((code, words.as_str()), (Some(0), "one\n"), "git works there, though it may not read the person's settings");
    }

    /// Else the next command would be let in wherever that link leads.
    #[test]
    fn a_held_command_puts_no_link_in_the_place_of_a_folder_it_may_write_in() {
        let scratch = Scratch::new("hold-links");
        let [folder, temporary, theirs] = ["in", "tmp", "theirs"].map(|name| scratch.path.join(name));
        [&folder, &temporary, &theirs].iter().for_each(|path| std::fs::create_dir_all(path).unwrap());
        std::fs::write(theirs.join("key"), "secret").unwrap();
        let shell = Shell { program: "/bin/sh".into(), path: "/usr/bin:/bin".into(), held: Some(Held { writes: vec![folder.clone(), temporary.clone()], closed: vec![theirs.clone()], ..Held::default() }) };
        let said = |command: &str| {
            let (mut child, tail) = started(&mut shell.in_folder(command, &folder)?)?;
            while !has_ended(&child) {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Ok::<_, String>((ended(&mut child), tail.closed()))
        };
        let swaps = "python3 -c \"import ctypes,os,sys; os.symlink('../theirs','l'); sys.exit(ctypes.CDLL(None).renamex_np(b'l', b'../tmp', 2) and 1)\"";
        for command in ["mv ../tmp old && ln -s ../theirs ../tmp", "rm -rf ../tmp; ln -s ../theirs ../tmp", "cd ..; mv in tmp/old; ln -s theirs in", "ln -s ../theirs l; mv -fh l ../tmp", swaps] {
            let (code, words) = said(command).unwrap();
            assert!(code != Some(0) || !temporary.is_symlink(), "{command}: {words}");
            assert!(!temporary.is_symlink() && !folder.is_symlink() && folder.is_dir() && temporary.is_dir(), "{command}: {words}");
            let _ = std::fs::remove_file(folder.join("l"));
        }
        assert_eq!(said("echo x > ../tmp/a && mkdir -p $TMPDIR && touch . ../tmp && echo well").unwrap(), (Some(0), "well\n".into()), "what is in them is its own still");
        // One that is there from before opens nothing.
        std::fs::remove_dir_all(&temporary).unwrap();
        std::os::unix::fs::symlink(&theirs, &temporary).unwrap();
        assert!(said("true").unwrap_err().contains("this is a link") && std::fs::read_dir(&theirs).unwrap().count() == 1);
    }

    #[test]
    fn who_works_for_a_mission_puts_nothing_where_git_would_run_it() {
        let scratch = Scratch::new("hold-git");
        let folder = scratch.path.join("in");
        std::fs::create_dir_all(&folder).unwrap();
        let said = |command: &str| {
            let shell = Shell { program: "/bin/sh".into(), path: "/usr/bin:/bin".into(), held: Some(Held { keeps_git: true, ..Held::default() }) };
            let (mut child, tail) = started(&mut shell.in_folder(command, &folder).unwrap()).unwrap();
            while !has_ended(&child) {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            (ended(&mut child), tail.closed())
        };
        let refused = |commands: &[&str]| for command in commands {
            let (code, words) = said(command);
            assert!(code != Some(0) && words.contains("not permitted"), "{command}: {words}");
        };
        refused(&["mkdir .git", "mkdir g && echo x > g/config && mv g .git", "mkdir -p sub/.git"]);
        assert!(Command::new("git").arg("-C").arg(&folder).args(["init", "-q"]).status().unwrap().success());
        refused(&["echo x > .git/hooks/post-commit", "echo x >> .git/config", "echo ../g > .git/commondir", "mv .git old"]);
        assert_eq!(said("echo one > a.txt; git status --short; mkdir $TMPDIR/try && cd $TMPDIR/try && git init -q && echo tried"), (Some(0), "?? a.txt\n?? g/\ntried\n".into()));
    }

    /// (In a home folder of the test's own: nobody's real keys are asked for.)
    #[test]
    fn it_reads_the_packages_of_the_home_folder_and_no_key_beside_them() {
        let scratch = Scratch::new("hold-keys");
        let (home, folder) = (scratch.path.join("home"), scratch.path.join("in"));
        std::fs::create_dir_all(&folder).unwrap();
        let puts = |path: &str| {
            std::fs::create_dir_all(home.join(path).parent().unwrap()).unwrap();
            std::fs::write(home.join(path), "it stands here").unwrap();
        };
        let reads = |path: &str| {
            puts(path);
            let mut command = held(&Held::default(), &folder, &home).unwrap();
            let came = command.arg("/bin/cat").arg(home.join(path)).output().unwrap();
            String::from_utf8_lossy(&came.stdout).contains("it stands here")
        };
        for package in [".cargo/registry/a", ".cache/uv/a", ".local/share/uv/python/a", "Library/Caches/pip/a", ".npm/_cacache/a", "go/pkg/a"] {
            assert!(reads(package), "{package}");
        }
        for key in [".cache/huggingface/token", ".cache/other/key", ".local/share/uv/credentials/a", ".cargo/credentials.toml", "Library/Caches/some.app/key", ".npm/_logs/a", ".npmrc", "miniconda3/.condarc", ".ssh/a"] {
            assert!(!reads(key), "{key}");
        }
    }

    #[test]
    fn it_reads_neither_the_apps_state_nor_the_persons_files_and_signals_no_program_of_theirs() {
        let scratch = Scratch::new("hold-reads");
        let mut theirs = Command::new("sleep").arg("60").spawn().unwrap();
        for command in ["cat ../state/key", "ls ~", "ls ~/Documents", "ls ~/.ssh", &format!("kill {}", theirs.id())] {
            let (code, words) = said(&scratch, command, true);
            assert!(code != Some(0) && words.contains("not permitted") && !words.contains("secret"), "{command}: {words}");
        }
        assert!(theirs.try_wait().unwrap().is_none(), "it still runs");
        theirs.kill().unwrap();
        theirs.wait().unwrap();
        // What it began itself, it may end.
        assert_eq!(said(&scratch, "sleep 50 & kill $! && echo ended", false).1, "ended\n");
    }

    #[test]
    fn it_reaches_this_computer_and_no_other_unless_that_was_allowed_and_can_have_no_other_program_work_for_it() {
        let scratch = Scratch::new("hold-network");
        let serves = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = serves.local_addr().unwrap().port();
        assert_eq!(said(&scratch, &format!("nc -z 127.0.0.1 {port} && echo there"), false).0, Some(0));
        // (A number no name has to be looked up for: an address kept for examples, so nobody is asked.)
        let reaches = "python3 -c \"import socket; s = socket.socket(); s.settimeout(0.3); s.connect(('192.0.2.1', 9))\"";
        let (_, held) = said(&scratch, reaches, false);
        assert!(held.contains("not permitted"), "{held}");
        assert!(!said(&scratch, reaches, true).1.contains("not permitted"), "it was allowed, and only nobody is there");
        let (code, words) = said(&scratch, "crontab -l", false);
        assert!(code != Some(0) && words.contains("not permitted"), "{words}");
    }
}
