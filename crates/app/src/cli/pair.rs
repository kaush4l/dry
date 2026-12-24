//! `dry pair` and `dry devices`: let a new device in, see which are, and
//! take one out.
//!
//! ```text
//!   dry pair ──► tool pair_device {"open":"no"}, then {"open":"yes"}: as the server page's button. The host switches its
//!        │       server on if it was off (it then moves to the wish's port), and opens a new code
//!        ▼
//!   GET /v1/pairing ──► Code:        ABC-234
//!                       Address:     192.168.1.20:8443
//!                       Check words: K7Q2-M9XA-3HRT-WE6P
//!                       Link:        https://192.168.1.20:8443/#pair=ABC234&pin=…
//!   dry pair --close ──► pair_device {"open":"no"}: no code is open
//!   dry devices ──► GET /v1/devices ──► d1  Sam's phone  paired 17 Dec, 10:02; last seen 17 Dec, 10:05
//!   dry devices rm d1 ──► tool forget_device {"id":"d1"}: the server refuses it from its next request on
//!
//!   dry pair --qr --control ──► pair_device {"open":"yes","as":"control"}: a code for this machine's remote control
//!        │
//!        ▼
//!   GET /v1/pairing ──► the link as a QR picture (`qr.rs`), then the link and the code in words
//!        │                 then it waits, asking twice a second:
//!        ├── GET /v1/devices lists a device that was not there ──► "Paired: d2  Sam's phone …", exit code 0
//!        └── GET /v1/pairing: no code is open any more          ──► "The code is gone …", exit code 2
//! ```
//!
//! `--watch` or `--control` makes the code a remote control's: the phone
//! that trades it is let in with that grant, and takes the place of the
//! remote control there was. The grant is the tool's to give, on this
//! machine; the phone asks for nothing. Without either, `--qr` only adds
//! the picture to an ordinary pairing.
//!
//! The host makes the code and keeps it in memory; this program only asks
//! for it to be opened, and then reads it, as the one program that may: a
//! code lets a device in, so the server tells it to nobody but a program
//! on its own machine that holds the host's token.
//!
//! A code is opened for the second "Pair a device" was asked in: asked
//! twice within one second, the host sees nothing new to open, though the
//! first code may be used up by then. So an open code is closed first, and
//! every `dry pair` shows a new one, as its help says.
//!
//! Switching the server on moves it to another port, so the answer to the
//! tool's call may be lost on the way (`reach.rs`). The code is then read
//! from wherever the host answers now, asked for a few seconds: a server
//! that could not start for other devices (its port taken) opens none,
//! and that is what is said.
//!
//! The code, the check words and the link are meant to be shown: they are
//! what the other device types or opens. The pin in the link is the
//! server's public key, hashed. The host's own token is not in any of it.

use std::path::Path;
use std::time::{Duration, Instant};

use dry_client::{LocalHost, answered};
use dry_core::ui::{LANGUAGES, word};
use dry_core::remote::{Done, Grant, ListedDevices, OpenPairing, PairedDevice};
use serde_json::json;

use super::reach::{self, Called};
use super::{Failed, Says, qr, serve};
use crate::network;

/// How long a code that was asked for is waited for to be open.
const OPENS_WITHIN: Duration = Duration::from_secs(5);

/// How often `dry pair --qr` asks whether a device paired.
const ASKS_EVERY: Duration = Duration::from_millis(500);

/// How long `dry pair --qr` waits for a device at most: a little longer
/// than any code lives, so it is the code running out that ends the wait.
pub const WAITS: Duration = Duration::from_secs(6 * 60);

/// What `dry pair` was asked for beside an ordinary code.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Asked {
    /// Print the link as a QR picture, and wait for a device to pair.
    pub qr: bool,
    /// The code is a remote control's, with this grant.
    pub grant: Option<Grant>,
    /// The link names this machine by its address, not by its name.
    pub by_address: bool,
    /// How long a device is waited for at most.
    pub waits: Duration,
}

/// Open a pairing code and show it; or close the one that is open.
pub fn pair(host: &LocalHost, folder: &Path, close: bool, as_json: bool, says: &mut Says) -> Result<(), Failed> {
    if close {
        let done = Done { done: reach::said(host, folder, "pair_device", json!({ "open": "no" }))? };
        return match as_json {
            true => says.json(&done),
            false => says.line(&done.done),
        };
    }
    // Closed first: what is opened next is new to the host, whenever it is asked.
    reach::said(host, folder, "pair_device", json!({ "open": "no" }))?;
    let host = match reach::call(host, folder, "pair_device", json!({ "open": "yes" }))? {
        Called::Said(_) => host.clone(),
        // The server was off: it listens for devices now, elsewhere.
        Called::Lost(again) => again,
    };
    let open = opened(&host, folder, OPENS_WITHIN)?;
    if as_json {
        return says.json(&open);
    }
    for line in lines(&open) {
        says.line(&line)?;
    }
    Ok(())
}

/// Open a pairing code as asked: a remote control's when a grant is
/// given, with its QR picture when that is asked for; then, after a
/// picture, wait until a device paired or the code is gone.
pub fn pair_as(host: &LocalHost, folder: &Path, asked: Asked, as_json: bool, says: &mut Says) -> Result<(), Failed> {
    // Who is paired before: whoever is listed after and was not is new.
    let before: Vec<String> = reach::get::<ListedDevices>(host, "/v1/devices")?.devices.into_iter().map(|device| device.id).collect();
    // Closed first: what is opened next is new to the host, whenever it is asked.
    reach::said(host, folder, "pair_device", json!({ "open": "no" }))?;
    let arguments = match asked.grant {
        Some(grant) => json!({ "open": "yes", "as": grant.word(), "by": if asked.by_address { "address" } else { "name" } }),
        None => json!({ "open": "yes" }),
    };
    let host = match reach::call(host, folder, "pair_device", arguments)? {
        Called::Said(_) => host.clone(),
        // The server was off: it listens for devices now, elsewhere.
        Called::Lost(again) => again,
    };
    let open = opened(&host, folder, OPENS_WITHIN)?;
    if as_json {
        return says.json(&open);
    }
    show(&open, asked.qr, says)?;
    if !asked.qr {
        return Ok(());
    }
    says.note(&format!("Waiting for the device until {}. Ctrl-C stops waiting; the code stays open until then, or `dry pair --close`.", network::time(open.until, &LANGUAGES[0])));
    waited(&host, folder, &before, open, asked.waits, says)
}

/// Print an open code: its QR picture when asked, then its lines.
fn show(open: &OpenPairing, picture: bool, says: &mut Says) -> Result<(), Failed> {
    if picture {
        for line in qr::lines(&open.link).map_err(Failed::refused)? {
            says.line(&line)?;
        }
    }
    for line in lines(open) {
        says.line(&line)?;
    }
    Ok(())
}

/// Wait until a device that was not paired `before` is, and say which; or
/// until no code is open any more, or `waits` is over: exit code 2.
/// A code the server replaced after wrong tries is shown anew.
fn waited(host: &LocalHost, folder: &Path, before: &[String], mut shown: OpenPairing, waits: Duration, says: &mut Says) -> Result<(), Failed> {
    let until = Instant::now() + waits;
    let mut host = host.clone();
    loop {
        // Asked in this order: a code that was used is gone, and the
        // device it let in is already listed when it is.
        let gone = match host.get("/v1/pairing").and_then(|reply| answered::<OpenPairing>(&reply)) {
            Ok(now) if now.code != shown.code => {
                says.note("Wrong codes were tried, so the server made a new one:");
                show(&now, true, says)?;
                shown = now;
                false
            }
            Ok(_) => false,
            Err(_) => true,
        };
        if let Ok(listed) = reach::get::<ListedDevices>(&host, "/v1/devices")
            && let Some(new) = listed.devices.iter().find(|device| !before.contains(&device.id))
        {
            return says.line(&format!("Paired: {}", device_line(new)));
        }
        if gone || Instant::now() >= until {
            return Err(Failed::timed_out("The code is gone, and no device paired with it: it ran out, it was closed, or too many wrong ones were tried. `dry pair --qr` shows a new one."));
        }
        std::thread::sleep(ASKS_EVERY);
        // The server may have moved since it was last found.
        if let Some(now) = serve::answering(folder).and_then(|reached| reached.host().ok()) {
            host = now;
        }
    }
}

/// The code open now, asked for until it is, for `within` at most.
fn opened(host: &LocalHost, folder: &Path, within: Duration) -> Result<OpenPairing, Failed> {
    let until = Instant::now() + within;
    let mut host = host.clone();
    loop {
        let why = match host.get("/v1/pairing").and_then(|reply| answered::<OpenPairing>(&reply)) {
            Ok(open) => return Ok(open),
            Err(why) => why,
        };
        if Instant::now() >= until {
            let waited = within.as_secs();
            return Err(Failed::refused(format!("No pairing code is open after {waited} seconds. ({why}) The server may not have started for other devices, for one because its port is taken: what the host says, in its terminal or in state/host.log, tells why.")));
        }
        std::thread::sleep(Duration::from_millis(50));
        // The server may have moved once more since it was last found.
        if let Some(now) = serve::answering(folder).and_then(|reached| reached.host().ok()) {
            host = now;
        }
    }
}

/// An open code, as the person reads it and passes it on. A remote
/// control's code says what the phone that pairs with it may do, whom it
/// replaces, and what its browser will say the first time.
fn lines(open: &OpenPairing) -> Vec<String> {
    let mut lines = vec![
        format!("Code:        {}", open.code),
        format!("Address:     {}", open.address),
        format!("Check words: {}", open.check),
        format!("Link:        {}", open.link),
    ];
    match open.grant {
        None => lines.push("On the other device, open the link, or type the address and then the code. Pair only if it shows these same check words. The code works once, for 5 minutes.".to_string()),
        Some(grant) => {
            lines.push(format!("For:         this machine's remote control: {}", grant.says()));
            lines.push("Scan the picture with the phone's camera, or open the link on it. The code works once, for 5 minutes. The phone that pairs takes the place of the remote control there was, the moment it pairs.".to_string());
            lines.push(LANGUAGES[0].say(word::PAIRING_CERTIFICATE).to_string());
        }
    }
    lines
}

/// Remove a paired device: `dry devices rm <id>`.
pub fn forget(host: &LocalHost, folder: &Path, id: &str, as_json: bool, says: &mut Says) -> Result<(), Failed> {
    let done = Done { done: reach::said(host, folder, "forget_device", json!({ "id": id }))? };
    match as_json {
        true => says.json(&done),
        false => says.line(&done.done),
    }
}

/// List the paired devices.
pub fn devices(host: &LocalHost, as_json: bool, says: &mut Says) -> Result<(), Failed> {
    let listed: ListedDevices = reach::get(host, "/v1/devices")?;
    if as_json {
        return says.json(&listed);
    }
    if listed.devices.is_empty() {
        says.note("No device is paired.");
    }
    for device in &listed.devices {
        says.line(&device_line(device))?;
    }
    Ok(())
}

/// One device on a line: its id, its name, and two times, as the server's
/// page says them; then, of the remote control and of any device with a
/// grant, what it is and what it may do.
fn device_line(device: &PairedDevice) -> String {
    let line = format!("{}  {}  paired {}; last seen {}", device.id, device.name, network::time(device.paired, &LANGUAGES[0]), network::time(device.seen, &LANGUAGES[0]));
    match (device.remote, device.grant) {
        (true, Some(grant)) => format!("{line}  [remote control: {}]", grant.says()),
        (true, None) => format!("{line}  [remote control, with no grant: the switches for paired devices decide]"),
        (false, Some(grant)) => format!("{line}  [grant: {}]", grant.says()),
        (false, None) => line,
    }
}

// The host of this test is real, and so are its server and every request
// (`hosted.rs` says why it is not the program itself).
#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::hosted::{Hosted, said, said as said_by};
    use dry_core::remote::Invite;

    #[test]
    fn pair_shows_a_code_the_server_then_accepts_and_devices_lists_who_paired() {
        let hosted = Hosted::new("pair");
        let (host, state) = (hosted.host(), hosted.state.as_path());
        let before = hosted.found();
        assert_eq!(host.server().listening, None, "off: no device reaches it");

        let (none, listed, note) = said(|says| devices(&before, false, says));
        assert_eq!((none, listed.as_str(), note.as_str()), (Ok(()), "", "No device is paired.\n"));

        // Asked through the host that was found: the server is switched
        // on, moves, and the code is read from where it answers now.
        let (paired, shown, notes) = said(|says| pair(&before, state, false, true, says));
        assert_eq!((paired, notes.as_str()), (Ok(()), ""));
        let open: OpenPairing = serde_json::from_str(&shown).unwrap();
        let address = host.server().listening.expect("switched on: it listens for devices");
        assert_eq!(open.address, address);
        assert_eq!(Some(&open.code), host.server().invite.as_ref().map(|invite| &invite.code), "the code the server's own page shows");
        assert_eq!(open.code.len(), 7);

        // The server accepts it, once.
        let invite = Invite::read(&open.link).unwrap();
        let device = dry_client::pair(&invite, "phone").unwrap();
        assert_eq!(device.port, invite.port);
        assert!(dry_client::pair(&invite, "another").is_err(), "a code works once");

        let now = hosted.found();
        let (ran, listed, _) = said(|says| devices(&now, true, says));
        assert_eq!(ran, Ok(()));
        let devices_listed: ListedDevices = serde_json::from_str(&listed).unwrap();
        assert_eq!(devices_listed.devices.iter().map(|device| (device.id.as_str(), device.name.as_str())).collect::<Vec<_>>(), [("d1", "phone")]);
        let (_, plain_devices, _) = said(|says| devices(&now, false, says));
        assert!(plain_devices.starts_with("d1  phone  paired ") && plain_devices.contains("; last seen "), "{plain_devices}");

        // In plain words, and at once after the first (within the same
        // second): a new code, what the person passes on, line by line.
        let (again, plain, _) = said(|says| pair(&now, state, false, false, says));
        assert_eq!(again, Ok(()));
        let lines: Vec<&str> = plain.lines().collect();
        assert_eq!(lines.len(), 5, "{plain}");
        assert!(lines[0].starts_with("Code:        ") && lines[0] != format!("Code:        {}", open.code), "{plain}");
        assert_eq!(lines[1], format!("Address:     {address}"));
        assert_eq!(lines[2], format!("Check words: {}", open.check));
        assert!(lines[3].starts_with(&format!("Link:        https://{address}/#pair=")), "{plain}");

        // Closed: none is open, and the server says so to whoever asks.
        let (closed, said_closed, _) = said(|says| pair(&now, state, true, false, says));
        assert_eq!((closed, said_closed.as_str()), (Ok(()), "no pairing code is open\n"));
        assert_eq!(host.server().invite, None);
        let none = opened(&now, state, Duration::ZERO).unwrap_err();
        assert!(none.sentence.starts_with("No pairing code is open after 0 seconds. (No pairing code is open: none was asked for, it was used, or it ran out.)"), "{}", none.sentence);

        // The host's token let all of it in, and none of it printed it;
        // nor is anything of the device's token told.
        let token = hosted.token();
        for printed in [&shown, &listed, &plain, &plain_devices] {
            assert!(!printed.contains(&token) && !printed.contains(&device.token), "a token was printed: {printed}");
        }
    }

    #[test]
    fn a_device_is_a_line_with_its_id_its_name_and_when() {
        let line = device_line(&PairedDevice { id: "d1".into(), name: "Sam's phone".into(), paired: 1_765_800_000, seen: 1_765_830_000, remote: false, grant: None });
        assert!(line.starts_with("d1  Sam's phone  paired ") && line.contains("; last seen "), "{line}");
    }

    #[test]
    fn the_remote_control_is_marked_on_its_line_with_what_it_may_do_and_an_ordinary_device_is_not() {
        let device = |remote: bool, grant: Option<Grant>| PairedDevice { id: "d2".into(), name: "phone".into(), paired: 1_765_800_000, seen: 1_765_830_000, remote, grant };
        let ordinary = device_line(&device(false, None));
        assert!(!ordinary.contains('['), "{ordinary}");
        assert_eq!(device_line(&device(true, Some(Grant::Watch))), format!("{ordinary}  [remote control: it may watch, and changes nothing]"));
        assert_eq!(device_line(&device(true, Some(Grant::Control))), format!("{ordinary}  [remote control: it may see and type, as you]"));
        assert_eq!(device_line(&device(false, Some(Grant::Watch))), format!("{ordinary}  [grant: it may watch, and changes nothing]"));
    }

    /// What a writer shared with another thread was given, as text.
    #[derive(Clone, Default)]
    struct Heard(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

    impl std::io::Write for Heard {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl Heard {
        fn text(&self) -> String {
            String::from_utf8_lossy(&self.0.lock().unwrap()).to_string()
        }
    }

    /// The whole flow of the remote control, against a real host that
    /// listens on this machine alone (`hosted.rs`): the QR picture printed
    /// reads back as the link, the phone that trades its code gets the
    /// grant asked for on this machine, a second phone takes its place, and
    /// `devices rm` cuts the last one off.
    #[test]
    fn pair_qr_prints_a_picture_that_reads_back_as_the_link_and_waits_until_the_phone_pairs() {
        let hosted = Hosted::new("pair-qr");
        let (host, state) = (hosted.host(), hosted.state.clone());
        let before = hosted.found();

        // `dry pair --qr --watch`, as its own thread: it waits for the phone.
        let run = |grant: Grant, found: LocalHost| {
            let (result, notes, folder) = (Heard::default(), Heard::default(), state.clone());
            let (mut for_result, mut for_notes) = (result.clone(), notes.clone());
            let asked = Asked { qr: true, grant: Some(grant), by_address: false, waits: Duration::from_secs(30) };
            let waiting = std::thread::spawn(move || pair_as(&found, &folder, asked, false, &mut Says { result: &mut for_result, notes: &mut for_notes }));
            (waiting, result, notes)
        };
        // (A test waits a while for another thread; the command itself asks twice a second.)
        let within = |what: &str, done: &dyn Fn() -> bool| {
            let started = Instant::now();
            while !done() {
                assert!(started.elapsed() < Duration::from_secs(20), "waited 20 s for: {what}");
                std::thread::sleep(Duration::from_millis(20));
            }
        };

        let (waiting, result, notes) = run(Grant::Watch, before);
        within("the picture and the link are printed", &|| result.text().contains("\nFor:         "));
        let printed = result.text();
        let lines: Vec<String> = printed.lines().map(str::to_string).collect();
        let at = lines.iter().position(|line| line.starts_with("Code:        ")).unwrap();
        let link = lines[at + 3].strip_prefix("Link:        ").unwrap().to_string();
        // The picture is above the link, and reads back as its squares.
        assert_eq!(qr::tests::read_back(&lines[..at]), dry_server::qr::squares(&link).unwrap());
        assert_eq!(lines[at + 4], "For:         this machine's remote control: it may watch, and changes nothing");
        assert_eq!(lines[at + 6], LANGUAGES[0].say(word::PAIRING_CERTIFICATE));
        // The link is the one the server's own page shows, and carries a
        // code and a pin after its `#`, and nothing else.
        let shown = host.server().invite.expect("the code is open on the server");
        assert_eq!((shown.link.as_str(), shown.grant), (link.as_str(), Some(Grant::Watch)));
        let (place, after) = link.split_once('#').unwrap();
        assert_eq!(place, format!("https://{}/", shown.address));
        assert_eq!(after.split('&').map(|part| part.split_once('=').unwrap().0).collect::<Vec<_>>(), ["pair", "pin"]);
        assert!(!waiting.is_finished(), "it waits for the phone");
        assert!(notes.text().starts_with("Waiting for the device until "), "{}", notes.text());

        // The phone scans it: it is the remote control, and only watches.
        let invite = Invite::read(&link).unwrap();
        let phone = dry_client::pair(&invite, "Sam's phone").unwrap();
        assert_eq!(waiting.join().unwrap(), Ok(()));
        let said = result.text();
        assert!(said.lines().last().unwrap().starts_with("Paired: d1  Sam's phone  paired ") && said.ends_with("[remote control: it may watch, and changes nothing]\n"), "{said}");
        let now = hosted.found();
        let (_, listed, _) = said_by(|says| devices(&now, true, says));
        let listed: ListedDevices = serde_json::from_str(&listed).unwrap();
        assert_eq!(listed.devices.iter().map(|device| (device.id.as_str(), device.remote, device.grant)).collect::<Vec<_>>(), [("d1", true, Some(Grant::Watch))]);

        // A second phone, as the remote control: it takes the first one's
        // place the moment it pairs, and not before.
        let (waiting, result, _) = run(Grant::Control, now.clone());
        within("the second picture is printed", &|| result.text().contains("\nFor:         "));
        assert_eq!(reach::get::<ListedDevices>(&hosted.found(), "/v1/devices").unwrap().devices.len(), 1, "a code only shown replaces nobody");
        let second = host.server().invite.expect("the second code is open");
        assert_eq!(second.grant, Some(Grant::Control));
        let tablet = dry_client::pair(&Invite::read(&second.link).unwrap(), "new phone").unwrap();
        assert_eq!(waiting.join().unwrap(), Ok(()));
        assert!(result.text().contains("Paired: d2  new phone  paired "), "{}", result.text());
        let now = hosted.found();
        let listed = reach::get::<ListedDevices>(&now, "/v1/devices").unwrap();
        assert_eq!(listed.devices.iter().map(|device| (device.id.as_str(), device.grant)).collect::<Vec<_>>(), [("d2", Some(Grant::Control))], "one remote control");

        // `dry devices rm`: gone, and said so; a second time there is none.
        let (removed, said, _) = said_by(|says| forget(&now, &state, "d2", false, says));
        assert_eq!((removed, said.as_str()), (Ok(()), "d2: removed; it can no longer reach this server\n"));
        assert!(reach::get::<ListedDevices>(&now, "/v1/devices").unwrap().devices.is_empty());
        let none = said_by(|says| forget(&now, &state, "d2", false, says)).0.unwrap_err();
        assert_eq!(none.sentence, "d2: no paired device by that id");

        // Nothing of the code, the pin or a token is in a note (stderr) or
        // in what the host keeps on disk; the code and the link are printed
        // on stdout only, for the person to pass on.
        let (code, pin) = (invite.code.clone(), invite.pin.to_link());
        let all_notes = notes.text();
        assert!(!all_notes.contains(&code) && !all_notes.contains(&pin), "{all_notes}");
        for kept in ["server/wish.json", "server/devices.json", "host.json"] {
            let text = std::fs::read_to_string(state.join(kept)).unwrap();
            assert!(!text.contains(&code) && !text.contains(&second.link), "{kept} keeps the code");
            assert!(!text.contains(&phone.token) && !text.contains(&tablet.token), "{kept} keeps a device's token");
        }
        assert!(!printed.contains(&hosted.token()) && !said.contains(&phone.token));
    }

    #[test]
    fn pair_qr_ends_with_exit_code_2_when_the_code_is_closed_before_a_device_pairs() {
        let hosted = Hosted::new("pair-qr-gone");
        let (state, found) = (hosted.state.clone(), hosted.found());
        let (result, notes) = (Heard::default(), Heard::default());
        let (mut for_result, mut for_notes, folder) = (result.clone(), notes.clone(), state.clone());
        // An ordinary code with its picture: `dry pair --qr`.
        let asked = Asked { qr: true, grant: None, by_address: false, waits: Duration::from_secs(30) };
        let waiting = std::thread::spawn(move || pair_as(&found, &folder, asked, false, &mut Says { result: &mut for_result, notes: &mut for_notes }));
        let started = Instant::now();
        while !result.text().contains("\nLink:        ") {
            assert!(started.elapsed() < Duration::from_secs(20), "the code was not printed");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!result.text().contains("For:  "), "an ordinary code is for no remote control");
        let now = hosted.found();
        said_by(|says| pair(&now, &state, true, false, says)).0.unwrap();
        let gone = waiting.join().unwrap().unwrap_err();
        assert_eq!(gone.code, crate::cli::TIMED_OUT);
        assert!(gone.sentence.starts_with("The code is gone, and no device paired with it"), "{}", gone.sentence);
    }
}
