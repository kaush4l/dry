//! Static files: the app's browser build, answered from one folder, so the
//! phone that scanned the QR picture has a page to open. The link in the
//! picture is `https://<this Mac>:<port>/#pair=…`; this is what answers it.
//!
//! ```text
//!   phone ── GET / ──► hosts.rs: its own names only ──► routes: no /v1 route is this
//!                                                            │
//!                       serve ◄──────────────────────────────┘
//!                         │  GET and HEAD only; the path exactly as it was sent
//!                         ▼
//!   asked(path) ── `clean`, the path rule ──► found(folder, path) ──► the file, with its headers
//!        │                                         │  resolved, inside the folder, a plain file
//!        └── not clean ──► 404 not_found           └── none ──► 404 not_found
//! ```
//!
//! **Who may fetch a file: anyone who can reach the server and names it by
//! one of its own names** (`hosts.rs`). No token is asked, and none could
//! be: the page must load before the phone has traded its code for one.
//! That is safe because the page holds no secret. It is the same app that
//! is published on the web for everybody, and the pairing code is in the
//! link's fragment, which a browser never sends. What follows from "anyone":
//!
//! | what must hold                                  | how |
//! |-------------------------------------------------|-----|
//! | no file outside the folder is ever read         | the path rule, then the file's real place is asked of the system and must be inside the folder's real place (`found`) |
//! | the folder is never listed                      | a folder is no plain file, so it is not found; only `/` means a file, `index.html` |
//! | nothing hidden is read                          | no part of a path starts with a dot, before and after links are resolved |
//! | the state folder is never the folder            | the server is given one folder by whoever starts it, and the app refuses to give the state folder, one holding it, or one inside it but the build it fetched (`serve/web.rs` in the app) |
//! | nothing at all is served when no folder is given | `Shared::web` is `None`: `/` is a small page saying so, every other path is 404 as it always was |
//! | a file never takes a route's place              | `/v1` and everything under it is never a file, in any letter case |
//! | a page of this server is never a local program  | `local.rs`: a request with any `Origin` is not local; a page is a paired device, by its token, or nobody |
//!
//! The path rule (`clean`), the one rule, used here for a request and by
//! `web_build.rs` for every path a build lists:
//!
//! 1. only the letters a-z and A-Z, digits, `.`, `-`, `_` and `/`: so no
//!    `%` (nothing percent-encoded is decoded, it is refused), no backslash,
//!    no NUL, no space, nothing outside ASCII;
//! 2. parts between `/` are never empty: no `//`, no `/` at the start (an
//!    absolute path) or at the end (a folder);
//! 3. no part starts with a dot: no `.`, no `..`, no hidden file;
//! 4. at most 512 bytes.
//!
//! Then, on disk: the real place of the file (every link followed) is
//! inside the real place of the folder, no part of it starts with a dot,
//! and it is a plain file.
//!
//! A file may be kept packed: `app.js.gz` beside no `app.js` is `app.js`,
//! gzipped. It is sent as it is, with `Content-Encoding: gzip`, to a
//! browser that takes gzip, and unpacked for one that does not. A build the
//! Mac fetched is kept that way (`web_build.rs`): 8 MiB where it is 24.
//!
//! | header                         | value | why |
//! |--------------------------------|-------|-----|
//! | `Content-Type`                 | by the extension (`kind`) | a `.wasm` must be `application/wasm` to be compiled as it arrives |
//! | `X-Content-Type-Options`       | `nosniff` | the type above is the type |
//! | `Content-Security-Policy`      | `policy` | the page runs its own scripts and reaches its own server, and nothing else |
//! | `Referrer-Policy`              | `no-referrer` | the address of the page goes nowhere |
//! | `Cross-Origin-Resource-Policy` | `same-origin` | no other site's page may embed a file of this one |
//! | `Cache-Control`                | a year and `immutable` for a name with its content's hash in it (Trunk's `app-0123456789abcdef.js`); `no-cache` otherwise | the page is asked for again each time, and what it names never changes |
//! | `ETag`                         | the kept file's size and time | asked again, an unchanged file is `304` with no body |
//! | `Vary: Accept-Encoding`        | for a file kept packed | what is sent depends on what the browser takes |
//!
//! The content policy lets a page run exactly the inline scripts and
//! styles that are in the page itself: each is named by its SHA-256, read
//! from the page as it is sent (`inline`). Nothing is allowed by
//! `'unsafe-inline'`, and no script is taken from another host.
//!
//! Everything but `serve` decides and does nothing, or only reads: each
//! rule is tested without a server.

use crate::routes::{no_route_response, problem_response};
use crate::shared::Shared;
use actix_web::http::header::{ACCEPT_ENCODING, CACHE_CONTROL, CONTENT_ENCODING, CONTENT_SECURITY_POLICY, CONTENT_TYPE, ETAG, IF_NONE_MATCH, REFERRER_POLICY, VARY, X_CONTENT_TYPE_OPTIONS};
use actix_web::http::{Method, StatusCode};
use actix_web::web::{self, Data};
use actix_web::{HttpRequest, HttpResponse, HttpResponseBuilder};
use base64::Engine;
use dry_core::remote::{Code, Problem};
use ring::digest::{SHA256, digest};
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

/// The page `/` means.
pub const INDEX: &str = "index.html";

/// What a file kept packed is named after: `app.js.gz` is `app.js`.
pub const PACKED: &str = ".gz";

/// The longest path taken, in bytes.
pub const MOST_PATH: usize = 512;

/// The most bytes one packed file is unpacked to: ten times any file the
/// app's build holds, so only a file that is not the app's meets it.
const MOST_UNPACKED: u64 = 256 * 1024 * 1024;

/// What `/` answers while the server was given no folder, or one that
/// holds no build: a few plain words for the person holding the phone. No
/// script, no style, nothing fetched.
pub const NOT_FETCHED: &str = "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>dry</title><p>This Mac has not fetched dry's page for phones yet.</p><p>On the Mac: dry web fetch</p></html>\n";

/// The policy of an answer that is no page of the app: nothing loads.
const NOTHING_LOADS: &str = "default-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// The path rule: `path` itself when it is clean, with no `/` in front
/// (`snippets/a/inline0.js`). The module's comment has the four rules.
pub fn clean(path: &str) -> Option<&str> {
    if path.is_empty() || path.len() > MOST_PATH {
        return None;
    }
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_' | b'/');
    if !path.bytes().all(plain) {
        return None;
    }
    let whole = |part: &str| !part.is_empty() && !part.starts_with('.');
    // (`then_some`: the value when the test holds, else `None`.)
    path.split('/').all(whole).then_some(path)
}

/// Whether a request's path is the server's own to answer by a route:
/// `/v1` and everything under it.
fn is_a_route(sent: &str) -> bool {
    sent == "/v1" || sent.starts_with("/v1/")
}

/// The file a request's path asks for, by the path rule: `/` is the page,
/// anything else is the path without its first `/`. `sent` is the path
/// exactly as the request had it: nothing in it is decoded first, so a
/// percent-encoded dot or slash is refused by the rule, not let through it.
pub fn asked(sent: &str) -> Option<&str> {
    let rest = sent.strip_prefix('/')?;
    if rest.is_empty() {
        return Some(INDEX);
    }
    let path = clean(rest)?;
    // The routes' own name is no file, however it is spelled: a disk that
    // takes `V1` for `v1` must not turn one into the other.
    let first = path.split('/').next()?;
    (!first.eq_ignore_ascii_case("v1")).then_some(path)
}

/// Where the file `path` (already clean) really is under `root` (already
/// the folder's real place), and whether it is kept packed. `None` when
/// there is none, when it is no plain file, when a link leads out of the
/// folder, or when any part of where it really is starts with a dot.
pub fn found(root: &Path, path: &str) -> Option<(PathBuf, bool)> {
    for (name, packed) in [(path.to_string(), false), (format!("{path}{PACKED}"), true)] {
        // (`canonicalize`: the system follows every link and gives the
        // real place; it fails when there is nothing there.)
        let Ok(real) = fs::canonicalize(root.join(&name)) else { continue };
        // A link that leads out: nothing is answered, and its packed twin
        // is not looked for either.
        let inside = real.strip_prefix(root).ok()?;
        let shown = |part: Component| matches!(part, Component::Normal(name) if !name.to_string_lossy().starts_with('.'));
        if !inside.components().all(shown) {
            return None;
        }
        if fs::metadata(&real).is_ok_and(|about| about.is_file()) {
            return Some((real, packed));
        }
    }
    None
}

/// The content type of a file, by its extension: exactly what the app's
/// build holds, and bytes for everything else.
pub fn kind(path: &str) -> &'static str {
    let name = path.rsplit('/').next().unwrap_or(path);
    let extension = name.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase());
    match extension.as_deref() {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json",
        Some("png") => "image/png",
        Some("svg") => "image/svg+xml",
        Some("ico") => "image/x-icon",
        Some("ttf") => "font/ttf",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// Whether a file's own name carries the hash of its content, as Trunk
/// names the app's files: `dry-4d597c3f63aeac31.js`,
/// `dry-4d597c3f63aeac31_bg.wasm`. Such a name never means other bytes.
/// (A hash in a folder's name says nothing of the file in it.)
pub fn never_changes(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).as_bytes();
    let hex = |byte: &u8| byte.is_ascii_digit() || (b'a'..=b'f').contains(byte);
    // (`windows(18)`: every run of 18 bytes: a dash, 16 of the hash, and
    // what ends it.)
    name.windows(18).any(|run| run[0] == b'-' && run[1..17].iter().all(hex) && matches!(run[17], b'.' | b'_'))
}

/// How long a browser may keep a file without asking again.
fn cache(path: &str) -> &'static str {
    match never_changes(path) {
        true => "public, max-age=31536000, immutable",
        false => "no-cache",
    }
}

/// Whether a request takes a gzipped answer: its `Accept-Encoding` names
/// `gzip` (or everything, `*`), and not with `q=0`.
pub fn takes_gzip(accept: Option<&str>) -> bool {
    let Some(accept) = accept else { return false };
    accept.split(',').any(|one| {
        let mut parts = one.split(';').map(str::trim);
        let named = parts.next().unwrap_or_default();
        let refused = parts.any(|part| matches!(part.replace(' ', "").as_str(), "q=0" | "q=0.0" | "q=0.00" | "q=0.000"));
        (named.eq_ignore_ascii_case("gzip") || named == "*") && !refused
    })
}

/// The text of every inline `tag` element of a page (`script`: those
/// without a `src`; `style`: every one), as a browser hashes it: what is
/// between the opening tag and the closing one, line ends as `\n`.
/// Comments are passed over, so a tag written in one is no element.
pub fn inline(page: &str, tag: &str) -> Vec<String> {
    let lower = page.to_ascii_lowercase();
    let (opening, closing) = (format!("<{tag}"), format!("</{tag}"));
    let mut texts = Vec::new();
    let mut at = 0;
    while let Some(next) = lower[at..].find('<').map(|found| at + found) {
        if lower[next..].starts_with("<!--") {
            // To the end of the comment, or of the page when it never ends.
            at = lower[next..].find("-->").map_or(page.len(), |end| next + end + 3);
            continue;
        }
        let after_name = next + opening.len();
        let is_the_tag = lower[next..].starts_with(&opening) && lower[after_name..].starts_with(|next: char| next.is_ascii_whitespace() || next == '>' || next == '/');
        if !is_the_tag {
            at = next + 1;
            continue;
        }
        let Some((names, body)) = attributes(&lower, after_name) else { break };
        let end = lower[body..].find(&closing).map_or(page.len(), |found| body + found);
        let text = &page[body..end];
        if !names.iter().any(|name| name == "src") && !text.trim().is_empty() {
            texts.push(text.replace("\r\n", "\n").replace('\r', "\n"));
        }
        at = end;
    }
    texts
}

/// The names of an opening tag's attributes, from just after the tag's
/// name, and where the tag ends (just after its `>`). `None` when the tag
/// never ends. A `>` inside a quoted value does not end it.
fn attributes(lower: &str, from: usize) -> Option<(Vec<String>, usize)> {
    let bytes = lower.as_bytes();
    let mut names = Vec::new();
    let mut at = from;
    loop {
        while bytes.get(at).is_some_and(|byte| byte.is_ascii_whitespace() || *byte == b'/') {
            at += 1;
        }
        if *bytes.get(at)? == b'>' {
            return Some((names, at + 1));
        }
        let start = at;
        while bytes.get(at).is_some_and(|byte| !byte.is_ascii_whitespace() && !matches!(byte, b'=' | b'>' | b'/')) {
            at += 1;
        }
        // (A `=` with no name before it: passed over, so the walk goes on.)
        if at == start {
            at += 1;
            continue;
        }
        names.push(lower[start..at].to_string());
        while bytes.get(at).is_some_and(|byte| byte.is_ascii_whitespace()) {
            at += 1;
        }
        if bytes.get(at) != Some(&b'=') {
            continue;
        }
        at += 1;
        while bytes.get(at).is_some_and(|byte| byte.is_ascii_whitespace()) {
            at += 1;
        }
        match bytes.get(at)? {
            quote @ (b'"' | b'\'') => {
                let closes = lower[at + 1..].find(*quote as char)?;
                at += closes + 2;
            }
            _ => {
                while bytes.get(at).is_some_and(|byte| !byte.is_ascii_whitespace() && *byte != b'>') {
                    at += 1;
                }
            }
        }
    }
}

/// How a content policy names one inline script or style: `'sha256-…'`,
/// the SHA-256 of its text in base64.
pub fn named_by_hash(text: &str) -> String {
    let hash = digest(&SHA256, text.as_bytes());
    format!("'sha256-{}'", base64::engine::general_purpose::STANDARD.encode(hash.as_ref()))
}

/// The content policy sent with a file. `page`: the text of the page it is
/// sent with, when the file is one; its own inline scripts and styles are
/// then let run, each by its hash, and no other.
///
/// | part | lets |
/// |------|------|
/// | `default-src 'none'` | nothing that is not named below |
/// | `script-src 'self' 'wasm-unsafe-eval'` and the hashes | this server's own script files, the app's `.wasm` compiled, the page's own inline scripts |
/// | `style-src 'self'` and the hashes | this server's own style files, the page's own inline styles |
/// | `img-src 'self'`, `font-src 'self'` | pictures and fonts from this server |
/// | `connect-src 'self'` | requests to this server alone: its files and its `/v1/…` |
/// | `worker-src 'self'`, `manifest-src 'self'` | the same, for a worker and a web manifest |
/// | `base-uri 'none'`, `form-action 'none'`, `frame-ancestors 'none'` | no `<base>`, no form sent anywhere, and no other page may show this one inside itself |
pub fn policy(page: Option<&str>) -> String {
    let hashes = |tag: &str| -> String { page.map(|page| inline(page, tag)).unwrap_or_default().iter().map(|text| format!(" {}", named_by_hash(text))).collect() };
    format!(
        "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'{}; style-src 'self'{}; img-src 'self'; font-src 'self'; connect-src 'self'; worker-src 'self'; manifest-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
        hashes("script"),
        hashes("style")
    )
}

/// Unpack gzipped bytes, up to `MOST_UNPACKED`.
pub fn unpacked(packed: &[u8]) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    // (`take`: reads stop there, so a small file made to unpack without
    // end fills no memory.)
    let read = flate2::read::GzDecoder::new(packed).take(MOST_UNPACKED + 1).read_to_end(&mut bytes);
    match read {
        Ok(_) if bytes.len() as u64 > MOST_UNPACKED => Err(format!("it unpacks to more than {} MiB", MOST_UNPACKED / (1024 * 1024))),
        Ok(_) => Ok(bytes),
        Err(problem) => Err(format!("it does not unpack: {problem}")),
    }
}

/// One file, read to be sent.
#[derive(Debug, PartialEq)]
pub struct File {
    /// The bytes sent: packed or not, as `packed` says. Empty when the
    /// browser already has the file (`same`).
    pub body: Vec<u8>,
    /// The body is gzipped.
    pub packed: bool,
    /// The file is kept packed, so what is sent depends on the request.
    pub varies: bool,
    /// What names this file as it is kept now, and as it is sent.
    pub tag: String,
    pub policy: String,
    /// The browser has exactly this already (`If-None-Match`).
    pub same: bool,
}

/// What reading a file for a request gave.
#[derive(Debug, PartialEq)]
pub enum Given {
    /// The folder holds no build: no page in it.
    NoBuild,
    /// The folder holds a build, and not this file.
    Missing,
    /// The file is there and could not be read or unpacked.
    Broken(String),
    File(File),
}

/// Read the file `path` (already clean) from `folder` for a request that
/// takes gzip or not, and holds what `has` names already (`If-None-Match`).
pub fn read(folder: &Path, path: &str, gzip: bool, has: Option<&str>) -> Given {
    let Ok(root) = fs::canonicalize(folder) else { return Given::NoBuild };
    if found(&root, INDEX).is_none() {
        return Given::NoBuild;
    }
    let Some((file, kept_packed)) = found(&root, path) else { return Given::Missing };
    let packed = kept_packed && gzip;
    let Some(tag) = tag(&file, packed) else { return Given::Missing };
    let is_page = kind(path).starts_with("text/html");
    let same = has.is_some_and(|has| names(has, &tag));
    // A page is always read: its policy is made from its own text.
    if same && !is_page {
        return Given::File(File { body: Vec::new(), packed, varies: kept_packed, tag, policy: policy(None), same });
    }
    let kept = match fs::read(&file) {
        Ok(kept) => kept,
        Err(problem) => return Given::Broken(format!("{path}: {problem}")),
    };
    let plain = match (kept_packed, packed && !is_page) {
        (false, _) | (true, true) => None,
        (true, false) => match unpacked(&kept) {
            Ok(plain) => Some(plain),
            Err(problem) => return Given::Broken(format!("{path}: {problem}")),
        },
    };
    let policy = match is_page {
        true => policy(Some(&String::from_utf8_lossy(plain.as_deref().unwrap_or(&kept)))),
        false => policy(None),
    };
    let body = match (same, packed) {
        (true, _) => Vec::new(),
        (false, true) => kept,
        (false, false) => plain.unwrap_or(kept),
    };
    Given::File(File { body, packed, varies: kept_packed, tag, policy, same })
}

/// What names a kept file as it is now: its size and the time it was last
/// written, and whether it is sent packed. A build fetched anew is written
/// anew, so its files are named anew.
fn tag(file: &Path, packed: bool) -> Option<String> {
    let about = fs::metadata(file).ok()?;
    let written = about.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(format!("\"{:x}-{:x}{}\"", about.len(), written.as_nanos(), if packed { "-gz" } else { "" }))
}

/// Whether an `If-None-Match` value names `tag`.
fn names(has: &str, tag: &str) -> bool {
    has.split(',').map(str::trim).any(|one| one == "*" || one.strip_prefix("W/").unwrap_or(one) == tag)
}

/// A header's value as text; `None` when it is missing or not plain text.
fn header<'a>(request: &'a HttpRequest, name: &actix_web::http::header::HeaderName) -> Option<&'a str> {
    request.headers().get(name)?.to_str().ok()
}

/// What answers every request no route took: the file it asks for, when
/// it is a `GET` or a `HEAD` of a clean path under the folder the server
/// was given. Everything else is answered as it was before there were
/// files: `404 not_found`.
pub async fn serve(request: HttpRequest, shared: Data<Shared>) -> HttpResponse {
    // The path as it was sent: nothing percent-encoded is decoded.
    let sent = request.uri().path().to_string();
    let reads = matches!(*request.method(), Method::GET | Method::HEAD);
    if !reads || is_a_route(&sent) {
        return no_route_response();
    }
    let Some(folder) = shared.web() else { return nothing_kept(&sent) };
    let Some(path) = asked(&sent).map(str::to_string) else { return no_file() };
    let gzip = takes_gzip(header(&request, &ACCEPT_ENCODING));
    let has = header(&request, &IF_NONE_MATCH).map(str::to_string);
    let wanted = path.clone();
    // (`web::block`: the reading is done on a thread kept for work that
    // waits on the disk, so the server's own thread answers others meanwhile.)
    let given = web::block(move || read(&folder, &wanted, gzip, has.as_deref())).await;
    match given {
        Ok(Given::File(file)) => sent_file(&path, file),
        Ok(Given::NoBuild) => nothing_kept(&sent),
        Ok(Given::Missing) => no_file(),
        Ok(Given::Broken(why)) => problem_response(Problem::new(Code::Internal, format!("The server could not read a file of its page: {why}"))),
        Err(_) => problem_response(Problem::new(Code::Internal, "The server could not read a file of its page.")),
    }
}

/// A file as its answer: `200` with its bytes, or `304` with none.
fn sent_file(path: &str, file: File) -> HttpResponse {
    let mut answer = HttpResponse::build(if file.same { StatusCode::NOT_MODIFIED } else { StatusCode::OK });
    guarded(&mut answer, &file.policy);
    answer.insert_header((CACHE_CONTROL, cache(path))).insert_header((ETAG, file.tag));
    if file.varies {
        answer.insert_header((VARY, "Accept-Encoding"));
    }
    if file.same {
        return answer.finish();
    }
    answer.insert_header((CONTENT_TYPE, kind(path)));
    if file.packed {
        answer.insert_header((CONTENT_ENCODING, "gzip"));
    }
    answer.body(file.body)
}

/// The headers every answer made here carries, a file or not.
fn guarded(answer: &mut HttpResponseBuilder, policy: &str) {
    answer
        .insert_header((X_CONTENT_TYPE_OPTIONS, "nosniff"))
        .insert_header((CONTENT_SECURITY_POLICY, policy))
        .insert_header((REFERRER_POLICY, "no-referrer"))
        .insert_header(("cross-origin-resource-policy", "same-origin"));
}

/// No folder, or no build in it: `/` says so to the person holding the
/// phone, in a page; every other path is answered as it always was.
fn nothing_kept(sent: &str) -> HttpResponse {
    if sent != "/" {
        return no_route_response();
    }
    let mut answer = HttpResponse::build(StatusCode::NOT_FOUND);
    guarded(&mut answer, NOTHING_LOADS);
    answer.insert_header((CACHE_CONTROL, "no-store")).insert_header((CONTENT_TYPE, "text/html; charset=utf-8")).body(NOT_FETCHED)
}

/// The refusal for a path that is no file here: not clean, not there, a
/// folder, a link that leads out. One sentence for all, which says nothing
/// of which it was.
fn no_file() -> HttpResponse {
    problem_response(Problem::new(Code::NotFound, "This server has no such file."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::MemoryDevices;
    use crate::routes::app;
    use actix_web::body::to_bytes;
    use actix_web::dev::ServiceResponse;
    use actix_web::rt;
    use actix_web::test::{TestRequest, call_service, init_service, read_body_json};
    use dry_core::instances::fixture::{Still, asking};
    use std::io::Write;
    use std::sync::Arc;

    const HOST: (&str, &str) = ("host", "127.0.0.1:8443");

    /// A folder of this test's own, under the system's temporary one, with
    /// a build in `web/` and a secret beside it, in `state/`.
    struct Scratch {
        folder: PathBuf,
    }

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let folder = std::env::temp_dir().join(format!("dry-static-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(folder.join("web/snippets/dry-0f1e2d3c4b5a6978")).unwrap();
            fs::create_dir_all(folder.join("web/dir")).unwrap();
            fs::create_dir_all(folder.join("state")).unwrap();
            let scratch = Scratch { folder };
            scratch.write("web/index.html", PAGE.as_bytes());
            scratch.write("web/dry-4d597c3f63aeac31.js", b"export default 1;\n");
            scratch.write("web/snippets/dry-0f1e2d3c4b5a6978/inline0.js", b"export const a = 1;\n");
            scratch.write("web/dir/inner.css", b"body { margin: 0 }\n");
            scratch.write("web/.hidden", b"hidden\n");
            scratch.write("web/v1", b"a file named as the routes are\n");
            scratch.write("state/host.json", b"{\"token\":\"secret\"}\n");
            scratch
        }

        fn write(&self, name: &str, bytes: &[u8]) {
            fs::write(self.folder.join(name), bytes).unwrap();
        }

        /// Keep `name` packed, and only packed.
        fn pack(&self, name: &str, bytes: &[u8]) {
            let mut packer = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            packer.write_all(bytes).unwrap();
            self.write(&format!("{name}.gz"), &packer.finish().unwrap());
        }

        fn web(&self) -> PathBuf {
            self.folder.join("web")
        }

        /// A server's shared state that listens on 8443 and serves `web/`.
        fn shared(&self) -> Data<Shared> {
            shared(Some(self.web()))
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.folder);
        }
    }

    const PAGE: &str = "<!DOCTYPE html>\n<html><head><style>body { margin: 0 }</style>\n<script type=\"module\">\nimport init from '/dry-4d597c3f63aeac31.js';\n</script></head><body><script>const a = 1;</script></body></html>\n";

    fn shared(web: Option<PathBuf>) -> Data<Shared> {
        let shared = Shared::new("Studio Mac", Arc::new(Still::new(vec![asking()])), Arc::new(MemoryDevices::new()), Arc::new(crate::Fixed { may_start: false })).serving(web);
        shared.listens_on(8443);
        Data::new(shared)
    }

    /// What the whole app (the check of the host, then the routes, then
    /// the files) answers one request.
    fn answered(shared: &Data<Shared>, request: TestRequest) -> (u16, Vec<(String, String)>, Vec<u8>) {
        let shared = shared.clone();
        rt::System::new().block_on(async move {
            let app = init_service(app(shared)).await;
            let answered: ServiceResponse = call_service(&app, request.to_request()).await;
            let status = answered.status().as_u16();
            let headers = answered.headers().iter().map(|(name, value)| (name.to_string(), value.to_str().unwrap_or_default().to_string())).collect();
            let body = to_bytes(answered.into_body()).await.map(|body| body.to_vec()).unwrap_or_default();
            (status, headers, body)
        })
    }

    fn get(shared: &Data<Shared>, path: &str) -> (u16, Vec<(String, String)>, Vec<u8>) {
        answered(shared, TestRequest::get().uri(path).insert_header(HOST))
    }

    fn value<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
        headers.iter().find(|(header, _)| header == name).map(|(_, value)| value.as_str())
    }

    #[test]
    fn the_path_rule_takes_plain_names_and_refuses_every_trick() {
        for good in ["index.html", "dry-4d597c3f63aeac31_bg.wasm", "snippets/dry-0f1e2d3c4b5a6978/inline0.js", "a/b/c.D-e_f.1"] {
            assert_eq!(clean(good), Some(good), "{good}");
        }
        let long = "a".repeat(MOST_PATH + 1);
        for bad in [
            "", "/", "/etc/passwd", "a//b", "a/", "/a", "..", ".", "../state/host.json", "a/../../b", "a/./b", ".hidden", "a/.hidden", "..a", "a/..namedfork/rsrc",
            "a\\b", "..\\state", "a\0b", "a b", "a%2fb", "%2e%2e/x", "..%2f..%2fstate/host.json", "a?b", "a#b", "a:b", "~a", "a*", "é.js", "a\nb", long.as_str(),
        ] {
            assert_eq!(clean(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_request_asks_for_the_page_or_a_clean_path_and_never_for_a_route() {
        assert_eq!(asked("/"), Some("index.html"));
        assert_eq!(asked("/index.html"), Some("index.html"));
        assert_eq!(asked("/dir/inner.css"), Some("dir/inner.css"));
        for refused in ["", "index.html", "//etc/passwd", "/../state/host.json", "/..%2f..%2fstate/host.json", "/%2e%2e/x", "/a/../../b", "/.hidden", "/dir/", "/a\\b", "/a\0b", "/%00", "/v1", "/V1", "/v1/hello", "/V1/hello"] {
            assert_eq!(asked(refused), None, "{refused:?}");
        }
    }

    #[test]
    fn every_hostile_path_is_404_and_none_reads_outside_the_folder() {
        let scratch = Scratch::new("hostile");
        // A link inside the folder that leads out of it, to the secret.
        std::os::unix::fs::symlink(scratch.folder.join("state/host.json"), scratch.web().join("link.json")).unwrap();
        std::os::unix::fs::symlink(scratch.folder.join("state"), scratch.web().join("linked")).unwrap();
        // A link to a hidden file inside the folder: where it really is counts.
        std::os::unix::fs::symlink(scratch.web().join(".hidden"), scratch.web().join("shown.txt")).unwrap();
        let shared = scratch.shared();
        for hostile in [
            "/../state/host.json", "/..%2f..%2fstate/host.json", "/%2e%2e/x", "/%2e%2e/state/host.json", "//etc/passwd", "/a/../../b", "/.hidden", "/dir/", "/dir", "/snippets",
            "/link.json", "/linked/host.json", "/shown.txt", "/%00", "/a%00.js", "/dir%2finner.css", "/index.html%00", "/index.html/", "/nope.js", "/state/host.json", "/V1",
        ] {
            let (status, _, body) = get(&shared, hostile);
            assert_eq!(status, 404, "{hostile}");
            let said = String::from_utf8_lossy(&body);
            assert!(said.contains("\"code\":\"not_found\""), "{hostile}: the usual shape: {said}");
            assert!(!said.contains("secret") && !said.contains("hidden"), "{hostile}: {said}");
        }
        // A good nested path is served.
        let (status, headers, body) = get(&shared, "/dir/inner.css");
        assert_eq!((status, body.as_slice()), (200, b"body { margin: 0 }\n".as_slice()));
        assert_eq!(value(&headers, "content-type"), Some("text/css; charset=utf-8"));
        let (status, _, body) = get(&shared, "/snippets/dry-0f1e2d3c4b5a6978/inline0.js");
        assert_eq!((status, body.as_slice()), (200, b"export const a = 1;\n".as_slice()));
        // A link that stays inside the folder is the file it leads to.
        std::os::unix::fs::symlink(scratch.web().join("dir/inner.css"), scratch.web().join("same.css")).unwrap();
        assert_eq!(get(&shared, "/same.css").0, 200);
    }

    #[test]
    fn a_backslash_or_a_nul_is_refused_before_any_file_is_looked_for() {
        // A request line cannot carry these as they are, so they are given
        // to the rule itself, as the path a request would have had.
        let scratch = Scratch::new("odd");
        let root = fs::canonicalize(scratch.web()).unwrap();
        for odd in ["/..\\state\\host.json", "/a\\..\\..\\state/host.json", "/index.html\0.js", "/\0"] {
            assert_eq!(asked(odd), None, "{odd:?}");
        }
        // And had one been let through, where it really is would still count.
        assert_eq!(found(&root, "../state/host.json"), None);
        assert_eq!(found(&root, "dir"), None, "a folder is no file");
        assert!(found(&root, "index.html").is_some());
    }

    #[test]
    fn every_route_answers_as_before_and_a_file_named_v1_is_never_served() {
        let scratch = Scratch::new("routes");
        let (with, without) = (scratch.shared(), shared(None));
        for path in ["/v1/hello", "/v1", "/v1/", "/v1/nope", "/v1/instances", "/v1/pairing", "/v1/devices", "/v1/events", "/v1/sessions"] {
            let (one, other) = (get(&with, path), get(&without, path));
            assert_eq!((one.0, &one.2), (other.0, &other.2), "{path}: the same with a folder as without");
            assert!(!String::from_utf8_lossy(&one.2).contains("a file named as the routes are"), "{path}");
        }
        assert_eq!(get(&with, "/v1/hello").0, 200);
        let (status, _, body) = get(&with, "/v1");
        assert_eq!(status, 404);
        assert_eq!(String::from_utf8_lossy(&body), r#"{"error":"This server has no such route. Routes start with /v1/.","code":"not_found"}"#);
        // No file answers anything but a GET or a HEAD.
        for method in [Method::POST, Method::PUT, Method::DELETE, Method::PATCH, Method::OPTIONS] {
            for path in ["/", "/index.html", "/dir/inner.css"] {
                let (status, headers, body) = answered(&with, TestRequest::default().method(method.clone()).uri(path).insert_header(HOST));
                assert_eq!(status, 404, "{method} {path}");
                assert!(String::from_utf8_lossy(&body).contains("no such route"), "{method} {path}");
                assert_eq!(value(&headers, "content-security-policy"), None);
            }
        }
        // A HEAD is a GET's headers.
        let (status, headers, _) = answered(&with, TestRequest::default().method(Method::HEAD).uri("/index.html").insert_header(HOST));
        assert_eq!((status, value(&headers, "content-type")), (200, Some("text/html; charset=utf-8")));
    }

    #[test]
    fn each_extension_has_its_content_type() {
        let types = [
            ("index.html", "text/html; charset=utf-8"), ("a.js", "text/javascript; charset=utf-8"), ("a.mjs", "text/javascript; charset=utf-8"), ("dry_bg.wasm", "application/wasm"),
            ("a.css", "text/css; charset=utf-8"), ("web.json", "application/json"), ("a.png", "image/png"), ("a.svg", "image/svg+xml"), ("a.ico", "image/x-icon"), ("a.ttf", "font/ttf"),
            ("a.woff2", "font/woff2"), ("root.erofs", "application/octet-stream"), ("a.gz", "application/octet-stream"), ("LICENSE", "application/octet-stream"), ("dir.html/a", "application/octet-stream"),
            ("A.HTML", "text/html; charset=utf-8"),
        ];
        for (path, expected) in types {
            assert_eq!(kind(path), expected, "{path}");
        }
    }

    #[test]
    fn a_file_is_sent_with_its_guarding_headers_and_its_cache_line() {
        let scratch = Scratch::new("headers");
        let shared = scratch.shared();
        let (status, headers, body) = get(&shared, "/");
        assert_eq!((status, body.as_slice()), (200, PAGE.as_bytes()));
        assert_eq!(value(&headers, "content-type"), Some("text/html; charset=utf-8"));
        assert_eq!(value(&headers, "x-content-type-options"), Some("nosniff"));
        assert_eq!(value(&headers, "referrer-policy"), Some("no-referrer"));
        assert_eq!(value(&headers, "cross-origin-resource-policy"), Some("same-origin"));
        assert_eq!(value(&headers, "cache-control"), Some("no-cache"), "the page is asked for again each time");
        assert_eq!(value(&headers, "content-encoding"), None);
        assert_eq!(value(&headers, "vary"), None, "kept plain, so one answer for all");
        assert_eq!(value(&headers, "access-control-allow-origin"), None, "no other site's page reads a file");
        // The page's own policy names its own inline scripts and style.
        let sent = value(&headers, "content-security-policy").unwrap();
        assert_eq!(sent, policy(Some(PAGE)));
        // A name with its content's hash in it never means other bytes.
        let (_, headers, _) = get(&shared, "/dry-4d597c3f63aeac31.js");
        assert_eq!(value(&headers, "cache-control"), Some("public, max-age=31536000, immutable"));
        assert_eq!(value(&headers, "content-type"), Some("text/javascript; charset=utf-8"));
        assert_eq!(value(&headers, "content-security-policy").map(str::to_string), Some(policy(None)));
        // A hash in a folder's name says nothing of the file in it.
        let (_, headers, _) = get(&shared, "/snippets/dry-0f1e2d3c4b5a6978/inline0.js");
        assert_eq!(value(&headers, "cache-control"), Some("no-cache"));
    }

    #[test]
    fn only_a_name_with_the_hash_of_its_content_never_changes() {
        for hashed in ["dry-4d597c3f63aeac31.js", "dry-4d597c3f63aeac31_bg.wasm", "a/b/style-0123456789abcdef.css"] {
            assert!(never_changes(hashed), "{hashed}");
        }
        for plain in ["index.html", "web.json", "dry.js", "dry-4d597c3f63aeac3.js", "dry-4D597C3F63AEAC31.js", "dry-4d597c3f63aeac31", "snippets/dry-0f1e2d3c4b5a6978/inline0.js", "dry-zzzzzzzzzzzzzzzz.js"] {
            assert!(!never_changes(plain), "{plain}");
        }
    }

    #[test]
    fn the_policy_lets_the_app_run_and_nothing_load_from_elsewhere() {
        let sent = policy(Some(PAGE));
        assert!(sent.starts_with("default-src 'none'; script-src 'self' 'wasm-unsafe-eval' 'sha256-"), "{sent}");
        for part in ["connect-src 'self'", "img-src 'self'", "font-src 'self'", "base-uri 'none'", "form-action 'none'", "frame-ancestors 'none'"] {
            assert!(sent.split("; ").any(|one| one == part), "{part} in {sent}");
        }
        for never in ["unsafe-inline", "'unsafe-eval'", "http:", "https:", "*", "data:", "blob:"] {
            assert!(!sent.contains(never), "{never} in {sent}");
        }
        // Each inline script and style of the page, by the SHA-256 of its text.
        let module = "\nimport init from '/dry-4d597c3f63aeac31.js';\n";
        assert_eq!(inline(PAGE, "script"), [module, "const a = 1;"]);
        assert_eq!(inline(PAGE, "style"), ["body { margin: 0 }"]);
        let scripts = sent.split("; ").find(|part| part.starts_with("script-src")).unwrap();
        assert!(scripts.contains(&named_by_hash(module)) && scripts.contains(&named_by_hash("const a = 1;")), "{scripts}");
        let styles = sent.split("; ").find(|part| part.starts_with("style-src")).unwrap();
        assert_eq!(styles, format!("style-src 'self' {}", named_by_hash("body { margin: 0 }")));
        // SHA-256 of "abc", from the standard's own example, in base64.
        assert_eq!(named_by_hash("abc"), "'sha256-ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0='");
        // A file that is no page lets no inline script run at all.
        assert_eq!(policy(None), "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self'; font-src 'self'; connect-src 'self'; worker-src 'self'; manifest-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'");
    }

    #[test]
    fn only_a_real_inline_element_is_read_from_a_page() {
        let page = "<!-- <script>in a comment</script> -->\n<SCRIPT src=\"a.js\"></SCRIPT><script src='b.js'>ignored by a browser</script>\n<script data-a=\"x > y\" type=module>one</script><script>\r\ntwo\r\n</script><script></script><script >  </script><scripted>no</scripted><style media=\"all\">s</style><script async>three";
        assert_eq!(inline(page, "script"), ["one", "\ntwo\n", "three"]);
        assert_eq!(inline(page, "style"), ["s"]);
        assert_eq!(inline("<script", "script"), Vec::<String>::new(), "a tag that never ends");
        assert_eq!(inline("no tags at all", "script"), Vec::<String>::new());
    }

    /// The real page's own scripts pass the policy made for it: the source
    /// page always, and the page Trunk built from it when
    /// `DRY_REAL_DIST` names the folder it was built into
    /// (`DRY_REAL_DIST=$PWD/dist cargo test -p dry-server`). Asked for by
    /// name, since a `dist/` that `trunk serve` is rewriting cannot be
    /// read reliably by a test that runs beside it.
    #[test]
    fn the_apps_own_page_passes_the_policy_made_for_it() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut pages = vec![(root.join("crates/app/index.html"), 2)];
        if let Ok(built) = std::env::var("DRY_REAL_DIST") {
            // Trunk adds the module script that starts the app.
            pages.push((PathBuf::from(built).join("index.html"), 3));
        }
        for (file, at_least) in pages {
            let page = fs::read_to_string(&file).unwrap();
            let sent = policy(Some(&page));
            let scripts = sent.split("; ").find(|part| part.starts_with("script-src")).unwrap();
            // Found here another way: by the lines each script is known by.
            let mut seen = 0;
            for opening in ["<script>", "<script type=\"module\">"] {
                for piece in page.split(opening).skip(1) {
                    // (A comment may name a tag: only what a closing tag ends is a script.)
                    let Some((text, _)) = piece.split_once("</script>") else { continue };
                    if text.contains("-->") {
                        continue;
                    }
                    seen += 1;
                    assert!(scripts.contains(&named_by_hash(text)), "{}: a script of the page is not let run: {}", file.display(), text.lines().find(|line| !line.trim().is_empty()).unwrap_or_default());
                }
            }
            assert!(seen >= at_least, "{}: {seen} inline scripts found, {at_least} expected", file.display());
            assert_eq!(inline(&page, "script").len(), seen, "{}", file.display());
            assert!(inline(&page, "script").iter().any(|text| text.contains("dryKernel")), "the script that starts the app");
            if at_least == 3 {
                assert!(inline(&page, "script").iter().any(|text| text.contains("import init")), "Trunk's own module script");
            }
            // Its inline styles too.
            let styles = sent.split("; ").find(|part| part.starts_with("style-src")).unwrap();
            assert_eq!(styles.matches("'sha256-").count(), inline(&page, "style").len(), "{}: {styles}", file.display());
            // And it names no script, style or picture of another host.
            for elsewhere in ["src=\"http", "href=\"http", "src='http", "href='http", "url(http"] {
                assert!(!page.contains(elsewhere), "{}: {elsewhere}", file.display());
            }
        }
    }

    #[test]
    fn a_file_kept_packed_is_sent_packed_only_to_a_request_that_takes_gzip() {
        let scratch = Scratch::new("packed");
        let wasm = vec![7u8; 100_000];
        scratch.pack("web/dry-4d597c3f63aeac31_bg.wasm", &wasm);
        let shared = scratch.shared();
        let gzip = |accept: &str| answered(&shared, TestRequest::get().uri("/dry-4d597c3f63aeac31_bg.wasm").insert_header(HOST).insert_header(("accept-encoding", accept)));
        let (status, headers, body) = gzip("gzip, deflate, br");
        assert_eq!(status, 200);
        assert_eq!(value(&headers, "content-encoding"), Some("gzip"));
        assert_eq!(value(&headers, "content-type"), Some("application/wasm"));
        assert_eq!(value(&headers, "vary"), Some("Accept-Encoding"));
        assert!(body.len() < 1000, "sent as it is kept: {} bytes", body.len());
        assert_eq!(unpacked(&body).unwrap(), wasm);
        // Not taken: unpacked here, and said to vary all the same.
        for accept in ["identity", "br", "gzip;q=0", "deflate, gzip; q=0.0"] {
            let (status, headers, body) = gzip(accept);
            assert_eq!((status, value(&headers, "content-encoding")), (200, None), "{accept}");
            assert_eq!(value(&headers, "vary"), Some("Accept-Encoding"));
            assert_eq!(body, wasm, "{accept}");
        }
        let (_, headers, body) = get(&shared, "/dry-4d597c3f63aeac31_bg.wasm");
        assert_eq!((value(&headers, "content-encoding"), body == wasm), (None, true), "no Accept-Encoding at all");
        // A packed page: its policy is made from its text, not its packed bytes.
        fs::remove_file(scratch.web().join("index.html")).unwrap();
        scratch.pack("web/index.html", PAGE.as_bytes());
        let (status, headers, body) = answered(&shared, TestRequest::get().uri("/").insert_header(HOST).insert_header(("accept-encoding", "gzip")));
        assert_eq!((status, value(&headers, "content-encoding")), (200, Some("gzip")));
        assert_eq!(unpacked(&body).unwrap(), PAGE.as_bytes());
        assert_eq!(value(&headers, "content-security-policy").map(str::to_string), Some(policy(Some(PAGE))));
        let (_, headers, body) = get(&shared, "/");
        assert_eq!((body.as_slice(), value(&headers, "content-security-policy").map(str::to_string)), (PAGE.as_bytes(), Some(policy(Some(PAGE)))));
        // A file that says it is packed and is not: a sentence, never its bytes.
        scratch.write("web/broken.js.gz", b"not gzip at all");
        let (status, _, body) = get(&shared, "/broken.js");
        assert_eq!(status, 500);
        assert!(String::from_utf8_lossy(&body).contains("does not unpack"), "{}", String::from_utf8_lossy(&body));
    }

    #[test]
    fn what_takes_gzip_is_read_from_the_header() {
        for takes in ["gzip", "GZIP", "gzip, deflate, br", "deflate,gzip;q=0.5", "*", "br, *;q=0.1"] {
            assert!(takes_gzip(Some(takes)), "{takes}");
        }
        for not in ["", "identity", "br", "gzip;q=0", "gzip; q=0.0", "xgzip", "gzipped"] {
            assert!(!takes_gzip(Some(not)), "{not}");
        }
        assert!(!takes_gzip(None));
    }

    #[test]
    fn a_file_the_browser_already_has_is_304_with_no_body() {
        let scratch = Scratch::new("same");
        let shared = scratch.shared();
        let (_, headers, _) = get(&shared, "/dir/inner.css");
        let tag = value(&headers, "etag").unwrap().to_string();
        assert!(tag.starts_with('"') && tag.ends_with('"'), "{tag}");
        let again = |has: &str| answered(&shared, TestRequest::get().uri("/dir/inner.css").insert_header(HOST).insert_header(("if-none-match", has)));
        let (status, headers, body) = again(&tag);
        assert_eq!((status, body.len()), (304, 0));
        assert_eq!(value(&headers, "etag"), Some(tag.as_str()));
        assert_eq!(value(&headers, "x-content-type-options"), Some("nosniff"));
        assert_eq!(again(&format!("\"other\", W/{tag}")).0, 304);
        assert_eq!(again("\"other\"").0, 200);
        // The page too, with the policy made from it.
        let (_, headers, _) = get(&shared, "/");
        let tag = value(&headers, "etag").unwrap().to_string();
        let (status, headers, body) = answered(&shared, TestRequest::get().uri("/").insert_header(HOST).insert_header(("if-none-match", tag.as_str())));
        assert_eq!((status, body.len()), (304, 0));
        assert_eq!(value(&headers, "content-security-policy").map(str::to_string), Some(policy(Some(PAGE))));
    }

    #[test]
    fn with_no_folder_the_page_says_what_to_do_and_nothing_else_is_served() {
        let none = shared(None);
        let (status, headers, body) = get(&none, "/");
        assert_eq!(status, 404);
        let said = String::from_utf8_lossy(&body).to_string();
        assert!(said.contains("This Mac has not fetched dry's page for phones yet.") && said.contains("On the Mac: dry web fetch"), "{said}");
        assert!(!said.contains("<script") && !said.contains("<style") && !said.contains("http"), "a plain page: {said}");
        assert!(said.len() < 400, "{} bytes", said.len());
        assert_eq!(value(&headers, "content-type"), Some("text/html; charset=utf-8"));
        assert_eq!(value(&headers, "content-security-policy"), Some(NOTHING_LOADS));
        assert_eq!(value(&headers, "x-content-type-options"), Some("nosniff"));
        assert_eq!(value(&headers, "cache-control"), Some("no-store"));
        for path in ["/index.html", "/dry-4d597c3f63aeac31.js", "/web.json", "/dir/inner.css", "/favicon.ico"] {
            let (status, _, body) = get(&none, path);
            assert_eq!(status, 404, "{path}");
            assert_eq!(String::from_utf8_lossy(&body), r#"{"error":"This server has no such route. Routes start with /v1/.","code":"not_found"}"#, "{path}: as it always was");
        }
        // A folder that holds no page is no build: the same.
        let scratch = Scratch::new("empty");
        fs::remove_file(scratch.web().join("index.html")).unwrap();
        let empty = scratch.shared();
        assert!(String::from_utf8_lossy(&get(&empty, "/").2).contains("dry web fetch"));
        assert_eq!(get(&empty, "/dir/inner.css").0, 404, "nothing of a folder without a page");
        // A folder that is not there: the same.
        let gone = shared(Some(scratch.folder.join("nowhere")));
        assert!(String::from_utf8_lossy(&get(&gone, "/").2).contains("dry web fetch"));
        // Given a folder while it listens, the server answers from it.
        let later = shared(None);
        let full = Scratch::new("later");
        later.serve_web(Some(full.web()));
        assert_eq!(get(&later, "/").0, 200);
        later.serve_web(None);
        assert_eq!(get(&later, "/").0, 404);
    }

    #[test]
    fn a_request_that_names_another_host_gets_no_file() {
        let scratch = Scratch::new("hosts");
        let shared = scratch.shared();
        for path in ["/", "/index.html", "/dir/inner.css"] {
            for foreign in ["evil.example:8443", "evil.example", "127.0.0.1:9000", "192.0.2.1:8443"] {
                let answered = rt::System::new().block_on(async {
                    let app = init_service(app(shared.clone())).await;
                    let refused = call_service(&app, TestRequest::get().uri(path).insert_header(("host", foreign)).to_request()).await;
                    assert_eq!(refused.status(), 403, "{foreign} {path}");
                    read_body_json::<Problem, _>(refused).await
                });
                assert_eq!(answered.code, Code::HostRefused, "{foreign} {path}");
            }
        }
        assert_eq!(get(&shared, "/").0, 200);
        assert_eq!(answered(&shared, TestRequest::get().uri("/").insert_header(("host", "localhost:8443"))).0, 200);
    }
}
