//! A server of its own on this machine that does what a line and a server do wrong.

use std::io::{BufRead as _, BufReader};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use super::*;

/// What the server does with one request; the last is done for all that follow.
#[derive(Clone, Copy)]
enum Does {
    /// All it was asked for, from where it was asked.
    Gives,
    /// So many bytes, and then it hangs up.
    CutsAfter(usize),
    /// The whole file, whatever part was asked for.
    IgnoresRanges,
    /// As many bytes, but others.
    Lies,
    /// Another place.
    Sends(&'static str),
    Answers(u16),
}

struct Server {
    model: Model,
    folder: PathBuf,
    /// From which byte each request asked.
    asked: Arc<Mutex<Vec<u64>>>,
}

fn server(name: &str, does: &[Does]) -> Server {
    let bytes: Vec<u8> = (0..700_000_u32).map(|at| (at * 7 + at / 251) as u8).collect();
    let sha256: String = ring::digest::digest(&SHA256, &bytes).as_ref().iter().map(|byte| format!("{byte:02x}")).collect();
    let listens = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listens.local_addr().unwrap().port();
    let text = format!(
        "A model of a test.\n\n## model\n- name: Tried\n- role: speak\n- runs: here\n- format: onnx\n- shape: kokoro\n- languages: en\n- licence: MIT\n- memory: 1 MB\n- not-in-a-page: Never.\n- from: http://127.0.0.1:{port}/\n\n{}",
        ["voice-maker", "voice", "phonemes"].map(|part| format!("## file\n- part: {part}\n- name: {part}\n- language: en\n- path: weights\n- size: {}\n- sha256: {sha256}\n", bytes.len())).join("\n")
    );
    let model = Model::read("tried", &text).unwrap();
    let (asked, does) = (Arc::new(Mutex::new(Vec::new())), does.to_vec());
    let told = asked.clone();
    std::thread::spawn(move || {
        for (at, stream) in listens.incoming().enumerate() {
            let mut stream = stream.unwrap();
            let lines: Vec<String> = BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok).take_while(|line| !line.is_empty()).collect();
            let from = lines.iter().find_map(|line| line.to_lowercase().strip_prefix("range: bytes=")?.trim_end_matches('-').parse().ok()).unwrap_or(0_u64);
            told.lock().unwrap().push(from);
            let rest = &bytes[from as usize..];
            let whole = |from: u64, rest: &[u8]| match from {
                0 => format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", rest.len()),
                _ => format!("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {from}-{}/{}\r\nContent-Length: {}\r\n\r\n", bytes.len() - 1, bytes.len(), rest.len()),
            };
            let given = match does[at.min(does.len() - 1)] {
                Does::Gives => [whole(from, rest).as_bytes(), rest].concat(),
                Does::CutsAfter(many) => [whole(from, rest).as_bytes(), &rest[..many.min(rest.len())]].concat(),
                Does::IgnoresRanges => [whole(0, &bytes).as_bytes(), &bytes].concat(),
                Does::Lies => [whole(from, rest).into_bytes(), rest.iter().map(|byte| byte ^ 1).collect()].concat(),
                Does::Sends(to) => format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\n\r\n").into_bytes(),
                Does::Answers(status) => format!("HTTP/1.1 {status} No\r\nContent-Length: 0\r\n\r\n").into_bytes(),
            };
            // (It fails when the one who asked is gone.)
            let _ = stream.write_all(&given);
        }
    });
    let folder = std::env::temp_dir().join(format!("dry-fetch-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    Server { model, folder, asked }
}

impl Server {
    fn fetch(&self) -> Result<String, String> {
        fetch(&self.folder, &self.model)
    }

    fn is_whole(&self) -> bool {
        self.model.files.iter().all(|file| kept::is_kept(&self.folder, file))
    }

    fn asked(&self) -> Vec<u64> {
        self.asked.lock().unwrap().clone()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn it_goes_on_after_a_cut_and_a_file_of_three_parts_comes_once() {
    let server = server("cut", &[Does::CutsAfter(300_000), Does::CutsAfter(100_000), Does::Gives]);
    assert_eq!(server.fetch().unwrap(), "Tried is here, whole and checked: 0.7 MB");
    assert_eq!(server.asked(), [0, 300_000, 400_000], "each time from where it was cut");
    assert!(server.is_whole());
    assert_eq!(server.fetch().map(|_| server.asked().len()), Ok(3), "what is here is not asked for again");
}

#[test]
fn a_line_that_stays_dead_stops_it_and_the_next_yes_goes_on() {
    let server = server("dead", &[Does::CutsAfter(200_000), Does::CutsAfter(0), Does::Gives]);
    let problem = server.fetch().unwrap_err();
    assert!(problem.ends_with("What came until then is kept: fetch again to go on."), "{problem}");
    assert!(!server.is_whole());
    assert_eq!(kept::have(&server.folder, &server.model), 200_000);
    server.fetch().unwrap();
    assert_eq!(server.asked(), [0, 200_000, 200_000]);
    assert!(server.is_whole());
}

#[test]
fn a_server_that_ignores_the_range_is_taken_from_the_start() {
    let server = server("whole", &[Does::CutsAfter(200_000), Does::IgnoresRanges]);
    server.fetch().unwrap();
    assert!(server.is_whole());
}

#[test]
fn bytes_that_are_not_the_ones_promised_are_thrown_away_and_named() {
    let bad = server("lie", &[Does::Lies]);
    let problem = bad.fetch().unwrap_err();
    assert!(problem.contains("/weights: its SHA-256 is another than it should be, twice. It was thrown away."), "{problem}");
    assert_eq!((bad.asked(), kept::have(&bad.folder, &bad.model), bad.is_whole()), (vec![0, 0], 0, false));
    // Once wrong may be the line: the second time it is right.
    let once = server("once", &[Does::Lies, Does::Gives]);
    once.fetch().unwrap();
    assert!(once.is_whole());
}

#[test]
fn it_is_sent_on_within_the_same_place_and_never_out_of_reach() {
    let same = server("sent", &[Does::Sends("/elsewhere"), Does::Gives]);
    same.fetch().unwrap();
    assert!(same.is_whole());
    let round = server("round", &[Does::Sends("/again")]);
    assert!(round.fetch().unwrap_err().ends_with("it was sent elsewhere more than 5 times"));
    // Plain http to another machine is not asked.
    let away = server("away", &[Does::Sends("http://192.0.2.1/weights")]);
    assert!(away.fetch().unwrap_err().ends_with("plain http:// is taken only from this machine itself"));
    assert!(elsewhere("https://one.example/a", "http://one.example/b").is_err(), "never down from https");
    assert_eq!(elsewhere("https://one.example/a/b", "/c").unwrap(), "https://one.example/c");
    let gone = server("gone", &[Does::Answers(404)]);
    assert!(gone.fetch().unwrap_err().ends_with("answered 404."));
}

#[test]
fn the_person_can_stop_it_and_what_came_is_kept() {
    let server = server("stop", &[Does::Gives]);
    let coming = Coming::begin(&server.folder, &server.model.id).unwrap();
    assert!(server.fetch().unwrap_err().ends_with("it is being fetched already"));
    assert!(coming.is(10) && kept::fetching(&server.folder, "tried") == Some(10));
    assert!(kept::stop_fetching(&server.folder, "tried"));
    assert!(!coming.is(20), "the one that fetches is told at its next bytes");
    drop(coming);
    assert!(!kept::stop_fetching(&server.folder, "tried"));
    let file = &server.model.files[0];
    fs::create_dir_all(kept::part(&server.folder, file).parent().unwrap()).unwrap();
    let after_two = |here: u64| here < 100_000;
    assert!(one(&server.folder, file, &after_two).unwrap_err().starts_with("stopped."));
    assert!(kept::have(&server.folder, &server.model) >= 100_000);
    server.fetch().unwrap();
    assert!(server.is_whole());
}

#[test]
fn files_go_when_they_are_removed_but_for_those_another_model_needs() {
    let server = server("remove", &[Does::Gives]);
    server.fetch().unwrap();
    let mut other = server.model.clone();
    other.id = "other".into();
    assert_eq!(kept::remove(&server.folder, &server.model, &[server.model.clone(), other]), Ok(0), "another needs them");
    assert!(server.is_whole());
    assert_eq!(kept::remove(&server.folder, &server.model, &[server.model.clone()]), Ok(700_000));
    assert_eq!(kept::have(&server.folder, &server.model), 0);
}
