//! A build of the app's page for a browser, as it is listed, checked and
//! kept on this machine. The Mac app cannot carry the page (the two
//! together are over what a download may weigh), so it is fetched once from
//! the published site, by the app (`serve/web_fetch.rs` there does the
//! fetching; everything that decides is here, and reaches no network).
//!
//! ```text
//!   the published site                      this machine
//!   web.json ───────► Build::read ──► the list; refused unless it speaks this server's protocol,
//!                                     every path is clean (`static_files::clean`, the one path rule),
//!                                     and the page is at most 40 MiB, its Linux machine as much again
//!   each file ──────► checked(listed, bytes) ──► its size and SHA-256 are the listed ones, or it is not kept
//!                     packed(bytes) ──► <folder>/<path>.gz
//!   all of them in ─► <folder>/web.json, written last ──► complete(folder): the list, and every file it names is there
//! ```
//!
//! `web.json`, which the published site carries beside its `index.html`
//! (`scripts/web-list.sh` writes it, in the Pages build):
//!
//! ```json
//! { "version": "0.1.0", "protocol": 1,
//!   "files": [ { "path": "index.html", "size": 11133, "sha256": "…64 hex characters…" } ],
//!   "machine": [ { "path": "unkernel/tools.js", "size": 53139, "sha256": "…" } ] }
//! ```
//!
//! | field      | is |
//! |------------|----|
//! | `version`  | the app's version the page was built from |
//! | `protocol` | the protocol the page speaks to a server (`dry_core::remote::PROTOCOL`): a page that speaks another could not talk to this one |
//! | `files`    | every file of the page: its path from the page's folder, its size in bytes, the SHA-256 of its bytes |
//! | `machine`  | the same, for the files of the Linux machine an agent of the page runs its commands in (`unkernel/`), but for Bun's disk, which is larger than all else together. A list of its own, so that an app from before it still takes the page; none in a list from before it |
//!
//! A field this version does not know is passed over, so the list may grow.
//!
//! What the hashes are worth: `web.json` and the files come from the same
//! site over the same TLS, so the hashes prove no more about who wrote the
//! build than the connection does. They make sure the build kept is whole
//! and is the one listed: a file cut short, changed on the way, or left
//! from another build is refused, and a half-fetched build is never served.
//!
//! A kept build is checked when it is fetched. After that it is the
//! person's own state folder, as the server's key and devices are:
//! `complete` asks only that the list reads and every file it names is
//! there.

use crate::static_files::{PACKED, clean};
use dry_core::remote::PROTOCOL;
use ring::digest::{SHA256, digest};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::Path;

/// The name of the list, on the site and in a kept build.
pub const LIST: &str = "web.json";

/// The most bytes a build may list, all the page's files together: 40 MiB,
/// and all its Linux machine's as much again. The app's page is 24 MiB and
/// its machine 27; a list that says more is not this app's.
pub const MOST_BYTES: u64 = 40 * 1024 * 1024;

/// The most files a build may list.
pub const MOST_FILES: usize = 256;

/// The most bytes of `web.json` itself that are read.
pub const MOST_LIST: u64 = 256 * 1024;

/// A build, as its `web.json` lists it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Build {
    pub version: String,
    pub protocol: u32,
    pub files: Vec<Listed>,
    /// The files of the Linux machine: none in a list from before it had them.
    #[serde(default)]
    pub machine: Vec<Listed>,
}

/// One file of a build.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Listed {
    /// From the page's folder, with `/` between its parts: `index.html`,
    /// `snippets/a/inline0.js`.
    pub path: String,
    /// Its bytes, unpacked.
    pub size: u64,
    /// The SHA-256 of those bytes: 64 lowercase hex characters.
    pub sha256: String,
}

impl Build {
    /// The build a `web.json` lists, or why it is refused, in a sentence.
    /// Refused before any file is fetched: a list that does not read, one
    /// for another protocol, a path that is not clean, a file listed twice,
    /// no page, a hash that is none, too many files or bytes.
    pub fn read(text: &str) -> Result<Build, String> {
        let build: Build = serde_json::from_str(text).map_err(|problem| format!("{LIST} does not read: {problem}."))?;
        if build.protocol != PROTOCOL {
            return Err(format!("{LIST}: this page speaks protocol {} to a server, and this app's server speaks {PROTOCOL}: nothing is fetched. Update the app, or fetch again once the site is built anew.", build.protocol));
        }
        let plain = |letter: char| letter.is_ascii_alphanumeric() || matches!(letter, '.' | '-' | '+' | '_');
        if build.version.is_empty() || build.version.len() > 40 || !build.version.chars().all(plain) {
            return Err(format!("{LIST}: its version is not written as one (digits, letters, and . - + _)."));
        }
        if build.every().count() > MOST_FILES {
            return Err(format!("{LIST} lists {} files, and at most {MOST_FILES} are fetched.", build.every().count()));
        }
        let mut seen: Vec<String> = Vec::new();
        for file in build.every() {
            // (`{:?}`: the path in quotes, with anything odd in it escaped,
            // so a list cannot write to the terminal that prints this.)
            if clean(&file.path).is_none() {
                return Err(format!("{LIST}: {:?} is not a path this app keeps: letters, digits, . - _ and / only, nothing absolute, no part empty or starting with a dot. Nothing is fetched.", file.path));
            }
            if file.path == LIST {
                return Err(format!("{LIST} lists itself: nothing is fetched."));
            }
            // A disk may take `A.js` for `a.js`: the two would be one file.
            let name = file.path.to_ascii_lowercase();
            let twice = seen.iter().any(|other| *other == name || *other == format!("{name}{PACKED}") || name == format!("{other}{PACKED}"));
            if twice {
                return Err(format!("{LIST} lists {} twice, or beside its own packed copy: nothing is fetched.", file.path));
            }
            seen.push(name);
            let hex = |letter: char| letter.is_ascii_digit() || ('a'..='f').contains(&letter);
            if file.sha256.len() != 64 || !file.sha256.chars().all(hex) {
                return Err(format!("{LIST}: the SHA-256 of {} is not 64 hex characters: nothing is fetched.", file.path));
            }
        }
        if !build.files.iter().any(|file| file.path == crate::static_files::INDEX) {
            return Err(format!("{LIST} lists no {}, so it lists no page: nothing is fetched.", crate::static_files::INDEX));
        }
        for (files, whose) in [(&build.files, ""), (&build.machine, " for its Linux machine")] {
            if bytes(files) > MOST_BYTES {
                return Err(format!("{LIST} lists {}{whose}, and at most {} is fetched.", mebibytes(bytes(files)), mebibytes(MOST_BYTES)));
            }
        }
        Ok(build)
    }

    /// Every file listed: the page's, then its Linux machine's.
    pub fn every(&self) -> impl Iterator<Item = &Listed> {
        self.files.iter().chain(&self.machine)
    }

    /// Every file's bytes together, unpacked.
    pub fn bytes(&self) -> u64 {
        bytes(&self.files).saturating_add(bytes(&self.machine))
    }

    /// How much it is, as a person reads it: `24.1 MiB in 3 files`.
    pub fn said(&self) -> String {
        let count = self.every().count();
        format!("{} in {count} file{}", mebibytes(self.bytes()), if count == 1 { "" } else { "s" })
    }
}

/// The bytes of these files together.
fn bytes(files: &[Listed]) -> u64 {
    // (`saturating_add`: stops at the largest number instead of
    // wrapping round, so sizes made to overflow still read as too many.)
    files.iter().fold(0u64, |sum, file| sum.saturating_add(file.size))
}

/// A count of bytes in MiB, to one place: `8.4 MiB`.
pub fn mebibytes(bytes: u64) -> String {
    format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
}

/// `Ok` when `bytes` are the file `listed` names: its size, and its
/// SHA-256. Else why it is not kept.
pub fn checked(listed: &Listed, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() as u64 != listed.size {
        return Err(format!("{}: {} bytes came, and {LIST} lists {}: a file whose size differs is not kept.", listed.path, bytes.len(), listed.size));
    }
    if sha256(bytes) != listed.sha256 {
        return Err(format!("{}: its SHA-256 is not the one {LIST} lists: a file whose hash differs is not kept.", listed.path));
    }
    Ok(())
}

/// The SHA-256 of `bytes`, in 64 lowercase hex characters.
pub fn sha256(bytes: &[u8]) -> String {
    let mut text = String::new();
    for byte in digest(&SHA256, bytes).as_ref() {
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

/// `bytes`, gzipped: how a file of a build is kept.
pub fn packed(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut packer = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    packer.write_all(bytes).and_then(|()| packer.finish()).map_err(|problem| format!("it could not be packed: {problem}"))
}

/// The name a file of a build is kept under, from the build's folder:
/// `index.html.gz`.
pub fn kept_as(path: &str) -> String {
    format!("{path}{PACKED}")
}

/// The build kept in `folder`, when it is whole: its list reads, and every
/// file it names is there, a plain file, kept packed. Else why not.
pub fn complete(folder: &Path) -> Result<Build, String> {
    let list = folder.join(LIST);
    let about = fs::symlink_metadata(&list).map_err(|_| format!("{} holds no {LIST}", folder.display()))?;
    if !about.is_file() || about.len() > MOST_LIST {
        return Err(format!("{}: not a list of a build", list.display()));
    }
    let text = fs::read_to_string(&list).map_err(|problem| format!("{}: {problem}", list.display()))?;
    let build = Build::read(&text)?;
    for file in build.every() {
        // (`symlink_metadata`: of the name itself, never of what a link
        // behind it leads to: a link is not a kept file.)
        let kept = fs::symlink_metadata(folder.join(kept_as(&file.path)));
        if !kept.is_ok_and(|about| about.is_file()) {
            return Err(format!("{} lists {}, which is not kept there", list.display(), file.path));
        }
    }
    Ok(build)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::static_files::unpacked;
    use serde_json::json;

    const HASH: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn listing(files: serde_json::Value) -> String {
        json!({ "version": "0.1.0", "protocol": PROTOCOL, "files": files }).to_string()
    }

    fn one(path: &str) -> serde_json::Value {
        json!({ "path": path, "size": 3, "sha256": HASH })
    }

    #[test]
    fn a_good_list_reads_and_says_how_much_it_is() {
        let text = listing(json!([one("index.html"), { "path": "snippets/a/inline0.js", "size": 2 * 1024 * 1024, "sha256": HASH, "more": "passed over" }]));
        let build = Build::read(&text).unwrap();
        assert_eq!(build.version, "0.1.0");
        assert_eq!(build.files.len(), 2);
        assert_eq!(build.bytes(), 2 * 1024 * 1024 + 3);
        assert_eq!(build.said(), "2.0 MiB in 2 files");
        assert_eq!(mebibytes(8_808_038), "8.4 MiB");
    }

    #[test]
    fn a_list_for_another_protocol_is_refused() {
        let text = json!({ "version": "0.1.0", "protocol": PROTOCOL + 1, "files": [one("index.html")] }).to_string();
        let refused = Build::read(&text).unwrap_err();
        assert_eq!(refused, format!("web.json: this page speaks protocol {} to a server, and this app's server speaks {PROTOCOL}: nothing is fetched. Update the app, or fetch again once the site is built anew.", PROTOCOL + 1));
    }

    #[test]
    fn a_path_that_is_not_clean_is_refused_by_the_servers_own_rule() {
        for hostile in ["../state/host.json", "/etc/passwd", "a/../../b", ".hidden", "a//b", "dir/", "a\\b", "a%2fb", "a\u{0}b", "", "é.js", "\u{1b}[31m.js"] {
            let refused = Build::read(&listing(json!([one("index.html"), one(hostile)]))).unwrap_err();
            assert!(refused.contains("is not a path this app keeps") && refused.ends_with("Nothing is fetched."), "{hostile:?}: {refused}");
            assert!(!refused.contains('\u{1b}') && !refused.contains('\u{0}'), "nothing odd reaches the terminal: {refused:?}");
            assert_eq!(clean(hostile), None, "the same rule as a request's path");
        }
    }

    #[test]
    fn a_list_over_the_cap_is_refused() {
        let over = json!([one("index.html"), { "path": "big.wasm", "size": MOST_BYTES, "sha256": HASH }]);
        assert_eq!(Build::read(&listing(over)).unwrap_err(), "web.json lists 40.0 MiB, and at most 40.0 MiB is fetched.");
        // Sizes made to wrap round are still too many.
        let wraps = json!([one("index.html"), { "path": "a.wasm", "size": u64::MAX, "sha256": HASH }, { "path": "b.wasm", "size": 2, "sha256": HASH }]);
        assert!(Build::read(&listing(wraps)).unwrap_err().contains("at most 40.0 MiB"));
        let exactly = json!([{ "path": "index.html", "size": MOST_BYTES, "sha256": HASH }]);
        assert!(Build::read(&listing(exactly.clone())).is_ok(), "the cap itself is taken");
        // The machine's files count apart from the page's, and as much.
        let with_a_machine = |size: u64| json!({ "version": "0.1.0", "protocol": PROTOCOL, "files": exactly, "machine": [{ "path": "unkernel/tools.js", "size": size, "sha256": HASH }] }).to_string();
        assert_eq!(Build::read(&with_a_machine(MOST_BYTES)).unwrap().said(), "80.0 MiB in 2 files");
        assert_eq!(Build::read(&with_a_machine(MOST_BYTES + 1)).unwrap_err(), "web.json lists 40.0 MiB for its Linux machine, and at most 40.0 MiB is fetched.");
        let many: Vec<_> = (0..=MOST_FILES).map(|at| one(&format!("f{at}.js"))).collect();
        assert!(Build::read(&listing(json!(many))).unwrap_err().contains("at most 256 are fetched"));
    }

    #[test]
    fn a_list_that_is_none_is_refused() {
        assert!(Build::read("<html>404</html>").unwrap_err().starts_with("web.json does not read: "));
        assert!(Build::read("{}").unwrap_err().starts_with("web.json does not read: "));
        assert_eq!(Build::read(&listing(json!([one("app.js")]))).unwrap_err(), "web.json lists no index.html, so it lists no page: nothing is fetched.");
        assert!(Build::read(&listing(json!([one("index.html"), one("index.html")]))).unwrap_err().contains("twice"));
        assert!(Build::read(&listing(json!([one("index.html"), one("INDEX.HTML")]))).unwrap_err().contains("twice"), "a disk may take the two for one");
        assert!(Build::read(&listing(json!([one("index.html"), one("a.js"), one("a.js.gz")]))).unwrap_err().contains("its own packed copy"));
        assert!(Build::read(&listing(json!([one("index.html"), one("web.json")]))).unwrap_err().contains("lists itself"));
        let odd = |path: &str| Build::read(&json!({ "version": "0.1.0", "protocol": PROTOCOL, "files": [one("index.html")], "machine": [one(path)] }).to_string()).unwrap_err();
        assert!(odd("../secret").contains("is not a path this app keeps") && odd("INDEX.html").contains("twice"), "the machine's files are held to the same");
        for hash in ["", "abc", &HASH.to_uppercase(), &format!("{HASH}0"), &"g".repeat(64)] {
            let refused = Build::read(&listing(json!([{ "path": "index.html", "size": 3, "sha256": hash }]))).unwrap_err();
            assert!(refused.contains("is not 64 hex characters"), "{hash}: {refused}");
        }
        for version in ["", "1.0\u{1b}[2J", "a version", &"1".repeat(41)] {
            let text = json!({ "version": version, "protocol": PROTOCOL, "files": [one("index.html")] }).to_string();
            assert!(Build::read(&text).unwrap_err().contains("its version is not written as one"), "{version:?}");
        }
    }

    #[test]
    fn a_file_whose_size_or_hash_differs_is_not_kept() {
        // SHA-256 of "abc", from the standard's own example.
        assert_eq!(sha256(b"abc"), HASH);
        let listed = Listed { path: "app.js".into(), size: 3, sha256: HASH.into() };
        assert_eq!(checked(&listed, b"abc"), Ok(()));
        assert_eq!(checked(&listed, b"abd"), Err("app.js: its SHA-256 is not the one web.json lists: a file whose hash differs is not kept.".into()));
        assert_eq!(checked(&listed, b"abcd"), Err("app.js: 4 bytes came, and web.json lists 3: a file whose size differs is not kept.".into()));
        assert_eq!(checked(&listed, b""), Err("app.js: 0 bytes came, and web.json lists 3: a file whose size differs is not kept.".into()));
    }

    #[test]
    fn a_packed_file_unpacks_to_what_it_was() {
        let bytes = vec![3u8; 50_000];
        let kept = packed(&bytes).unwrap();
        assert!(kept.len() < 500, "{} bytes", kept.len());
        assert_eq!(unpacked(&kept).unwrap(), bytes);
        assert_eq!(kept_as("snippets/a/inline0.js"), "snippets/a/inline0.js.gz");
    }

    /// Every plain file under `folder`, by its path from it, but the
    /// machine's, hidden ones and the list itself: what `files` must name.
    fn files_of(folder: &Path, under: &str, into: &mut Vec<String>) {
        for entry in fs::read_dir(folder.join(under)).unwrap().flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let path = if under.is_empty() { name.clone() } else { format!("{under}/{name}") };
            if name.starts_with('.') || path == "unkernel" || path == LIST {
                continue;
            }
            match entry.file_type().unwrap().is_dir() {
                true => files_of(folder, &path, into),
                false => into.push(path),
            }
        }
    }

    /// Run `scripts/web-list.sh` with these words: whether it ended well,
    /// and what it said on stderr.
    fn listed_by_the_script(words: &[&std::ffi::OsStr]) -> (bool, String) {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/web-list.sh");
        let ran = std::process::Command::new("bash").arg(script).args(words).output().unwrap();
        (ran.status.success(), String::from_utf8_lossy(&ran.stderr).to_string())
    }

    /// The script the Pages build runs writes the list this file reads:
    /// the same fields, the same hashes, the same rule for paths.
    #[test]
    fn the_script_lists_a_build_as_this_file_reads_it() {
        let folder = std::env::temp_dir().join(format!("dry-web-list-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let dist = folder.join("dist");
        fs::create_dir_all(dist.join("snippets/dry-a")).unwrap();
        fs::create_dir_all(dist.join("unkernel/vendor")).unwrap();
        let page = "<script type=\"module\">\nimport init, * as bindings from './dry-0123456789abcdef.js';\nconst wasm = await init({ module_or_path: './dry-0123456789abcdef_bg.wasm' });\n</script>\n";
        let files: [(&str, &[u8]); 4] = [("dry-0123456789abcdef.js", b"export default 1;\n"), ("dry-0123456789abcdef_bg.wasm", &[0, 97, 115, 109, 1, 0, 0, 0]), ("index.html", page.as_bytes()), ("snippets/dry-a/inline0.js", b"")];
        for (path, bytes) in files {
            fs::write(dist.join(path), bytes).unwrap();
        }
        fs::write(dist.join("unkernel/tools.js"), "the kernel's").unwrap();
        fs::write(dist.join("unkernel/vendor/alpine.erofs"), "a disk").unwrap();
        fs::write(dist.join("unkernel/vendor/instance-bun.erofs"), "Bun's disk").unwrap();
        fs::write(dist.join(".DS_Store"), "hidden").unwrap();
        fs::write(dist.join(LIST), "a list from before").unwrap();

        // Asked to write elsewhere, it only reads the build.
        let out = folder.join("out.json");
        let (well, said) = listed_by_the_script(&[dist.as_os_str(), out.as_os_str()]);
        assert!(well, "{said}");
        assert_eq!(fs::read_to_string(dist.join(LIST)).unwrap(), "a list from before");
        let build = Build::read(&fs::read_to_string(&out).unwrap()).unwrap();
        assert_eq!((build.version.as_str(), build.protocol), (env!("CARGO_PKG_VERSION"), PROTOCOL), "each read from where it is written");
        assert_eq!(build.files.iter().map(|file| file.path.as_str()).collect::<Vec<_>>(), files.map(|(path, _)| path), "every file of the page, but hidden ones and the list, in one order");
        assert_eq!(build.machine.iter().map(|file| file.path.as_str()).collect::<Vec<_>>(), ["unkernel/tools.js", "unkernel/vendor/alpine.erofs"], "the machine's by themselves, without Bun's disk");
        assert_eq!(checked(&build.machine[1], b"a disk"), Ok(()));
        for (listed, (_, bytes)) in build.files.iter().zip(files) {
            assert_eq!(checked(listed, bytes), Ok(()), "{}", listed.path);
        }
        // Asked for nothing else, it writes the list into the build, and does not list it.
        let (well, said) = listed_by_the_script(&[dist.as_os_str()]);
        assert!(well, "{said}");
        assert_eq!(Build::read(&fs::read_to_string(dist.join(LIST)).unwrap()), Ok(build));

        // A page that names its files under a folder runs only there: refused, nothing written.
        fs::remove_file(&out).unwrap();
        fs::write(dist.join("index.html"), page.replace("'./", "'/dry/")).unwrap();
        let (well, said) = listed_by_the_script(&[dist.as_os_str(), out.as_os_str()]);
        assert!(!well && said.contains("names its files under a folder") && said.contains("--public-url ./"), "{said}");
        assert!(!out.exists() && !folder.join("out.json.tmp").exists());
        // At the root of its site it is fine: a Mac serves it there.
        fs::write(dist.join("index.html"), page.replace("'./", "'/")).unwrap();
        assert!(listed_by_the_script(&[dist.as_os_str(), out.as_os_str()]).0);
        // A name the app would refuse stops the build, not somebody's Mac.
        fs::write(dist.join("a b.js"), "x").unwrap();
        let (well, said) = listed_by_the_script(&[dist.as_os_str(), out.as_os_str()]);
        assert!(!well && said.contains("a b.js: not a path the app keeps"), "{said}");
        assert_eq!(clean("a b.js"), None);
        fs::remove_file(dist.join("a b.js")).unwrap();
        // With no page there is no build.
        fs::remove_file(dist.join("index.html")).unwrap();
        let (well, said) = listed_by_the_script(&[dist.as_os_str(), out.as_os_str()]);
        assert!(!well && said.contains("holds no index.html"), "{said}");
        let _ = fs::remove_dir_all(&folder);
    }

    /// The same on the page as it is really built, when `DRY_REAL_DIST`
    /// names the folder (`DRY_REAL_DIST=$PWD/dist cargo test -p
    /// dry-server`): asked for by name, since a `dist/` that `trunk serve`
    /// is rewriting cannot be read reliably beside it. Only read: the list
    /// is written to a folder of this test's own.
    #[test]
    fn the_script_lists_the_real_build_with_sizes_and_hashes_that_match() {
        // (Not named: the test above says what the script does.)
        let Ok(dist) = std::env::var("DRY_REAL_DIST").map(std::path::PathBuf::from) else { return };
        let folder = std::env::temp_dir().join(format!("dry-web-list-real-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let out = folder.join("web.json");
        let before = fs::read_dir(&dist).unwrap().count();
        // (A development build is over the cap: listed all the same, to be looked at.)
        let (well, said) = listed_by_the_script(&[dist.as_os_str(), out.as_os_str(), std::ffi::OsStr::new("--any-size")]);
        assert!(well, "{said}");
        assert_eq!(fs::read_dir(&dist).unwrap().count(), before, "the build was only read");
        let build: Build = serde_json::from_str(&fs::read_to_string(&out).unwrap()).unwrap();
        let mut there = Vec::new();
        files_of(&dist, "", &mut there);
        there.sort();
        let mut listed: Vec<String> = build.files.iter().map(|file| file.path.clone()).collect();
        listed.sort();
        assert_eq!(listed, there, "every file but the machine's");
        assert!(listed.len() >= 3 && listed.iter().all(|path| !path.starts_with("unkernel/")), "{listed:?}");
        assert!(build.machine.iter().any(|file| file.path == "unkernel/tools.js") && build.machine.iter().all(|file| file.path.starts_with("unkernel/")));
        for file in build.every() {
            assert_eq!(checked(file, &fs::read(dist.join(&file.path)).unwrap()), Ok(()), "{}", file.path);
        }
        // Under the cap, it is a list the app takes as it is.
        if bytes(&build.files) <= MOST_BYTES {
            assert_eq!(Build::read(&fs::read_to_string(&out).unwrap()), Ok(build));
        }
        let _ = fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_kept_build_is_whole_only_with_its_list_and_every_file_it_names() {
        let folder = std::env::temp_dir().join(format!("dry-web-build-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("snippets")).unwrap();
        assert!(complete(&folder).unwrap_err().ends_with("holds no web.json"));
        let list = listing(json!([one("index.html"), one("snippets/a.js")]));
        fs::write(folder.join(LIST), &list).unwrap();
        assert!(complete(&folder).unwrap_err().ends_with("lists index.html, which is not kept there"));
        fs::write(folder.join("index.html.gz"), packed(b"abc").unwrap()).unwrap();
        assert!(complete(&folder).unwrap_err().ends_with("lists snippets/a.js, which is not kept there"));
        // A link is not a kept file, wherever it leads.
        std::os::unix::fs::symlink(folder.join("index.html.gz"), folder.join("snippets/a.js.gz")).unwrap();
        assert!(complete(&folder).unwrap_err().ends_with("lists snippets/a.js, which is not kept there"));
        fs::remove_file(folder.join("snippets/a.js.gz")).unwrap();
        fs::write(folder.join("snippets/a.js.gz"), packed(b"abc").unwrap()).unwrap();
        assert_eq!(complete(&folder).map(|build| build.files.len()), Ok(2));
        // A list that would be refused from the site is refused here too.
        fs::write(folder.join(LIST), listing(json!([one("index.html"), one("../a.js")]))).unwrap();
        assert!(complete(&folder).unwrap_err().contains("is not a path this app keeps"));
        let _ = fs::remove_dir_all(&folder);
    }
}
