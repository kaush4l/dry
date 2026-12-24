//! page.rs: what a server that an agent runs on this computer answers, as text. No browser draws it: an
//! agent is told what it got, and what it did not see.

use std::time::Duration;

const MOST_BYTES: u64 = 1024 * 1024;
const MOST_LETTERS: usize = 8000;
const MOST_TO_ANSWER: Duration = Duration::from_secs(20);

/// What an agent is told under every page.
const NOT_SEEN: &str = "(No browser drew this page: no script ran, and there is no picture of it and no list of its errors. The person can open it in their browser, with the button beside its port.)";
/// Pressing and filling need a browser.
pub const CANNOT_PRESS: &str = "on this computer no browser draws the page for you, so nothing on it can be pressed or filled in. Ask the server itself with a command, or ask the person to try it in their browser";

/// Asks for `path` on `port` of this computer, and tells what came. Where the server sends its
/// visitors on to is told and not followed: that may be anywhere.
pub fn fetched(port: u16, path: &str) -> Result<String, String> {
    let address = format!("http://localhost:{port}/{}", path.trim_start_matches('/'));
    let config = ureq::Agent::config_builder().http_status_as_error(false).max_redirects(0).proxy(None).timeout_global(Some(MOST_TO_ANSWER)).build();
    let mut answer = ureq::Agent::from(config).get(&address).call().map_err(|problem| format!("{address} does not answer: {problem}"))?;
    let header = |name: &str| answer.headers().get(name).and_then(|value| value.to_str().ok()).unwrap_or_default().to_string();
    let (kind, leads_to, status) = (header("content-type"), header("location"), answer.status());
    let text = answer.body_mut().with_config().limit(MOST_BYTES).lossy_utf8(true).read_to_string().map_err(|problem| format!("{address}: {status}, and its text could not be read: {problem}"))?;
    let text = if kind.contains("html") { words_of(&text) } else { text };
    let sent_on = if leads_to.is_empty() { String::new() } else { format!("\nIt sends its visitors on to {leads_to}: that was not opened.") };
    let short: String = text.chars().take(MOST_LETTERS).collect();
    let rest = if short.len() < text.len() { "\n(and more, left out here)" } else { "" };
    let kind = if kind.is_empty() { "of no kind it names" } else { &kind };
    Ok(format!("{address}\nstatus {status}, {kind}{sent_on}\n\n{short}{rest}\n\n{NOT_SEEN}"))
}

/// The words of a page, a line for each piece: what stands between its tags, without its scripts and
/// its styles. Enough to see that the right page came; not how a browser would show it.
fn words_of(page: &str) -> String {
    let mut words = String::new();
    let mut rest = page;
    // (As long as the page, letter for letter: only plain Latin letters are made small.)
    let small = page.to_ascii_lowercase();
    while let Some(at) = rest.find('<') {
        words.push_str(&rest[..at]);
        words.push('\n');
        let tag = page.len() - rest.len() + at;
        rest = &page[tag + end_of_tag(&small[tag..])..];
    }
    words.push_str(rest);
    let lines: Vec<String> = words.lines().map(|line| line.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|line| !line.is_empty()).collect();
    let plain = [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&nbsp;", " "), ("&amp;", "&")];
    plain.iter().fold(lines.join("\n"), |text, (written, letter)| text.replace(written, letter))
}

/// Where the tag that `rest` begins with ends, with what only a browser reads after it. All of the
/// rest when it never does.
fn end_of_tag(rest: &str) -> usize {
    let hidden = [("<!--", "-->"), ("<script", "</script>"), ("<style", "</style>")];
    let mark = hidden.iter().find(|(start, _)| rest.starts_with(start)).map_or(">", |(_, end)| end);
    rest.find(mark).map_or(rest.len(), |at| at + mark.len())
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use super::*;

    /// A server that answers one visitor with these bytes; its port.
    fn answering(answer: &'static str) -> u16 {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut visitor, _) = server.accept().unwrap();
            let _ = visitor.read(&mut [0; 4096]);
            visitor.write_all(answer.as_bytes()).unwrap();
        });
        port
    }

    #[test]
    fn a_page_is_told_as_its_words_and_the_agent_hears_what_it_did_not_see() {
        let page = "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close\r\n\r\n<!doctype html><style>p{}</style><!-- <p>no --><h1>Boats &amp; <b>more</b></h1>\n<script>let a = 1 < 2</script><p>Two";
        let said = fetched(answering(page), "/list").unwrap();
        assert!(said.contains("/list\nstatus 200 OK, text/html; charset=utf-8\n\nBoats &\nmore\nTwo\n\n(No browser drew this page"), "{said}");
    }

    #[test]
    fn where_a_server_sends_its_visitors_is_told_and_never_opened() {
        let said = fetched(answering("HTTP/1.1 302 Found\r\nLocation: http://example.com/\r\nContent-Length: 0\r\n\r\n"), "").unwrap();
        assert!(said.contains("status 302 Found") && said.contains("on to http://example.com/: that was not opened"), "{said}");
    }

    #[test]
    fn a_port_nothing_answers_on_is_said() {
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        assert!(fetched(port, "/").unwrap_err().contains("does not answer"));
    }

    #[test]
    fn a_page_that_ends_inside_a_tag_or_a_script_is_read_to_there() {
        assert_eq!(words_of("a<b"), "a");
        assert_eq!(words_of("<sÄcript>é</s"), "é");
        assert_eq!(words_of("<SCRIPT>never ends"), "");
    }
}
