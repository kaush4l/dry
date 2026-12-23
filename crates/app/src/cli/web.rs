//! `dry web`: the page this machine's server answers a phone's browser
//! with (the app's browser build, which the phone that scans the QR
//! picture opens). `status` says which is kept; `fetch` fetches it, once.
//!
//! ```text
//!   dry web fetch ──► this program fetches, into state/web/ (`serve/web_fetch.rs`): each step on stderr as it happens
//!        │               web.json, then every file, each checked; moved into place when all are in
//!        ├── a host runs here ──► tool web_client, through it: the host looks, and serves the build from the next request
//!        └── none runs        ──► the next host serves it
//!   dry web status ──► a host runs here: tool web_client, in the host's own words (its DRY_WEB counts, not this program's)
//!                      none runs: what one started now would serve
//! ```
//!
//! `fetch` is the one command that does its work itself, and asks no host
//! to: the fetch takes as long as the line to the site allows, and a host
//! answers one request at a time. What it writes is no document of the
//! state: a folder of files that only the server reads, moved into place
//! whole. A host notices it at its next look, which this command asks for.
//!
//! Nothing is fetched by itself, by any command or host: only here, and by
//! the tool `fetch_web_client`, when the person asks.

use std::path::Path;

use dry_core::remote::Done;
use serde_json::json;

use super::reach::{self, Called};
use super::{Failed, Says, serve};
use crate::serve::{web, web_fetch};

/// What `dry web` is asked to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Asked {
    Status,
    Fetch,
}

/// Do `dry web status` or `dry web fetch` for the state in `folder`.
pub fn web(folder: &Path, asked: Asked, as_json: bool, says: &mut Says) -> Result<(), Failed> {
    let done = match asked {
        Asked::Status => status(folder, says),
        Asked::Fetch => fetch(folder, web_fetch::asked_from().as_deref(), says)?,
    };
    match as_json {
        true => says.json(&Done { done }),
        false => says.line(&done),
    }
}

/// Which page is served: the host's own words when one runs, else what
/// one started now would serve.
fn status(folder: &Path, says: &mut Says) -> String {
    match from_the_host(folder) {
        Some(words) => words,
        None => {
            says.note(&format!("dry: no host runs the state in {}: this is what one started now would serve.", folder.display()));
            web::said(folder, web::named().as_deref())
        }
    }
}

/// Fetch the page from `from` (else the published site), saying each step
/// as it happens; then have a running host look, so it serves the build.
/// Gives the last line: what is kept now.
pub fn fetch(folder: &Path, from: Option<&str>, says: &mut Says) -> Result<String, Failed> {
    let done = web_fetch::fetch(folder, from, &mut |line| says.note(line)).map_err(Failed::refused)?;
    match from_the_host(folder) {
        Some(words) => says.note(&format!("The host here serves it now. {words}")),
        None => says.note(&format!("No host runs the state in {}: the next one serves it.", folder.display())),
    }
    Ok(done)
}

/// What the host of `folder` says of its page, when one runs: asking has
/// it look, so a build just fetched is served from then on.
fn from_the_host(folder: &Path) -> Option<String> {
    let host = serve::answering(folder)?.host().ok()?;
    match reach::call(&host, folder, "web_client", json!({})).ok()? {
        Called::Said(words) => Some(words),
        Called::Lost(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::hosted::Hosted;
    use dry_server::web_build;
    use std::fs;

    /// Keep a whole build of one page in the state folder, as a fetch does.
    fn keep_a_build(state: &Path, page: &[u8]) {
        let folder = web::current(state);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("index.html.gz"), web_build::packed(page).unwrap()).unwrap();
        let list = json!({ "version": "0.1.0", "protocol": dry_core::remote::PROTOCOL, "files": [{ "path": "index.html", "size": page.len(), "sha256": web_build::sha256(page) }] });
        fs::write(folder.join(web_build::LIST), list.to_string()).unwrap();
    }

    fn said_of(folder: &Path, asked: Asked, as_json: bool) -> (Result<(), Failed>, String, String) {
        let (mut result, mut notes) = (Vec::new(), Vec::new());
        let ended = web(folder, asked, as_json, &mut Says { result: &mut result, notes: &mut notes });
        (ended, String::from_utf8_lossy(&result).to_string(), String::from_utf8_lossy(&notes).to_string())
    }

    #[test]
    fn with_no_host_status_says_what_one_would_serve_and_refuses_nothing() {
        let folder = std::env::temp_dir().join(format!("dry-cli-web-{}", std::process::id())).join("state");
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let (ended, result, notes) = said_of(&folder, Asked::Status, false);
        assert_eq!(ended, Ok(()));
        assert!(notes.starts_with("dry: no host runs the state in ") && notes.contains("what one started now would serve"), "{notes}");
        // (What `DRY_WEB` is set to in this process decides which sentence: either says where the page is.)
        assert!(result.starts_with("No page for phones is served: ") || result.starts_with("The page for phones is served from "), "{result}");
        let (_, result, _) = said_of(&folder, Asked::Status, true);
        assert!(result.starts_with("{\"done\":\""), "{result}");
        let _ = fs::remove_dir_all(folder.parent().unwrap());
    }

    #[test]
    fn a_fetch_that_is_refused_is_a_sentence_and_exit_code_1() {
        let folder = std::env::temp_dir().join(format!("dry-cli-web-refused-{}", std::process::id())).join("state");
        let (mut result, mut notes) = (Vec::new(), Vec::new());
        let refused = fetch(&folder, Some("http://192.168.1.20:8000/"), &mut Says { result: &mut result, notes: &mut notes }).unwrap_err();
        assert_eq!(refused.code, crate::cli::REFUSED);
        assert!(refused.sentence.contains("plain http:// is taken only from this machine itself"), "{}", refused.sentence);
        assert!(result.is_empty() && notes.is_empty() && !folder.exists(), "nothing was asked, said or made");
    }

    /// A real host: a build put in place while it runs is served from its
    /// next look, with no restart; and taken away, it is served no more.
    #[test]
    fn a_running_host_serves_a_build_put_in_place_from_its_next_look() {
        let hosted = Hosted::new("web");
        let state = hosted.state.clone();
        let host = hosted.found();
        let page = |host: &dry_client::LocalHost| host.get("/").map(|answer| (answer.status, answer.body)).unwrap();
        let (status, body) = page(&host);
        assert_eq!(status, 404);
        assert!(body.contains("This Mac has not fetched dry's page for phones yet.") && body.contains("dry web fetch"), "{body}");
        // (Only when this process names no folder of its own does the state's build count.)
        if web::named().is_some() {
            return;
        }
        keep_a_build(&state, b"<!DOCTYPE html><title>dry</title>");
        let (ended, result, notes) = said_of(&state, Asked::Status, false);
        assert_eq!((ended, notes.as_str()), (Ok(()), ""), "the host itself answered");
        assert!(result.starts_with("The page for phones is the build fetched into ") && result.contains("version 0.1.0, 0.0 MiB in 1 file"), "{result}");
        assert_eq!(page(&host), (200, "<!DOCTYPE html><title>dry</title>".to_string()));
        // Every route is as it was beside it.
        assert_eq!(host.get("/v1/hello").map(|answer| answer.status), Ok(200));
        fs::remove_dir_all(web::current(&state)).unwrap();
        // (Asking has the host look: it finds the build gone.)
        assert_eq!(said_of(&state, Asked::Status, false).0, Ok(()));
        assert_eq!(page(&host).0, 404);
    }
}
