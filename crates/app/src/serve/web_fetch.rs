//! Fetch: the app's page for phones, fetched once from the published site
//! and kept in the state folder, so the server can answer a phone with it
//! (`web.rs` says where the server finds it). The Mac app cannot carry the
//! page itself: the two together weigh more than a download may. Nothing
//! is fetched by itself: only when the person asks, by `dry web fetch` or
//! the tool `fetch_web_client`.
//!
//! ```text
//!   source(DRY_WEB_FROM, else PUBLISHED) ── https://, or http:// to this machine alone ──► else refused, nothing asked
//!        │
//!   GET <source>web.json ──► Build::read ── its protocol, every path, how much it is ──► else refused, no file asked
//!        │
//!   state/web/.fetching-<id>/        a new folder nothing serves
//!        │  for each file listed:  GET <source><path> ──► checked (size, SHA-256) ──► packed ──► <path>.gz
//!        │                         one that differs is not kept: the folder is removed, and what was served stays
//!        │  web.json written last
//!        ▼
//!   state/web/current  ◄── moved into place only when all are in and checked; the build before is removed after
//! ```
//!
//! | refused | with |
//! |---------|------|
//! | a source that is not `https://`, or plain `http://` to anything but this machine's own address | "…plain http:// is taken only from this machine itself…" |
//! | no `web.json` at the source | "…carries no web.json: it is a build from before the app could fetch it…" |
//! | a redirect | "…a redirect, which is not followed…" |
//! | a `web.json` for another protocol, with a path that is not clean, too large | `Build::read`'s sentence (`dry_server::web_build`) |
//! | a file whose size or SHA-256 differs | "…a file whose hash differs is not kept." |
//! | a file that stops coming half way | "…its bytes stopped coming…" |
//!
//! Every one of them ends "Nothing was changed", and says what is still
//! served: the build kept before, or none.
//!
//! Where it reaches: the one host of the source, and no other. Each file's
//! address is the source's with the file's clean path after it; a redirect
//! is never followed, so the site cannot send the fetch elsewhere.
//!
//! TLS is the strict one this app uses everywhere (`crates/agent`'s
//! transport has the same lines): ureq with rustls and ring, the server's
//! certificate checked against Mozilla's list of authorities (the
//! `webpki-roots` built into ureq), its name checked, nothing switched off.
//! Plain `http://` is taken from this machine's own address alone, for a
//! build served here while it is worked on, and for the tests.
//!
//! The fetch blocks whoever calls it until it is done: seconds on a home
//! line, for 51 MiB that travel as about 26, most of it the Linux machine. `said` is told each step as
//! it happens, which is what `dry web fetch` prints.

use std::fs;
use std::io::Read;
use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dry_server::web_build::{self, Build, LIST, MOST_LIST, mebibytes};

use super::web::{CURRENT, KEPT_IN};

/// Where the app's page is published: the folder that holds its
/// `index.html` and its `web.json` (`.github/workflows/pages.yml` puts
/// them there at each push to `main`).
pub const PUBLISHED: &str = "https://kaush4l.github.io/dry/";

/// The environment variable that names another source: a build served on
/// this machine while it is worked on (`http://127.0.0.1:8000/`), or
/// another site over `https://`.
pub const FROM_BY: &str = "DRY_WEB_FROM";

/// How long the fetch tries to connect.
const MOST_TO_CONNECT: Duration = Duration::from_secs(30);

/// How long the site may take to begin an answer.
const MOST_TO_ANSWER: Duration = Duration::from_secs(60);

/// How long one file may take to arrive, whole.
const MOST_FOR_A_FILE: Duration = Duration::from_secs(15 * 60);

/// A folder a fetch left behind (the program was ended half way) is
/// removed by the next fetch once it is this old: no fetch takes as long.
const LEFT_BEHIND_AFTER: Duration = Duration::from_secs(60 * 60);

/// Where a build is fetched from.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    /// The folder's address, ending in `/`.
    pub address: String,
    /// Plain `http://`: this machine's own address, and no other.
    pub plain: bool,
}

/// What `DRY_WEB_FROM` is set to, when it is set to anything.
pub fn asked_from() -> Option<String> {
    std::env::var(FROM_BY).ok().filter(|from| !from.trim().is_empty())
}

/// The source to fetch from: `given`, else the published site. Refused
/// unless it is `https://…`, or `http://` to an address of this machine
/// itself (`127.0.0.1`, `[::1]`: an address, never a name, since a name
/// can be made to mean another machine).
pub fn source(given: Option<&str>) -> Result<Source, String> {
    let address = given.map(str::trim).filter(|given| !given.is_empty()).unwrap_or(PUBLISHED);
    // (`{:?}`: in quotes, with anything odd in it escaped.)
    let refused = |why: &str| format!("{address:?}: {why} Nothing is fetched.");
    let (plain, rest) = match (address.strip_prefix("https://"), address.strip_prefix("http://")) {
        (Some(rest), _) => (false, rest),
        (None, Some(rest)) => (true, rest),
        (None, None) => return Err(refused("the page is fetched from an address that starts with https://.")),
    };
    let written_plainly = address.bytes().all(|byte| byte.is_ascii_graphic()) && !address.contains(['?', '#', '@', '\\', '"', '\'']);
    let host = rest.split('/').next().unwrap_or_default();
    if !written_plainly || host.is_empty() {
        return Err(refused("the page is fetched from the address of a folder, such as https://example.org/dry/, with no ?, #, @ or space in it."));
    }
    if plain && !is_this_machine(host) {
        return Err(refused("plain http:// is taken only from this machine itself (http://127.0.0.1:8000/): everything else is fetched over https://."));
    }
    let address = if address.ends_with('/') { address.to_string() } else { format!("{address}/") };
    Ok(Source { address, plain })
}

/// Whether a host, with or without a port, is an address of this machine
/// itself: `127.0.0.1:8000`, `[::1]:8000`, `127.0.0.1`.
fn is_this_machine(host: &str) -> bool {
    let with_port = host.parse::<SocketAddr>().map(|address| address.ip());
    let address = with_port.or_else(|_| host.trim_start_matches('[').trim_end_matches(']').parse::<IpAddr>());
    address.is_ok_and(|address| address.is_loopback())
}

/// The HTTP client the fetch uses. Every status comes back as an answer,
/// a redirect too: none is followed. Over `https://` the server's
/// certificate is checked against the built-in list of authorities and
/// against its name, and nothing but `https://` is spoken. For this
/// machine's own address (`plain`), no proxy is asked: the request goes to
/// this machine and nowhere else.
// (`allow(deprecated)`: rustls 0.23.48 marks ring's set as old because it
// lacks the post-quantum key exchange. ring is the backend this project
// chose, as the server's `identity.rs` says too.)
#[allow(deprecated)]
pub fn agent(plain: bool) -> ureq::Agent {
    let ring = std::sync::Arc::new(rustls::crypto::ring::default_provider());
    let tls = ureq::tls::TlsConfig::builder().unversioned_rustls_crypto_provider(ring).build();
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .https_only(!plain)
        .timeout_connect(Some(MOST_TO_CONNECT))
        .timeout_recv_response(Some(MOST_TO_ANSWER))
        .timeout_recv_body(Some(MOST_FOR_A_FILE))
        .tls_config(tls);
    let config = if plain { config.proxy(None) } else { config };
    config.build().into()
}

/// The bytes at `address`, at most `most` of them and one more (so a file
/// longer than it should be is seen to be). Only a `200` is an answer.
fn get(agent: &ureq::Agent, address: &str, most: u64) -> Result<Vec<u8>, String> {
    let answer = agent.get(address).call().map_err(|problem| format!("{address} could not be fetched: {problem}."))?;
    match answer.status().as_u16() {
        200 => {}
        status @ 300..=399 => return Err(format!("{address} answered {status}, a redirect, which is not followed.")),
        status => return Err(format!("{address} answered {status}.")),
    }
    let mut bytes = Vec::new();
    let read = answer.into_body().into_reader().take(most.saturating_add(1)).read_to_end(&mut bytes);
    read.map_err(|problem| format!("{address}: its bytes stopped coming: {problem}."))?;
    Ok(bytes)
}

/// Fetch the build at `from` (else the published site) into the state
/// folder `state`, telling `said` each step. Gives the last line, which
/// says what is kept now; or why nothing was changed.
pub fn fetch(state: &Path, from: Option<&str>, said: &mut dyn FnMut(&str)) -> Result<String, String> {
    let source = source(from)?;
    let began = Instant::now();
    let fetched = fetch_from(state, &source, said);
    fetched.map(|done| format!("{done} It took {:.1} s.", began.elapsed().as_secs_f64())).map_err(|why| format!("{why} Nothing was changed: {}.", what_stays(state)))
}

/// What is served after a fetch that changed nothing.
fn what_stays(state: &Path) -> &'static str {
    match super::web::from(state, None) {
        super::web::From::Beside { .. } => "the build made with this program is still the one served",
        super::web::From::Fetched { .. } => "the build kept before is still the one served",
        _ => "no build is kept",
    }
}

/// The fetch itself; `fetch` words how it ended.
fn fetch_from(state: &Path, source: &Source, said: &mut dyn FnMut(&str)) -> Result<String, String> {
    let agent = agent(source.plain);
    said(&format!("Fetching dry's page for phones from {}", source.address));
    let listed_at = format!("{}{LIST}", source.address);
    let list = get(&agent, &listed_at, MOST_LIST).map_err(|why| match why.ends_with("answered 404.") {
        true => format!("{} carries no {LIST}: it is a build from before the app could fetch it, or not this app's site.", source.address),
        false => why,
    })?;
    if list.len() as u64 > MOST_LIST {
        return Err(format!("{listed_at} is over {} KiB: no list of this app's page is.", MOST_LIST / 1024));
    }
    let text = String::from_utf8(list).map_err(|_| format!("{listed_at} is not text."))?;
    let build = Build::read(&text).map_err(|why| format!("{}: {why}", source.address))?;
    said(&format!("{LIST}: version {}, {}", build.version, build.said()));

    let kept_in = state.join(KEPT_IN);
    fs::create_dir_all(&kept_in).map_err(|problem| format!("{}: {problem}.", kept_in.display()))?;
    remove_what_was_left_behind(&kept_in);
    // A folder of this fetch's own, which nothing serves: hidden, and new.
    let id = format!("{}-{}", std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).map(|since| since.as_nanos()).unwrap_or(0));
    let coming = kept_in.join(format!(".fetching-{id}"));
    fs::create_dir(&coming).map_err(|problem| format!("{}: {problem}.", coming.display()))?;
    let done = fill(&agent, source, &build, &text, &coming, said).and_then(|kept| {
        put_in_place(&kept_in, &coming, &id)?;
        Ok(kept)
    });
    match done {
        Ok(kept) => Ok(format!("{} in {} file{}, checked: version {} of dry's page for phones is kept in {} ({} unpacked).", mebibytes(kept), build.every().count(), if build.every().count() == 1 { "" } else { "s" }, build.version, kept_in.join(CURRENT).display(), mebibytes(build.bytes()))),
        Err(why) => {
            // What came of it is removed: no half build is kept anywhere.
            let _ = fs::remove_dir_all(&coming);
            Err(why)
        }
    }
}

/// Fetch every file `build` lists into `coming`, each checked and then
/// packed, and the list last. Gives the bytes kept, packed.
fn fill(agent: &ureq::Agent, source: &Source, build: &Build, list: &str, coming: &Path, said: &mut dyn FnMut(&str)) -> Result<u64, String> {
    let mut kept = 0;
    for file in build.every() {
        let bytes = get(agent, &format!("{}{}", source.address, file.path), file.size)?;
        web_build::checked(file, &bytes)?;
        let packed = web_build::packed(&bytes).map_err(|why| format!("{}: {why}.", file.path))?;
        // (The path is clean, `Build::read` saw to it: it stays under `coming`.)
        let place = coming.join(web_build::kept_as(&file.path));
        let written = match place.parent() {
            Some(folder) => fs::create_dir_all(folder).and_then(|()| fs::write(&place, &packed)),
            None => fs::write(&place, &packed),
        };
        written.map_err(|problem| format!("{}: {problem}.", place.display()))?;
        kept += packed.len() as u64;
        said(&format!("{}: {}, checked", file.path, amount(file.size)));
    }
    fs::write(coming.join(LIST), list).map_err(|problem| format!("{}: {problem}.", coming.join(LIST).display()))?;
    // As the server will ask it: the list reads, and every file is there.
    web_build::complete(coming).map_err(|why| format!("The fetched build is not whole: {why}."))?;
    Ok(kept)
}

/// Move the whole, checked build `coming` into place as `current`. The
/// build before is set aside first and removed after; when the move
/// fails, it is put back.
fn put_in_place(kept_in: &Path, coming: &Path, id: &str) -> Result<(), String> {
    let current = kept_in.join(CURRENT);
    let before = kept_in.join(format!(".before-{id}"));
    let had = match fs::rename(&current, &before) {
        Ok(()) => true,
        Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => false,
        Err(problem) => return Err(format!("{}: the build kept before could not be set aside: {problem}.", current.display())),
    };
    if let Err(problem) = fs::rename(coming, &current) {
        if had {
            let _ = fs::rename(&before, &current);
        }
        return Err(format!("{}: the fetched build could not be moved into place: {problem}.", current.display()));
    }
    if had {
        let _ = fs::remove_dir_all(&before);
    }
    Ok(())
}

/// Remove the folders an ended fetch left in `kept_in`: its own hidden
/// ones, and only those old enough that no fetch still fills them.
fn remove_what_was_left_behind(kept_in: &Path) {
    let Ok(entries) = fs::read_dir(kept_in) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let ours = name.starts_with(".fetching-") || name.starts_with(".before-");
        let old = entry.metadata().and_then(|about| about.modified()).is_ok_and(|written| written.elapsed().is_ok_and(|age| age > LEFT_BEHIND_AFTER));
        if ours && old {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// A count of bytes as a person reads it: `11.1 KiB`, `21.6 MiB`.
fn amount(bytes: u64) -> String {
    match bytes {
        0..=1023 => format!("{bytes} bytes"),
        1024..=1_048_575 => format!("{:.1} KiB", bytes as f64 / 1024.0),
        _ => mebibytes(bytes),
    }
}

#[cfg(test)]
mod tests {
    use super::super::web::tests::Scratch;
    use super::super::web::{From, current, from};
    use super::*;
    use dry_core::remote::PROTOCOL;
    use dry_server::static_files::{Given, read};
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::io::Write;
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    /// What the stand-in site answers for one path.
    #[derive(Clone)]
    enum Answer {
        Bytes(Vec<u8>),
        Status(u16),
        /// Says how long the file is, sends half of it, and hangs up.
        CutShort(Vec<u8>),
        Redirect(String),
    }

    /// A stand-in for the published site: a small HTTP server on this
    /// machine's own address, which keeps every path it was asked for.
    struct Site {
        address: String,
        asked: Arc<Mutex<Vec<String>>>,
        answers: Arc<Mutex<BTreeMap<String, Answer>>>,
        stop: Arc<AtomicBool>,
    }

    impl Site {
        fn new() -> Site {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = format!("http://{}/", listener.local_addr().unwrap());
            listener.set_nonblocking(true).unwrap();
            let (asked, answers, stop) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(BTreeMap::new())), Arc::new(AtomicBool::new(false)));
            let (asked_there, answers_there, stopped) = (asked.clone(), answers.clone(), stop.clone());
            std::thread::spawn(move || {
                while !stopped.load(Ordering::SeqCst) {
                    let Ok((mut stream, _)) = listener.accept() else {
                        std::thread::sleep(Duration::from_millis(2));
                        continue;
                    };
                    stream.set_nonblocking(false).unwrap();
                    let mut request = Vec::new();
                    let mut byte = [0u8; 1];
                    while !request.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|read| read == 1) {
                        request.push(byte[0]);
                    }
                    let line = String::from_utf8_lossy(&request).lines().next().unwrap_or_default().to_string();
                    let path = line.split(' ').nth(1).unwrap_or_default().to_string();
                    asked_there.lock().unwrap().push(path.clone());
                    let answer = answers_there.lock().unwrap().get(&path).cloned().unwrap_or(Answer::Status(404));
                    let _ = match answer {
                        Answer::Bytes(bytes) => stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", bytes.len()).as_bytes()).and_then(|()| stream.write_all(&bytes)),
                        Answer::Status(status) => stream.write_all(format!("HTTP/1.1 {status} No\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes()),
                        Answer::CutShort(bytes) => stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", bytes.len()).as_bytes()).and_then(|()| stream.write_all(&bytes[..bytes.len() / 2])),
                        Answer::Redirect(to) => stream.write_all(format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes()),
                    };
                }
            });
            Site { address, asked, answers, stop }
        }

        fn answers(&self, path: &str, answer: Answer) {
            self.answers.lock().unwrap().insert(format!("/{path}"), answer);
        }

        /// Publish a build: each file, and the list of them all.
        fn publish(&self, version: &str, files: &[(&str, &[u8])]) {
            let listed: Vec<_> = files.iter().map(|(path, bytes)| json!({ "path": path, "size": bytes.len(), "sha256": web_build::sha256(bytes) })).collect();
            for (path, bytes) in files {
                self.answers(path, Answer::Bytes(bytes.to_vec()));
            }
            self.lists(json!({ "version": version, "protocol": PROTOCOL, "files": listed }));
        }

        fn lists(&self, list: serde_json::Value) {
            self.answers(LIST, Answer::Bytes(list.to_string().into_bytes()));
        }

        fn asked(&self) -> Vec<String> {
            self.asked.lock().unwrap().clone()
        }
    }

    impl Drop for Site {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
        }
    }

    const PAGE: &[u8] = b"<!DOCTYPE html><title>dry</title><script type=\"module\">import init from './app-0123456789abcdef.js';</script>";
    const SCRIPT: &[u8] = b"export default function init() {}\n";
    const SNIPPET: &[u8] = b"export const a = 1;\n";

    fn first_build(site: &Site) {
        site.publish("0.1.0", &[("index.html", PAGE), ("app-0123456789abcdef.js", SCRIPT), ("snippets/a/inline0.js", SNIPPET)]);
    }

    /// Fetch from the stand-in site; the lines said, and how it ended.
    fn fetched(scratch: &Scratch, site: &Site) -> (Vec<String>, Result<String, String>) {
        let mut lines = Vec::new();
        let ended = fetch(&scratch.state(), Some(&site.address), &mut |line| lines.push(line.to_string()));
        (lines, ended)
    }

    /// The names in `state/web`, hidden ones too.
    fn kept_names(scratch: &Scratch) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(scratch.state().join(KEPT_IN)).map(|entries| entries.flatten().map(|entry| entry.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default();
        names.sort();
        names
    }

    /// The page the server would answer from the state folder now.
    fn served_page(scratch: &Scratch) -> Option<Vec<u8>> {
        let folder = from(&scratch.state(), None).folder()?;
        match read(&folder, "index.html", false, None) {
            Given::File(file) => Some(file.body),
            _ => None,
        }
    }

    #[test]
    fn a_good_build_is_fetched_checked_moved_into_place_and_then_served() {
        let (scratch, site) = (Scratch::new("good"), Site::new());
        first_build(&site);
        let (lines, ended) = fetched(&scratch, &site);
        let done = ended.unwrap();
        assert!(done.starts_with("0.0 MiB in 3 files, checked: version 0.1.0 of dry's page for phones is kept in ") && done.contains("web/current (0.0 MiB unpacked). It took "), "{done}");
        assert_eq!(lines, [format!("Fetching dry's page for phones from {}", site.address), "web.json: version 0.1.0, 0.0 MiB in 3 files".into(), format!("index.html: {} bytes, checked", PAGE.len()), "app-0123456789abcdef.js: 34 bytes, checked".into(), "snippets/a/inline0.js: 20 bytes, checked".into()]);
        assert_eq!(site.asked(), ["/web.json", "/index.html", "/app-0123456789abcdef.js", "/snippets/a/inline0.js"], "the list first, then each file, from the one site");
        // Kept packed, with the list; and nothing of the fetch is left over.
        assert_eq!(kept_names(&scratch), ["current"]);
        let folder = current(&scratch.state());
        for kept in ["index.html.gz", "app-0123456789abcdef.js.gz", "snippets/a/inline0.js.gz", "web.json"] {
            assert!(folder.join(kept).is_file(), "{kept}");
        }
        assert!(!folder.join("index.html").exists(), "only packed");
        // Where the server is told to look, and what it then answers.
        assert!(matches!(from(&scratch.state(), None), From::Fetched { .. }));
        assert_eq!(served_page(&scratch).as_deref(), Some(PAGE));
        let Given::File(script) = read(&folder, "snippets/a/inline0.js", true, None) else { panic!("the snippet is not served") };
        assert!(script.packed && script.varies, "sent as it is kept to a browser that takes gzip");
        assert_eq!(dry_server::static_files::unpacked(&script.body).unwrap(), SNIPPET);
    }

    /// Without them an agent of the page could run no command.
    #[test]
    fn the_files_of_the_linux_machine_are_fetched_with_the_page_and_served() {
        let (scratch, site) = (Scratch::new("machine"), Site::new());
        let listed = |path: &str, bytes: &[u8]| json!({ "path": path, "size": bytes.len(), "sha256": web_build::sha256(bytes) });
        site.answers("index.html", Answer::Bytes(PAGE.to_vec()));
        site.answers("unkernel/tools.js", Answer::Bytes(SCRIPT.to_vec()));
        site.lists(json!({ "version": "0.1.0", "protocol": PROTOCOL, "files": [listed("index.html", PAGE)], "machine": [listed("unkernel/tools.js", SCRIPT)] }));
        assert!(fetched(&scratch, &site).1.unwrap().contains(" in 2 files, checked"));
        let folder = from(&scratch.state(), None).folder().unwrap();
        assert!(matches!(read(&folder, "unkernel/tools.js", false, None), Given::File(file) if file.body == SCRIPT));
        // One of them lost: the build is no longer whole.
        fs::remove_file(folder.join("unkernel/tools.js.gz")).unwrap();
        assert!(web_build::complete(&folder).unwrap_err().contains("lists unkernel/tools.js, which is not kept there"));
    }

    #[test]
    fn a_file_whose_hash_differs_is_not_kept_and_the_build_before_stays() {
        let (scratch, site) = (Scratch::new("hash"), Site::new());
        first_build(&site);
        fetched(&scratch, &site).1.unwrap();
        // A new build is listed, and one of its files is not what the list says.
        let new_page = b"<!DOCTYPE html><title>dry 2</title>";
        site.publish("0.2.0", &[("index.html", new_page), ("app-0123456789abcdef.js", SCRIPT)]);
        site.answers("app-0123456789abcdef.js", Answer::Bytes(b"export default function init() {}!".to_vec()));
        let refused = fetched(&scratch, &site).1.unwrap_err();
        assert_eq!(refused, "app-0123456789abcdef.js: its SHA-256 is not the one web.json lists: a file whose hash differs is not kept. Nothing was changed: the build kept before is still the one served.");
        assert_eq!(kept_names(&scratch), ["current"], "what came of the fetch is removed");
        assert_eq!(served_page(&scratch).as_deref(), Some(PAGE), "the page of the build before");
        let From::Fetched { build, .. } = from(&scratch.state(), None) else { panic!("the build before is gone") };
        assert_eq!((build.version.as_str(), build.files.len()), ("0.1.0", 3));
        // A file longer or shorter than listed is not kept either.
        site.answers("app-0123456789abcdef.js", Answer::Bytes(b"export default function init() {}\n\n".to_vec()));
        assert!(fetched(&scratch, &site).1.unwrap_err().starts_with("app-0123456789abcdef.js: 35 bytes came, and web.json lists 34: a file whose size differs is not kept."));
        site.answers("app-0123456789abcdef.js", Answer::Bytes(Vec::new()));
        assert!(fetched(&scratch, &site).1.unwrap_err().contains("0 bytes came, and web.json lists 34"));
        assert_eq!(served_page(&scratch).as_deref(), Some(PAGE));
        // Once the site is right, the new build takes the old one's place, whole.
        site.answers("app-0123456789abcdef.js", Answer::Bytes(SCRIPT.to_vec()));
        fetched(&scratch, &site).1.unwrap();
        assert_eq!(served_page(&scratch).as_deref(), Some(new_page.as_slice()));
        assert_eq!(kept_names(&scratch), ["current"], "the build before is removed after");
        assert!(!current(&scratch.state()).join("snippets").exists(), "nothing of the build before is left in the new one");
    }

    #[test]
    fn a_list_that_is_refused_is_refused_before_any_file_is_fetched() {
        let hash = web_build::sha256(PAGE);
        let page = json!({ "path": "index.html", "size": PAGE.len(), "sha256": hash });
        let lists = [
            (json!({ "version": "0.1.0", "protocol": PROTOCOL, "files": [page, { "path": "../../host.json", "size": 1, "sha256": hash }] }), "is not a path this app keeps"),
            (json!({ "version": "0.1.0", "protocol": PROTOCOL, "files": [page, { "path": "/etc/passwd", "size": 1, "sha256": hash }] }), "is not a path this app keeps"),
            (json!({ "version": "0.1.0", "protocol": PROTOCOL, "files": [page, { "path": "a/%2e%2e/b", "size": 1, "sha256": hash }] }), "is not a path this app keeps"),
            (json!({ "version": "0.1.0", "protocol": PROTOCOL + 1, "files": [page] }), "this page speaks protocol 2 to a server, and this app's server speaks 1"),
            (json!({ "version": "0.1.0", "protocol": PROTOCOL, "files": [page, { "path": "big.wasm", "size": web_build::MOST_BYTES, "sha256": hash }] }), "and at most 40.0 MiB is fetched"),
            (json!({ "version": "0.1.0", "protocol": PROTOCOL, "files": [{ "path": "app.js", "size": 1, "sha256": hash }] }), "lists no index.html"),
            (json!("not a list"), "web.json does not read"),
        ];
        for (list, why) in lists {
            let (scratch, site) = (Scratch::new("list"), Site::new());
            site.answers("index.html", Answer::Bytes(PAGE.to_vec()));
            site.lists(list);
            let (lines, ended) = fetched(&scratch, &site);
            let refused = ended.unwrap_err();
            assert!(refused.starts_with(&site.address) && refused.contains(why) && refused.ends_with("Nothing was changed: no build is kept."), "{why}: {refused}");
            assert_eq!(site.asked(), ["/web.json"], "{why}: no file was asked for");
            assert_eq!(lines.len(), 1, "{why}: {lines:?}");
            assert!(!scratch.state().join(KEPT_IN).exists(), "{why}: nothing was made in the state folder");
            assert_eq!(from(&scratch.state(), None).folder(), None);
        }
    }

    #[test]
    fn a_fetch_that_dies_half_way_leaves_what_was_served_as_it_was() {
        let (scratch, site) = (Scratch::new("dies"), Site::new());
        // With nothing kept before: nothing is kept after.
        first_build(&site);
        site.answers("app-0123456789abcdef.js", Answer::CutShort(SCRIPT.to_vec()));
        let refused = fetched(&scratch, &site).1.unwrap_err();
        assert!(refused.contains("app-0123456789abcdef.js") && refused.ends_with("Nothing was changed: no build is kept."), "{refused}");
        assert_eq!(kept_names(&scratch), Vec::<String>::new());
        assert_eq!(from(&scratch.state(), None).folder(), None, "half a fetch is never served");
        assert_eq!(site.asked().len(), 3, "it stopped at the file that broke: {:?}", site.asked());
        // With a build kept: it stays, whole, whatever goes wrong after.
        first_build(&site);
        fetched(&scratch, &site).1.unwrap();
        for broken in [Answer::CutShort(SNIPPET.to_vec()), Answer::Status(500), Answer::Status(404), Answer::Redirect("https://example.org/inline0.js".into())] {
            site.answers("snippets/a/inline0.js", broken);
            let refused = fetched(&scratch, &site).1.unwrap_err();
            assert!(refused.ends_with("Nothing was changed: the build kept before is still the one served."), "{refused}");
            assert_eq!(kept_names(&scratch), ["current"]);
            assert_eq!(served_page(&scratch).as_deref(), Some(PAGE));
            assert!(dry_server::web_build::complete(&current(&scratch.state())).is_ok());
        }
    }

    #[test]
    fn a_site_with_no_list_or_a_redirect_is_said_in_a_sentence() {
        let (scratch, site) = (Scratch::new("nolist"), Site::new());
        let refused = fetched(&scratch, &site).1.unwrap_err();
        assert_eq!(refused, format!("{} carries no web.json: it is a build from before the app could fetch it, or not this app's site. Nothing was changed: no build is kept.", site.address));
        // A redirect is never followed: the site cannot send the fetch elsewhere.
        let elsewhere = Site::new();
        first_build(&elsewhere);
        site.answers(LIST, Answer::Redirect(format!("{}web.json", elsewhere.address)));
        let refused = fetched(&scratch, &site).1.unwrap_err();
        assert_eq!(refused, format!("{}web.json answered 302, a redirect, which is not followed. Nothing was changed: no build is kept.", site.address));
        assert_eq!(elsewhere.asked(), Vec::<String>::new(), "nothing was asked of where it pointed");
        site.answers(LIST, Answer::Bytes(vec![b' '; MOST_LIST as usize + 10]));
        assert!(fetched(&scratch, &site).1.unwrap_err().contains("web.json is over 256 KiB"));
    }

    #[test]
    fn plain_http_is_taken_from_this_machine_alone() {
        for own in ["http://127.0.0.1:8000/", "http://127.0.0.1:8000", "http://127.0.0.1/dry/", "http://[::1]:8000/", "http://127.8.9.1:1/"] {
            let source = source(Some(own)).unwrap();
            assert!(source.plain && source.address.ends_with('/') && source.address.starts_with(own.trim_end_matches('/')), "{own}: {source:?}");
        }
        for other in ["http://192.168.1.20:8000/", "http://kaush4l.github.io/dry/", "http://localhost:8000/", "http://0.0.0.0:8000/", "http://127.0.0.1.example.org/", "http://[::ffff:192.168.1.20]:8000/", "http://example.org@127.0.0.1/"] {
            let refused = source(Some(other)).unwrap_err();
            assert!(refused.ends_with("Nothing is fetched."), "{other}: {refused}");
            assert!(refused.contains("plain http:// is taken only from this machine itself") || refused.contains("with no ?, #, @ or space"), "{other}: {refused}");
        }
        // And nothing is asked, or made, for one that is refused.
        let scratch = Scratch::new("plain");
        let mut lines = Vec::new();
        let refused = fetch(&scratch.state(), Some("http://192.168.1.20:8000/"), &mut |line| lines.push(line.to_string())).unwrap_err();
        assert_eq!(refused, "\"http://192.168.1.20:8000/\": plain http:// is taken only from this machine itself (http://127.0.0.1:8000/): everything else is fetched over https://. Nothing is fetched.");
        assert!(lines.is_empty() && !scratch.state().join(KEPT_IN).exists());
    }

    #[test]
    fn the_source_is_https_and_the_published_site_when_none_is_named() {
        assert_eq!(source(None), Ok(Source { address: PUBLISHED.to_string(), plain: false }));
        assert_eq!(source(Some("  ")), Ok(Source { address: PUBLISHED.to_string(), plain: false }));
        assert_eq!(source(Some("https://example.org/dry")), Ok(Source { address: "https://example.org/dry/".into(), plain: false }));
        assert!(PUBLISHED.starts_with("https://") && PUBLISHED.ends_with('/'));
        for odd in ["ftp://example.org/", "file:///etc/", "example.org/dry/", "https://", "https:///dry/", "https://example.org/?a=b", "https://example.org/#x", "https://user@example.org/", "https://example.org/a b/", "https://example.org/\u{1b}[2J", "javascript:alert(1)"] {
            let refused = source(Some(odd)).unwrap_err();
            assert!(refused.ends_with("Nothing is fetched.") && !refused.contains('\u{1b}'), "{odd:?}: {refused}");
        }
    }

    /// The settings of the client itself, read back from it: over
    /// `https://` nothing of the check of the server is switched off.
    #[test]
    fn the_fetch_checks_the_server_as_strictly_as_the_app_does_everywhere() {
        let strict = agent(false);
        let config = strict.config();
        assert!(!config.tls_config().disable_verification(), "the certificate is checked");
        assert!(matches!(config.tls_config().root_certs(), ureq::tls::RootCerts::WebPki), "against the built-in list of authorities, and no other");
        assert!(config.tls_config().use_sni());
        assert!(config.tls_config().client_cert().is_none());
        assert!(matches!(config.tls_config().provider(), ureq::tls::TlsProvider::Rustls));
        assert!(config.https_only(), "nothing but https:// is spoken to the published site");
        assert_eq!(config.max_redirects(), 0, "no redirect is followed");
        assert!(!config.http_status_as_error());
        // For this machine's own address: plain, and through no proxy.
        let plain = agent(true);
        assert!(!plain.config().https_only() && plain.config().proxy().is_none());
        assert_eq!(plain.config().max_redirects(), 0);
        assert!(!plain.config().tls_config().disable_verification());
    }

    #[test]
    fn what_an_ended_fetch_left_behind_is_removed_only_once_it_is_old() {
        let scratch = Scratch::new("left");
        let kept_in = scratch.state().join(KEPT_IN);
        fs::create_dir_all(kept_in.join(".fetching-1-1")).unwrap();
        fs::create_dir_all(kept_in.join("current")).unwrap();
        remove_what_was_left_behind(&kept_in);
        assert_eq!(kept_names(&scratch), [".fetching-1-1", "current"], "it may be a fetch still under way");
        assert_eq!(amount(34), "34 bytes");
        assert_eq!(amount(11_133), "10.9 KiB");
        assert_eq!(amount(21_638_654), "20.6 MiB");
    }
}
