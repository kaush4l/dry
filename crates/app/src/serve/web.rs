//! Web: where the app's page for phones is, on this machine. The server
//! answers it from one folder (`dry_server::static_files`), to anyone who
//! can reach the server; this file says which folder that is, and refuses
//! one that must never be it.
//!
//! ```text
//!   DRY_WEB=dist ──────────────► that folder, as it is              (for building the page)
//!   else web/ beside the program the build made with it, when it is whole    (scripts/page.sh)
//!   else state/web/current/ ───► the build `dry web fetch` put there, when it is whole
//!   else ──────────────────────► none: `/` says "dry web fetch", and nothing else is served
//! ```
//!
//! | asked in this order | the folder | when |
//! |---------------------|------------|------|
//! | the environment variable `DRY_WEB` | the folder it names | it holds an `index.html`, and has nothing to do with the state folder |
//! | the build beside the program | `web/`, in the program's own folder | as the fetched one: it is of the same code as the program, so it goes first |
//! | the fetched build   | `state/web/current/` | `web.json` in it reads, and every file it lists is kept (`web_build::complete`) |
//! | neither             | none       | |
//!
//! `DRY_WEB` set to something that cannot be used is not passed over for
//! the fetched build: none is served, and `web_client` says why, so a
//! mistake in it is seen.
//!
//! The state folder is never the folder, and neither is one that holds it
//! or lies inside it: every plain file under the folder is sent to whoever
//! asks, and the state folder holds the server's key, its devices and the
//! host's own token. `DRY_WEB=.` in the folder the app runs from would be
//! exactly that. The one folder inside the state that is ever served is
//! `state/web/current`, which this app filled itself, file by checked file
//! (`web_fetch.rs`).
//!
//! `from` decides from what it is given and what is on disk, and changes
//! nothing; the host asks it at every look (`Serving::keep_up`), so a
//! build fetched while the server listens is served from the next request.

use std::path::{Path, PathBuf};

use dry_server::static_files::{INDEX, found};
use dry_server::web_build::{self, Build, mebibytes};

/// The environment variable that names a folder to serve as it is.
pub const NAMED_BY: &str = "DRY_WEB";

/// Where a fetched build is kept, under the state folder.
pub const KEPT_IN: &str = "web";

/// The build in use, in `KEPT_IN`.
pub const CURRENT: &str = "current";

/// The build made with the program, in the program's own folder.
pub const BESIDE: &str = "web";

/// Where the page for phones comes from now.
#[derive(Clone, Debug, PartialEq)]
pub enum From {
    /// The folder `DRY_WEB` names, served as it is.
    Named { folder: PathBuf },
    /// The build made with this program, of the same code.
    Beside { folder: PathBuf, build: Build },
    /// The build fetched into the state folder.
    Fetched { folder: PathBuf, build: Build },
    /// Nowhere, and why.
    Nowhere { why: String },
}

impl From {
    /// The folder the server is given; `None`: it serves no file.
    pub fn folder(&self) -> Option<PathBuf> {
        match self {
            From::Named { folder } | From::Beside { folder, .. } | From::Fetched { folder, .. } => Some(folder.clone()),
            From::Nowhere { .. } => None,
        }
    }
}

/// `state/web/current`: where the fetched build in use is.
pub fn current(state: &Path) -> PathBuf {
    state.join(KEPT_IN).join(CURRENT)
}

/// What `DRY_WEB` is set to, when it is set to anything.
pub fn named() -> Option<String> {
    std::env::var(NAMED_BY).ok().filter(|named| !named.trim().is_empty())
}

/// Where the page for phones comes from, for the state folder `state` and
/// what `DRY_WEB` is set to (`named`).
pub fn from(state: &Path, named: Option<&str>) -> From {
    let beside = std::env::current_exe().ok().and_then(|program| Some(program.parent()?.join(BESIDE)));
    from_these(state, named, beside.as_deref())
}

fn from_these(state: &Path, named: Option<&str>, beside: Option<&Path>) -> From {
    if let Some(named) = named {
        return match usable(state, Path::new(named)) {
            Ok(folder) => From::Named { folder },
            Err(why) => From::Nowhere { why: format!("{NAMED_BY} names {named}, {why}") },
        };
    }
    // (One that is half there, or in reach of the state, is passed over: the build fetched before is a whole one.)
    if let Some((folder, build)) = beside.filter(|folder| is_apart(state, folder)).and_then(|folder| Some((folder, web_build::complete(folder).ok()?))) {
        return From::Beside { folder: folder.to_path_buf(), build };
    }
    let folder = current(state);
    if !folder.exists() {
        return From::Nowhere { why: "it was never fetched".to_string() };
    }
    match web_build::complete(&folder) {
        Ok(build) => From::Fetched { folder, build },
        Err(why) => From::Nowhere { why: format!("the fetched build is not whole ({why})") },
    }
}

/// The real place of a folder `DRY_WEB` names, when it may be served: it
/// is a folder, it holds a page, and it is not the state folder, does not
/// hold it and is not inside it.
fn usable(state: &Path, named: &Path) -> Result<PathBuf, String> {
    let folder = std::fs::canonicalize(named).map_err(|_| "which is not there".to_string())?;
    if !folder.is_dir() {
        return Err("which is no folder".to_string());
    }
    if !is_apart(state, &folder) {
        return Err("which holds this app's state or is inside it: every file of the folder would be sent to anyone who asks, so none is".to_string());
    }
    if found(&folder, INDEX).is_none() {
        return Err(format!("which holds no {INDEX}"));
    }
    Ok(folder)
}

/// Whether nothing of the state folder is under `folder`, nor the other way round.
fn is_apart(state: &Path, folder: &Path) -> bool {
    // (Where the state folder really is; while it is not made yet, where
    // it would be.)
    let state = std::fs::canonicalize(state).or_else(|_| std::path::absolute(state));
    let folder = std::fs::canonicalize(folder);
    matches!((state, folder), (Ok(state), Ok(folder)) if !folder.starts_with(&state) && !state.starts_with(&folder))
}

/// What `web_client` says: which page is in use, its version and size, or
/// why none is.
pub fn said(state: &Path, named: Option<&str>) -> String {
    match from(state, named) {
        From::Named { folder } => {
            let about = match web_build::complete(&folder) {
                Ok(build) => format!("version {}, {}", build.version, build.said()),
                Err(_) => {
                    let (bytes, files) = weighed(&folder);
                    format!("{} in {files} file{}, as they are; its version is not known (it has no {} that reads)", mebibytes(bytes), if files == 1 { "" } else { "s" }, web_build::LIST)
                }
            };
            format!("The page for phones is served from {} ({NAMED_BY}): {about}.", folder.display())
        }
        From::Beside { folder, build } => format!("The page for phones is the build made with this program, in {}: version {}, {}.", folder.display(), build.version, build.said()),
        From::Fetched { folder, build } => {
            let kept: u64 = build.files.iter().filter_map(|file| std::fs::metadata(folder.join(web_build::kept_as(&file.path))).ok()).map(|about| about.len()).sum();
            format!("The page for phones is the build fetched into {}: version {}, {} ({} as kept, packed).", folder.display(), build.version, build.said(), mebibytes(kept))
        }
        From::Nowhere { why } => format!("No page for phones is served: {why}. A phone that scans the QR picture is told so. Fetch it once: dry web fetch"),
    }
}

/// The bytes and the count of the plain files under `folder` that are not
/// hidden: what a folder served as it is could send.
fn weighed(folder: &Path) -> (u64, usize) {
    let Ok(entries) = std::fs::read_dir(folder) else { return (0, 0) };
    let (mut bytes, mut files) = (0, 0);
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        // (`file_type` does not follow a link, so a link to a folder above
        // cannot send the walk round for ever.)
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => {
                let (more, others) = weighed(&entry.path());
                bytes += more;
                files += others;
            }
            Ok(kind) if kind.is_file() => {
                bytes += entry.metadata().map(|about| about.len()).unwrap_or(0);
                files += 1;
            }
            _ => {}
        }
    }
    (bytes, files)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::fs;

    /// A folder of one test's own, under the system's temporary one: the
    /// app's folder, with `state/` in it.
    pub(crate) struct Scratch {
        pub folder: PathBuf,
    }

    impl Scratch {
        pub(crate) fn new(name: &str) -> Scratch {
            let folder = std::env::temp_dir().join(format!("dry-web-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(folder.join("state/server")).unwrap();
            fs::write(folder.join("state/host.json"), "{\"token\":\"secret\"}").unwrap();
            Scratch { folder }
        }

        pub(crate) fn state(&self) -> PathBuf {
            self.folder.join("state")
        }

        /// A folder with a page in it, beside the state folder.
        fn page_in(&self, name: &str) -> PathBuf {
            let folder = self.folder.join(name);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join(INDEX), "<!DOCTYPE html><title>dry</title>").unwrap();
            folder
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.folder);
        }
    }

    /// Keep a whole build of one page in `folder`, as a fetch leaves it.
    pub(crate) fn keep_a_build(folder: &Path, page: &[u8]) {
        fs::create_dir_all(folder).unwrap();
        fs::write(folder.join("index.html.gz"), web_build::packed(page).unwrap()).unwrap();
        let list = serde_json::json!({ "version": "0.1.0", "protocol": dry_core::remote::PROTOCOL, "files": [{ "path": "index.html", "size": page.len(), "sha256": web_build::sha256(page) }] });
        fs::write(folder.join(web_build::LIST), list.to_string()).unwrap();
    }

    #[test]
    fn with_nothing_named_and_nothing_fetched_no_page_is_served_and_the_words_say_what_to_do() {
        let scratch = Scratch::new("none");
        assert_eq!(from(&scratch.state(), None), From::Nowhere { why: "it was never fetched".into() });
        assert_eq!(from(&scratch.state(), None).folder(), None);
        assert_eq!(said(&scratch.state(), None), "No page for phones is served: it was never fetched. A phone that scans the QR picture is told so. Fetch it once: dry web fetch");
    }

    #[test]
    fn a_fetched_build_is_served_only_when_it_is_whole() {
        let scratch = Scratch::new("fetched");
        let folder = current(&scratch.state());
        assert_eq!(folder, scratch.state().join("web/current"));
        // Half of one: its list, and not its file.
        fs::create_dir_all(&folder).unwrap();
        keep_a_build(&folder, b"<!DOCTYPE html>");
        fs::remove_file(folder.join("index.html.gz")).unwrap();
        let From::Nowhere { why } = from(&scratch.state(), None) else { panic!("half a build is served") };
        assert!(why.starts_with("the fetched build is not whole (") && why.contains("lists index.html, which is not kept there"), "{why}");
        // Whole.
        keep_a_build(&folder, b"<!DOCTYPE html>");
        let From::Fetched { folder: served, build } = from(&scratch.state(), None) else { panic!("a whole build is not served") };
        assert_eq!((served, build.version.as_str(), build.files.len()), (folder.clone(), "0.1.0", 1));
        let words = said(&scratch.state(), None);
        assert!(words.starts_with("The page for phones is the build fetched into ") && words.contains("web/current: version 0.1.0, 0.0 MiB in 1 file ("), "{words}");
    }

    #[test]
    fn the_build_made_with_the_program_goes_before_the_fetched_one_when_it_is_whole() {
        let scratch = Scratch::new("beside");
        keep_a_build(&current(&scratch.state()), b"<!DOCTYPE html>old");
        let beside = scratch.folder.join("program").join(BESIDE);
        let now = || from_these(&scratch.state(), None, Some(&beside));
        assert!(matches!(now(), From::Fetched { .. }), "none is beside it");
        keep_a_build(&beside, b"<!DOCTYPE html>new");
        assert!(matches!(now(), From::Beside { folder, .. } if folder == beside));
        fs::remove_file(beside.join("index.html.gz")).unwrap();
        assert!(matches!(now(), From::Fetched { .. }), "half of one is not served");
        // (A program that is run from the folder of its own state.)
        keep_a_build(&scratch.state().join(BESIDE), b"<!DOCTYPE html>");
        assert!(matches!(from_these(&scratch.state(), None, Some(&scratch.state().join(BESIDE))), From::Fetched { .. }));
    }

    #[test]
    fn a_named_folder_comes_first_and_is_served_as_it_is() {
        let scratch = Scratch::new("named");
        keep_a_build(&current(&scratch.state()), b"<!DOCTYPE html>");
        let dist = scratch.page_in("dist");
        let named = dist.to_string_lossy().to_string();
        let From::Named { folder } = from(&scratch.state(), Some(&named)) else { panic!("the named folder is not served") };
        assert_eq!(folder, fs::canonicalize(&dist).unwrap());
        let words = said(&scratch.state(), Some(&named));
        assert!(words.contains("(DRY_WEB): 0.0 MiB in 1 file, as they are; its version is not known (it has no web.json that reads)."), "{words}");
        // With a list of its own, its version is said.
        let listed = scratch.folder.join("listed");
        keep_a_build(&listed, b"<!DOCTYPE html>");
        assert!(said(&scratch.state(), Some(&listed.to_string_lossy())).ends_with("(DRY_WEB): version 0.1.0, 0.0 MiB in 1 file."));
    }

    #[test]
    fn a_named_folder_that_cannot_be_used_serves_nothing_and_says_why() {
        let scratch = Scratch::new("unusable");
        // A fetched build is there, and is not fallen back to.
        keep_a_build(&current(&scratch.state()), b"<!DOCTYPE html>");
        fs::create_dir_all(scratch.folder.join("empty")).unwrap();
        fs::write(scratch.folder.join("file"), "x").unwrap();
        for (named, why) in [("nowhere", "which is not there"), ("empty", "which holds no index.html"), ("file", "which is no folder")] {
            let named = scratch.folder.join(named).to_string_lossy().to_string();
            assert_eq!(from(&scratch.state(), Some(&named)), From::Nowhere { why: format!("DRY_WEB names {named}, {why}") });
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_state_folder_is_never_the_folder_nor_one_that_holds_it_or_is_inside_it() {
        let scratch = Scratch::new("state");
        // Each of these holds a page, so only the rule refuses it.
        fs::write(scratch.folder.join(INDEX), "<!DOCTYPE html>").unwrap();
        fs::write(scratch.state().join(INDEX), "<!DOCTYPE html>").unwrap();
        fs::write(scratch.state().join("server").join(INDEX), "<!DOCTYPE html>").unwrap();
        keep_a_build(&current(&scratch.state()), b"<!DOCTYPE html>");
        // A link to the state folder is the state folder.
        std::os::unix::fs::symlink(scratch.state(), scratch.folder.join("linked")).unwrap();
        for named in [scratch.state(), scratch.folder.clone(), scratch.state().join("server"), current(&scratch.state()), scratch.folder.join("linked"), scratch.folder.join("state/../state"), PathBuf::from("/")] {
            let named = named.to_string_lossy().to_string();
            let From::Nowhere { why } = from(&scratch.state(), Some(&named)) else { panic!("{named} is served, with the app's state in reach") };
            assert!(why.contains("holds this app's state or is inside it"), "{named}: {why}");
        }
        // A folder beside it is fine.
        let beside = scratch.page_in("dist").to_string_lossy().to_string();
        assert!(matches!(from(&scratch.state(), Some(&beside)), From::Named { .. }));
    }
}
