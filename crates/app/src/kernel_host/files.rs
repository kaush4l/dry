//! The kernel's files: where they are on this Mac, and how the hidden page
//! is given one of them. The page asks for an address of the app's own
//! scheme, and the web view hands each ask to the app (`webview.rs`), which
//! answers it here, from the disk. Nothing listens on the network for it.
//!
//! ```text
//!   dry-kernel://app/?view=1                   ──► the page itself (page.html, built into the app)
//!   dry-kernel://app/unkernel/tools.js         ──► <the folder>/tools.js
//!   dry-kernel://app/unkernel/vendor/alpine.erofs, Range: bytes=0-262143
//!                                              ──► 206, those bytes of the disk image
//!   anything else, anything outside the folder ──► 404
//! ```
//!
//! The same paths as in the browser's build, where Trunk copies the folder
//! beside the app as `unkernel/`: so `tools.js` finds each file where it
//! always did.
//!
//! Where the folder is (`folder`), looked for from where the program is:
//!
//! | the program | the folder |
//! |---|---|
//! | `dry.app/Contents/MacOS/dry`, a Mac app | `dry.app/Contents/Resources/unkernel` |
//! | `target/debug/dry`, built in its project | the project's `unkernel/`, else its `unkernel-web/` (what `scripts/kernel-web.sh` gathers) |
//!
//! The files are read from the disk each time, and not built into the
//! program: they are about 17 MB. A range of the disk image is read as a
//! range of the file, so the image is never in memory whole.
//!
//! What the kernel needs of an answer: a module's script is run only as
//! `text/javascript`; the kernel is compiled as it arrives only as
//! `application/wasm`; and the disk image is read in pieces, each a `206`
//! that says which bytes it is of how many (`Content-Range`).

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

/// The scheme of the page's addresses: the web view asks the app for
/// every address that starts with it.
pub const SCHEME: &str = "dry-kernel";

/// The address of the page itself, for the view with this number: the
/// page says the number back when it is loaded, so the app knows whose
/// page that was.
pub fn start(view: u64) -> String {
    format!("{SCHEME}://app/?view={view}")
}

/// The page, built into the app: it is ours, and small.
const PAGE: &str = include_str!("page.html");

/// Where the kernel's files are under the page's address.
const UNDER: &str = "/unkernel/";

/// What the folder must hold to be the kernel's: the tools, the kernel's
/// own script, the kernel, and the disk image it boots.
const NEEDED: [&str; 4] = ["tools.js", "vendor/unkernel/dist/web.mjs", "vendor/unkernel/dist/unkernel.wasm", "vendor/alpine.erofs"];

/// What a session's document says when the folder is not found.
pub const NOT_FOUND: &str = "The Linux machine's files are not with this app: its unkernel folder (tools.js, the kernel and its disk image) was looked for in the app's Contents/Resources and in the project the program was built in, and is in neither. Put the project's unkernel folder there, then open the session again.";

/// The folder the kernel's files are in, or the sentence that says where
/// it was looked for.
pub fn folder() -> Result<PathBuf, String> {
    let program = std::env::current_exe().map_err(|problem| format!("{NOT_FOUND} (Where the program itself is could not be asked: {problem}.)"))?;
    found_from(&program).ok_or_else(|| NOT_FOUND.to_string())
}

/// The kernel's folder, looked for from where the program is: in a Mac
/// app's `Resources`, then in each folder above the program, the nearest
/// first (a build sits a few folders deep in its project, in `target/`).
fn found_from(program: &Path) -> Option<PathBuf> {
    let beside = program.parent()?;
    let in_the_app = beside.parent().map(|contents| contents.join("Resources").join("unkernel"));
    // (`ancestors`: the folder, then each one above it. Five is as deep as
    // a test's program sits: target/debug/deps.)
    let in_the_project = beside.ancestors().take(5).flat_map(|above| [above.join("unkernel"), above.join("unkernel-web")]);
    in_the_app.into_iter().chain(in_the_project).find(|folder| NEEDED.iter().all(|file| folder.join(file).is_file()))
}

/// One answer to the page: as a web server would give it.
#[derive(Debug, PartialEq)]
pub struct Answer {
    /// 200 the whole file, 206 a range of it, 404 not there, 405 not a
    /// GET, 416 a range the file does not have.
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

impl Answer {
    /// The value of a header, for a test to read.
    #[cfg(test)]
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(header, _)| *header == name).map(|(_, value)| value.as_str())
    }
}

/// An answer with no file in it: why, as text.
fn refused(status: u16, why: &str) -> Answer {
    Answer { status, headers: vec![("Content-Type", "text/plain; charset=utf-8".to_string()), ("Content-Length", why.len().to_string())], body: why.as_bytes().to_vec() }
}

/// Answer one ask of the page: `path` is the address's path (`/` for the
/// page itself), `range` its `Range` header when it sent one. Only a GET
/// is answered, and only for a file inside `folder`.
pub fn answer(folder: &Path, method: &str, path: &str, range: Option<&str>) -> Answer {
    if !method.eq_ignore_ascii_case("GET") {
        return refused(405, "Only GET is answered here.");
    }
    if path.is_empty() || path == "/" {
        let body = PAGE.as_bytes().to_vec();
        return Answer { status: 200, headers: vec![("Content-Type", "text/html; charset=utf-8".to_string()), ("Content-Length", body.len().to_string()), ("Cache-Control", "no-cache".to_string())], body };
    }
    let Some(file) = path.strip_prefix(UNDER).and_then(|inside| place(folder, inside)) else {
        return refused(404, "No such file among the kernel's.");
    };
    read(&file, range).unwrap_or_else(|| refused(404, "No such file among the kernel's."))
}

/// The file `inside` names in `folder`, when it is a file in that folder
/// and nowhere else: a path that climbs out (`..`), starts at the top, or
/// reaches out through a link is no file of the kernel's.
fn place(folder: &Path, inside: &str) -> Option<PathBuf> {
    let named = Path::new(inside);
    // (`Component::Normal`: a plain name, not `..`, `.` or the top.)
    if inside.is_empty() || !named.components().all(|part| matches!(part, Component::Normal(_))) {
        return None;
    }
    // (`canonicalize`: the real path, every link followed; it fails for a
    // file that is not there.)
    let folder = folder.canonicalize().ok()?;
    let file = folder.join(named).canonicalize().ok()?;
    (file.starts_with(&folder) && file.is_file()).then_some(file)
}

/// The file, whole or the range asked for, with the headers the kernel
/// reads. `None` when it cannot be read.
fn read(file: &Path, range: Option<&str>) -> Option<Answer> {
    let about = std::fs::metadata(file).ok()?;
    let size = about.len();
    // A tag that changes when the file does: the kernel checks with it
    // that the image it reads in pieces is still the one it opened.
    let changed = about.modified().ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok()).map_or(0, |since| since.as_secs());
    let mut headers = vec![("Content-Type", kind_of(file).to_string()), ("Accept-Ranges", "bytes".to_string()), ("ETag", format!("\"{size:x}-{changed:x}\"")), ("Cache-Control", "no-cache".to_string())];
    let (status, body) = match range {
        None => (200, std::fs::read(file).ok()?),
        Some(range) => match span(range, size) {
            Some((first, last)) => {
                headers.push(("Content-Range", format!("bytes {first}-{last}/{size}")));
                let mut opened = File::open(file).ok()?;
                opened.seek(SeekFrom::Start(first)).ok()?;
                let mut body = Vec::new();
                // (`take`: read no further than the range's last byte.)
                opened.take(last - first + 1).read_to_end(&mut body).ok()?;
                (206, body)
            }
            None => {
                headers.push(("Content-Range", format!("bytes */{size}")));
                (416, Vec::new())
            }
        },
    };
    headers.push(("Content-Length", body.len().to_string()));
    Some(Answer { status, headers, body })
}

/// The first and last byte a `Range` header asks for, of a file of `size`
/// bytes: `bytes=0-99`, `bytes=100-` (to the end), `bytes=-50` (the last
/// fifty). `None` for a range the file does not have, and for several
/// ranges at once, which the kernel never asks for.
fn span(range: &str, size: u64) -> Option<(u64, u64)> {
    let (first, last) = range.trim().strip_prefix("bytes=")?.split_once('-')?;
    let (first, last) = (first.trim(), last.trim());
    let last_of_file = size.checked_sub(1)?;
    let (first, last) = match (first.is_empty(), last.is_empty()) {
        (true, true) => return None,
        (true, false) => (size.saturating_sub(last.parse::<u64>().ok().filter(|count| *count > 0)?), last_of_file),
        (false, true) => (first.parse().ok()?, last_of_file),
        (false, false) => (first.parse().ok()?, last.parse::<u64>().ok()?.min(last_of_file)),
    };
    (first <= last).then_some((first, last))
}

/// What kind of file it is, as an answer says it.
fn kind_of(file: &Path) -> &'static str {
    match file.extension().and_then(|extension| extension.to_str()) {
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("html") => "text/html; charset=utf-8",
        Some("json") => "application/json",
        Some("md" | "txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder for one test, gone when it ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(test: &str) -> Scratch {
            let root = std::env::temp_dir().join(format!("dry-kernel-files-{test}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            Scratch(std::fs::canonicalize(&root).unwrap())
        }

        fn write(&self, file: &str, bytes: &[u8]) {
            let file = self.0.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, bytes).unwrap();
        }

        /// A folder that holds everything a kernel's folder must.
        fn kernel(&self, folder: &str) -> PathBuf {
            for file in NEEDED {
                self.write(&format!("{folder}/{file}"), b"x");
            }
            self.0.join(folder)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_page_itself_is_the_address_with_no_path() {
        let scratch = Scratch::new("page");
        let page = answer(&scratch.0, "GET", "/", None);
        assert_eq!((page.status, page.header("Content-Type")), (200, Some("text/html; charset=utf-8")));
        assert!(String::from_utf8(page.body).unwrap().contains("window.dryHost"));
    }

    #[test]
    fn a_file_is_given_whole_with_the_kind_the_kernel_needs() {
        let scratch = Scratch::new("whole");
        scratch.write("tools.js", b"export const a = 1;");
        scratch.write("vendor/unkernel/dist/unkernel.wasm", b"\0asm");
        scratch.write("vendor/alpine.erofs", b"0123456789");
        let script = answer(&scratch.0, "GET", "/unkernel/tools.js", None);
        assert_eq!((script.status, script.header("Content-Type"), script.header("Content-Length")), (200, Some("text/javascript; charset=utf-8"), Some("19")));
        assert_eq!(script.body, b"export const a = 1;");
        let kernel = answer(&scratch.0, "get", "/unkernel/vendor/unkernel/dist/unkernel.wasm", None);
        assert_eq!((kernel.status, kernel.header("Content-Type")), (200, Some("application/wasm")));
        let image = answer(&scratch.0, "GET", "/unkernel/vendor/alpine.erofs", None);
        assert_eq!((image.status, image.header("Content-Type"), image.header("Accept-Ranges")), (200, Some("application/octet-stream"), Some("bytes")));
        assert!(image.header("ETag").is_some_and(|tag| tag.starts_with("\"a-")), "{:?}", image.headers);
    }

    #[test]
    fn a_range_of_the_disk_image_is_those_bytes_and_says_of_how_many() {
        let scratch = Scratch::new("range");
        scratch.write("vendor/alpine.erofs", b"0123456789");
        let ask = |range: &str| answer(&scratch.0, "GET", "/unkernel/vendor/alpine.erofs", Some(range));
        let first = ask("bytes=0-3");
        assert_eq!((first.status, first.body.as_slice(), first.header("Content-Range"), first.header("Content-Length")), (206, &b"0123"[..], Some("bytes 0-3/10"), Some("4")));
        let rest = ask("bytes=6-");
        assert_eq!((rest.status, rest.body.as_slice(), rest.header("Content-Range")), (206, &b"6789"[..], Some("bytes 6-9/10")));
        let last = ask("bytes=-3");
        assert_eq!((last.status, last.body.as_slice(), last.header("Content-Range")), (206, &b"789"[..], Some("bytes 7-9/10")));
        // Past the end, it is cut at the end.
        let long = ask("bytes=8-99");
        assert_eq!((long.status, long.body.as_slice(), long.header("Content-Range")), (206, &b"89"[..], Some("bytes 8-9/10")));
        // A range the file does not have says how long the file is.
        let beyond = ask("bytes=10-12");
        assert_eq!((beyond.status, beyond.header("Content-Range"), beyond.body.len()), (416, Some("bytes */10"), 0));
        for odd in ["bytes=5-2", "bytes=-", "bytes=-0", "lines=1-2", "bytes=0-1,4-5", "bytes=a-b"] {
            assert_eq!(ask(odd).status, 416, "{odd}");
        }
    }

    #[test]
    fn nothing_outside_the_folder_is_given_and_only_a_get_is_answered() {
        let scratch = Scratch::new("outside");
        scratch.write("kernel/tools.js", b"inside");
        scratch.write("secret.txt", b"outside");
        std::os::unix::fs::symlink(scratch.0.join("secret.txt"), scratch.0.join("kernel/link.txt")).unwrap();
        let folder = scratch.0.join("kernel");
        assert_eq!(answer(&folder, "GET", "/unkernel/tools.js", None).body, b"inside");
        for path in ["/unkernel/../secret.txt", "/unkernel//etc/passwd", "/unkernel/./tools.js", "/unkernel/link.txt", "/unkernel/", "/unkernel/none.js", "/tools.js", "/secret.txt", "/unkernel"] {
            let refused = answer(&folder, "GET", path, None);
            assert_eq!(refused.status, 404, "{path}");
            assert!(!refused.body.windows(7).any(|part| part == b"outside"), "{path}");
        }
        assert_eq!(answer(&folder, "POST", "/unkernel/tools.js", None).status, 405);
        assert_eq!(answer(&folder, "HEAD", "/", None).status, 405);
    }

    #[test]
    fn the_folder_is_found_in_a_mac_app_and_in_the_project_a_build_sits_in() {
        let scratch = Scratch::new("found");
        // Nothing anywhere: not found, and the sentence says where it was looked for.
        assert_eq!(found_from(&scratch.0.join("project/target/debug/dry")), None);
        assert!(NOT_FOUND.contains("Contents/Resources") && NOT_FOUND.contains("unkernel folder"));
        // A folder that lacks the disk image is not the kernel's.
        scratch.write("project/unkernel/tools.js", b"x");
        assert_eq!(found_from(&scratch.0.join("project/target/debug/dry")), None);
        // What the script gathers is found; the project's own folder comes before it.
        let gathered = scratch.kernel("project/unkernel-web");
        assert_eq!(found_from(&scratch.0.join("project/target/debug/dry")), Some(gathered));
        let own = scratch.kernel("project/unkernel");
        assert_eq!(found_from(&scratch.0.join("project/target/debug/dry")), Some(own.clone()));
        // A test's program sits one folder deeper.
        assert_eq!(found_from(&scratch.0.join("project/target/debug/deps/dry-0123")), Some(own));
        // A Mac app carries its own, in Resources.
        let carried = scratch.kernel("dry.app/Contents/Resources/unkernel");
        assert_eq!(found_from(&scratch.0.join("dry.app/Contents/MacOS/dry")), Some(carried));
    }
}
