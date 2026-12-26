//! Connect: this app as a client of a server on another machine. While it
//! is connected, the instances the pages show and the person steers are
//! the server's (mirrored by `dry_client::Remote`), and this app runs
//! none of their steps.
//!
//! The one switch is `Showing::far`: while it holds a far server, the
//! window hands every page and tool that server's mirror as the `Steered`;
//! otherwise the instances kept in the store the caller already opened
//! (`main::with_steered`; see `instances/steered.rs` for the table).
//! Nothing else asks which it is. The host runs the steps of the
//! instances kept here either way (`hosting/`).
//!
//! The sessions are another matter: a session of the server paired with is
//! attached one by one, and shown among this app's own
//! (`sessions/there.rs`, `sessions/connected.rs`). Those read what was
//! paired with through `paired`, below, and need no window.
//!
//! As with the server, a tool only writes what was paired; the window, at
//! its next reload, makes `Showing` agree (`keep_up`):
//!
//! ```text
//!   connect_by_link(link) ──── pair ────────────────────┐
//!   look_at_server(address) ─► client/looked.json        ├─► client/server.json (the token is in it)
//!   pair_with_server(code) ─── the person said the words match ┘
//!   disconnect ──► both removed
//!
//!   reload ──► keep_up ──► no far server  or  Far(Remote::start_telling(saved, wake))
//!
//!   client thread ── the mirror changed ──► wake ──► wake::reload_when_woken ──► reload
//! ```
//!
//! Pairing and looking talk to the server while the tool runs, on the
//! thread that called the tool. A press in the window that reaches them
//! (`press.rs` decides which) runs on a background thread
//! (`main::over_the_network`), so the window never waits for the network,
//! and the connection card says `Connecting…` meanwhile (`working`);
//! `--call` and an agent wait for the answer.
//!
//! A far server's mirror changes on the client's own threads. They send on
//! a channel after each change, and the window waits on it and reads the
//! state again, as the server's side does (`crate::wake`). No timer is
//! needed.

pub mod press;

use dry_core::ui::{Word, word};
use std::sync::mpsc::channel;

use dry_client::{Remote, SavedPairing};
use dry_core::instances::{Action, Begin, Instances, Link};
use dry_core::remote::Invite;
use gpui::{App, Global};

use crate::host;
use crate::instances::pictures::{At, Place};
use crate::instances::steered::Steered;
use crate::network::{LinkCard, LookedAt, PORT};
use crate::report;
use crate::store::Store;

/// What was paired with, kept to connect again at the next start. It holds
/// the token the server knows this device by: like the server's key, it
/// stays under `state/`, which git ignores.
pub const PAIRED: &str = "client/server.json";

/// A server looked at by its address, while the person checks its words.
pub const LOOKED: &str = "client/looked.json";

/// Whether the window shows a far server's instances, and which. Set once,
/// by `begin`; `keep_up` connects and leaves.
// (`Global`: GPUI keeps one value of this type for the whole app; code
// holding the app (`cx`) reads it with `cx.try_global`, changes it with
// `cx.global_mut`.)
pub struct Showing {
    /// The far server shown instead of the instances kept here, while connected.
    far: Option<Far>,
    /// The pairing that could not be reached, and why: said on the
    /// connection card, and not tried again until what is paired changes.
    failed: Option<(SavedPairing, String)>,
    /// What a press is doing on another machine, while it runs
    /// (`Connecting…`): said on the connection card until it is done.
    working: Option<Word>,
}

/// A far server shown: its mirror, and what was paired with to reach it.
pub struct Far {
    remote: Remote,
    paired: SavedPairing,
}

impl Global for Showing {}

impl Showing {
    /// The far server's instances while connected, else `None`: those kept
    /// here are shown.
    pub fn far(&self) -> Option<&dyn Steered> {
        self.far.as_ref().map(|far| &far.remote as &dyn Steered)
    }
}

/// A far server's instances, steered from here.
// (`impl Steered for Remote`: this app's interface, added to a class of
// another crate. Rust allows it because the interface is this crate's own.)
impl Steered for Remote {
    fn may_start(&self) -> bool {
        self.snapshot().may_start
    }

    fn pictures_of(&self, id: &str) -> Option<Place> {
        Some(Place { id: id.to_string(), at: At::There(self.line()) })
    }

    fn start(&self, engine: &str, model: Option<&str>, words: Option<&str>, begin: &Begin) -> Result<String, String> {
        if model.is_some() {
            return Err("The server picks the model its instances ask: start it without naming one.".to_string());
        }
        self.act(Action::Start { engine: engine.to_string(), words: words.map(str::to_string), begin: begin.clone() }).map_err(|problem| problem.error)
    }
}

/// Show the instances kept here, until a server is paired. A connection
/// still open as the app quits is ended.
pub fn begin(cx: &mut App) {
    cx.set_global(Showing { far: None, failed: None, working: None });
    cx.on_app_quit(|cx| {
        if cx.has_global::<Showing>() {
            leave(cx);
        }
        async {}
    })
    .detach();
}

/// What `keep_up` should do, from what is shown and what is kept as paired.
#[derive(Clone, Debug, PartialEq)]
pub enum Switch {
    Stay,
    /// Connect to the server kept as paired.
    Connect,
    /// Stop showing the far server; show those kept here.
    Leave,
    /// Stop showing the far server, and connect at once to the one paired
    /// since. Whatever the old link was doing (live, lost, removed by its
    /// server), the new pairing is what the person asked for.
    Move,
}

/// Decides only: connected to `shown`, `paired` kept, and `failed` the
/// pairing that could not be reached last (not tried again by itself).
pub fn switch(shown: Option<&SavedPairing>, paired: Option<&SavedPairing>, failed: Option<&SavedPairing>) -> Switch {
    match (shown, paired) {
        (None, None) => Switch::Stay,
        (None, Some(paired)) if failed == Some(paired) => Switch::Stay,
        (None, Some(_)) => Switch::Connect,
        (Some(_), None) => Switch::Leave,
        (Some(shown), Some(paired)) if shown == paired => Switch::Stay,
        (Some(_), Some(_)) => Switch::Move,
    }
}

/// Make what is shown agree with what is kept as paired in `store`. Does
/// nothing until `begin` was called.
pub fn keep_up(cx: &mut App, store: &dyn Store) {
    let Some(showing) = cx.try_global::<Showing>() else { return };
    let paired = match read::<SavedPairing>(store, PAIRED) {
        Ok(paired) => paired,
        Err(problem) => {
            report(&format!("what was paired was not read: {problem}"));
            return;
        }
    };
    let shown = showing.far.as_ref().map(|far| &far.paired);
    let failed = showing.failed.as_ref().map(|(pairing, _)| pairing);
    let decided = switch(shown, paired.as_ref(), failed);
    if paired.is_none() {
        cx.global_mut::<Showing>().failed = None;
    }
    match (decided, paired) {
        (Switch::Stay, _) => {}
        (Switch::Leave, _) => leave(cx),
        (Switch::Connect, Some(paired)) => connect(cx, paired),
        (Switch::Move, Some(paired)) => {
            leave(cx);
            connect(cx, paired);
        }
        // (`switch` gives Connect and Switch only with a pairing kept.)
        (Switch::Connect | Switch::Move, None) => {}
    }
}

/// Start mirroring the server paired with, and read the state again at
/// each change to the mirror. One that cannot be reached is kept with why,
/// for the connection card.
fn connect(cx: &mut App, paired: SavedPairing) {
    let (wake, woken) = channel();
    let remote = match Remote::start_telling(paired.clone(), wake) {
        Ok(remote) => remote,
        Err(problem) => {
            report(&format!("the server could not be reached: {problem}"));
            cx.global_mut::<Showing>().failed = Some((paired, problem));
            return;
        }
    };
    let showing = cx.global_mut::<Showing>();
    showing.failed = None;
    // (`replace`: put the new one in, and take back what was there.)
    let before = showing.far.replace(Far { remote, paired });
    if let Some(before) = before {
        before.remote.stop();
    }
    crate::wake::reload_when_woken(cx, woken);
}

/// Show the instances kept here again: the connection's two threads are
/// stopped and waited for.
fn leave(cx: &mut App) {
    if let Some(far) = cx.global_mut::<Showing>().far.take() {
        far.remote.stop();
    }
}

/// The computer whose work is shown and steered from here, by its name, while this app is connected to one.
pub fn steers(cx: &App) -> Option<String> {
    let far = cx.try_global::<Showing>()?.far.as_ref()?;
    Some(far.paired.name.clone())
}

/// Say on the connection card what a press is doing on another machine,
/// or, with `None`, that it is done. Does nothing until `begin` was called.
pub fn working(cx: &mut App, doing: Option<Word>) {
    if cx.has_global::<Showing>() {
        cx.global_mut::<Showing>().working = doing;
    }
}

/// What the connection card shows now.
pub fn card(cx: &App, store: &dyn Store) -> LinkCard {
    // (`.ok().flatten()`: one that cannot be read shows as none.)
    let looked = read::<dry_client::Looked>(store, LOOKED).ok().flatten().map(|looked| LookedAt {
        check: looked.check(),
        to: format!("{}:{}", looked.address, looked.port),
        name: looked.name,
    });
    let showing = cx.try_global::<Showing>();
    if let Some(doing) = showing.and_then(|showing| showing.working) {
        return LinkCard { cannot: None, looked, working: Some(doing), ..LinkCard::default() };
    }
    if let Some((paired, why)) = showing.and_then(|showing| showing.failed.as_ref()) {
        let link = Link::Lost { to: paired.to(), why: why.clone() };
        let notes = vec![crate::words::spoken(store).fill(word::PAIRING_UNREACHED, &[("name", &paired.name), ("why", why)])];
        return LinkCard { cannot: None, link, name: paired.name.clone(), notes, looked, working: None };
    }
    let far = showing.and_then(|showing| showing.far.as_ref());
    let Some(far) = far else {
        return LinkCard { cannot: None, looked, ..LinkCard::default() };
    };
    let mirror = far.remote.snapshot();
    LinkCard { cannot: None, link: mirror.link, name: mirror.name, notes: mirror.notes, looked, working: None }
}

/// Pair with the server a link names (the one its pairing card shows), and
/// keep what is needed to connect again.
pub fn connect_by_link(store: &dyn Store, link: &str) -> Result<String, String> {
    let invite = Invite::read(link.trim()).map_err(|problem| format!("{link:?}: {problem}"))?;
    let paired = dry_client::pair(&invite, host::DEVICE_NAME)?;
    keep_paired(store, &paired)
}

/// Look at the server at an address before pairing by code: learn its
/// name and the words to compare with its screen. Nothing secret is sent.
pub fn look_at_server(store: &dyn Store, address: &str) -> Result<String, String> {
    let (host, port) = host_and_port(address)?;
    let looked = dry_client::look(&host, port)?;
    write(store, LOOKED, &looked)?;
    Ok(format!("{} at {host}:{port} shows the check words {}. Give its code only if its own screen shows the same.", looked.name, looked.check()))
}

/// Pair with the server looked at, by its code. The person gives the code
/// only after saying its words match, so this is their yes.
pub fn pair_with_server(store: &dyn Store, code: &str) -> Result<String, String> {
    let Some(looked) = read::<dry_client::Looked>(store, LOOKED)? else {
        return Err("Look at a server by its address first: its check words come before its code.".to_string());
    };
    // The press that sends the code is the person's "yes, the words match".
    let paired = dry_client::pair_typed(&looked.confirmed(), code.trim(), host::DEVICE_NAME)?;
    keep_paired(store, &paired)
}

/// Forget the server paired with, and any looked at: the instances shown
/// are those kept here again. The server keeps this device in its list
/// until it is removed there.
pub fn disconnect(store: &dyn Store) -> Result<String, String> {
    let paired = store.read_bytes(PAIRED)?.is_some();
    let looked = store.read_bytes(LOOKED)?.is_some();
    store.remove_bytes(PAIRED)?;
    store.remove_bytes(LOOKED)?;
    match (paired, looked) {
        (false, false) => Ok("not connected to a server".to_string()),
        _ => Ok("disconnected: the instances shown are this app's own".to_string()),
    }
}

/// The tools that steer instances. A `--call` runs in its own program,
/// with no window and no connection, so it steers this machine's own
/// instances even while this app is paired with a server.
pub const STEERING: &[&str] = &["start_instance", "say_to_instance", "answer_instance", "stop_instance", "retry_instance", "shorten_instance", "change_model"];

/// What a `--call` of `tool` adds to its answer, so it is not read as done
/// on the server: one sentence while a pairing is kept (`paired`), for the
/// tools that steer instances; else nothing. Decides only.
pub fn acted_here(paired: bool, tool: &str) -> Option<&'static str> {
    if !paired || !STEERING.contains(&tool.replace('-', "_").as_str()) {
        return None;
    }
    Some("(This acted on this machine's own instances, not on the server this app is paired with.)")
}

/// The server paired with, as kept in `store`, when there is one: for
/// whoever reaches it with no window, as a session that runs on it does
/// (`sessions/there.rs`).
// (`cfg_attr(ios, allow(dead_code))`: a phone attaches to no session yet.)
#[cfg_attr(target_os = "ios", allow(dead_code))]
pub fn paired(store: &dyn Store) -> Result<Option<SavedPairing>, String> {
    read(store, PAIRED)
}

/// Whether a pairing is kept in `store`, so the window connects at its start.
pub fn is_paired(store: &dyn Store) -> bool {
    matches!(store.read_bytes(PAIRED), Ok(Some(_)))
}

/// Keep what was paired with, and forget the server looked at. It holds
/// the token the server knows this device by, so it is kept as the
/// server's key is: readable by this user only.
fn keep_paired(store: &dyn Store, paired: &SavedPairing) -> Result<String, String> {
    let bytes = serde_json::to_vec_pretty(paired).map_err(|e| e.to_string())?;
    store.write_private(PAIRED, &bytes)?;
    store.remove_bytes(LOOKED)?;
    Ok(format!("paired with {} at {}: its instances are shown", paired.name, paired.to()))
}

/// `host:port`, or a host alone (the usual port then), as typed.
fn host_and_port(address: &str) -> Result<(String, u16), String> {
    let typed = address.trim();
    let problem = || format!("{address:?}: write the address the server shows, such as 192.168.1.20:{PORT}");
    if typed.is_empty() || typed.contains(['/', ' ']) {
        return Err(problem());
    }
    let Some((host, port)) = typed.rsplit_once(':') else {
        return Err(problem());
    };
    let port: u16 = port.parse().map_err(|_| problem())?;
    if host.is_empty() {
        return Err(problem());
    }
    Ok((host.to_string(), port))
}

/// A document kept as JSON, read; `None` when none is kept.
// (`T: DeserializeOwned`: any type that reads from JSON into a value of its
// own. A caller names it as `read::<SavedPairing>(…)`.)
fn read<T: serde::de::DeserializeOwned>(store: &dyn Store, name: &str) -> Result<Option<T>, String> {
    let Some(bytes) = store.read_bytes(name)? else { return Ok(None) };
    serde_json::from_slice(&bytes).map(Some).map_err(|e| format!("{name}: {e}"))
}

/// Keep a document as JSON.
fn write<T: serde::Serialize>(store: &dyn Store, name: &str, value: &T) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    store.write_bytes(name, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Database;

    fn saved(token: &str) -> SavedPairing {
        SavedPairing { address: "192.168.1.20".into(), port: PORT, pin: "pin".into(), token: token.into(), name: "Studio".into() }
    }

    #[test]
    fn what_is_paired_decides_what_is_shown() {
        assert_eq!(switch(None, None, None), Switch::Stay);
        assert_eq!(switch(None, Some(&saved("a")), None), Switch::Connect);
        assert_eq!(switch(Some(&saved("a")), Some(&saved("a")), None), Switch::Stay);
        assert_eq!(switch(Some(&saved("a")), None, None), Switch::Leave);
    }

    #[test]
    fn pairing_with_a_second_server_shows_it_at_once() {
        // Shown live, lost or removed by its server: the link's state is
        // not asked; the pairing kept since is connected to straight away.
        assert_eq!(switch(Some(&saved("a")), Some(&saved("b")), None), Switch::Move);
    }

    #[test]
    fn a_server_that_could_not_be_reached_is_not_tried_again_until_the_pairing_changes() {
        assert_eq!(switch(None, Some(&saved("a")), Some(&saved("a"))), Switch::Stay);
        assert_eq!(switch(None, Some(&saved("b")), Some(&saved("a"))), Switch::Connect);
    }

    #[test]
    fn an_address_is_written_with_its_port() {
        assert_eq!(host_and_port(" 192.168.1.20:8443 "), Ok(("192.168.1.20".into(), 8443)));
        assert!(host_and_port("typed").unwrap_err().starts_with("\"typed\": write the address"));
        assert!(host_and_port(":8443").is_err());
        assert!(host_and_port("host:port").is_err());
    }

    #[test]
    fn the_connect_tools_refuse_what_they_cannot_use_and_change_nothing() {
        let store = Database::in_memory();
        assert!(connect_by_link(&store, "typed").unwrap_err().starts_with("\"typed\": "));
        assert!(pair_with_server(&store, "ABC234").unwrap_err().starts_with("Look at a server by its address first"));
        assert_eq!(disconnect(&store), Ok("not connected to a server".into()));
        assert_eq!(store.read_bytes(PAIRED), Ok(None));
    }

    #[test]
    fn disconnecting_forgets_the_server_paired_with() {
        let store = Database::in_memory();
        assert_eq!(keep_paired(&store, &saved("a")), Ok("paired with Studio at 192.168.1.20:8443: its instances are shown".into()));
        assert_eq!(read::<SavedPairing>(&store, PAIRED), Ok(Some(saved("a"))));
        assert_eq!(disconnect(&store), Ok("disconnected: the instances shown are this app's own".into()));
        assert_eq!(read::<SavedPairing>(&store, PAIRED), Ok(None));
    }

    #[test]
    fn a_call_while_paired_says_it_steered_this_machines_own_instances() {
        assert!(acted_here(true, "say_to_instance").is_some_and(|note| note.contains("this machine's own instances")));
        assert_eq!(acted_here(true, "set_preferences"), None, "only the tools that steer instances");
        assert_eq!(acted_here(false, "say_to_instance"), None, "not paired: nothing to tell apart");
        let named: Vec<String> = crate::tools::list().into_iter().map(|tool| tool.name.to_string()).collect();
        for tool in STEERING {
            assert!(named.iter().any(|name| name == tool), "{tool} is a tool the app has");
        }
    }

    /// The pairing holds the token, so only this user may read its file.
    #[cfg(unix)]
    #[test]
    fn what_was_paired_is_kept_readable_by_this_user_only() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("dry-paired-{}", std::process::id()));
        let store = crate::store::Files::new(&root);
        keep_paired(&store, &saved("a")).unwrap();
        let mode = std::fs::metadata(root.join(PAIRED)).unwrap().permissions().mode() & 0o777;
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(mode, 0o600);
    }
}
