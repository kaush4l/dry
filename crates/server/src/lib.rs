//! The server: the Mac listening on the home network, so a phone or a
//! second copy of the app can see the Mac's instances and steer them.
//!
//! ```text
//!   app ── start_with_sessions(setup, instances, devices, owner, sessions, …) ──► Listening
//!                                                 │  its own thread, its own actix system
//!   phone ── TLS ── /v1/... ──► routes ──► guard ──► instances / devices / door
//!                                │
//!                                └── /v1/events ──► events: what changed, when the host looked and every 250 ms
//!   a program on this Mac ── TLS to 127.0.0.1, the host's own token ──► guard: local ──► /v1/quit, /v1/call, /v1/wait, /v1/pairing, /v1/devices
//!   phone ── /v1/sessions/... ──► sessions ──► the person's switch ──► the app's terminals (`Sessions`)
//!                                   └── /output ──► output: woken when a program wrote, never by a clock
//! ```
//!
//! | file          | its one job                                        |
//! |---------------|----------------------------------------------------|
//! | `routes.rs`   | the routes, one short function each                |
//! | `guard.rs`    | who may come in: the `Origin` rule and the token   |
//! | `local.rs`    | the one caller that needs no pairing: a program on this Mac holding the host's own token |
//! | `signals.rs`  | a word when the system asks the program to stop (for a host with no window) |
//! | `pairing.rs`  | the code the Mac shows, and tokens with their hashes |
//! | `devices.rs`  | the list of devices allowed in, and the one of them that is the remote control |
//! | `grants.rs`   | what one device may do: by its grant, or by the person's switches. The one place that decides |
//! | `hosts.rs`    | the server answers only to its own names: a request that names another host reaches no route |
//! | `names.rs`    | the name the home network knows this machine by    |
//! | `events.rs`   | the stream of changes                              |
//! | `sessions.rs` | the sessions' routes and switches; what the server asks of the app about its terminals (`Sessions`) |
//! | `output.rs`   | the stream of what one session's program writes    |
//! | `calls.rs`    | what only a local program asks: call a tool, wait for a session, read the open pairing code and the paired devices |
//! | `wake.rs`     | how another thread wakes a stream                   |
//! | `identity.rs` | the Mac's certificate, key and pin; its home-network address |
//! | `push.rs`     | the routes by which a page asks for notices while it is closed |
//! | `qr.rs`       | the squares of the pairing QR picture              |
//! | `static_files.rs` | the app's page for a phone's browser: files from one folder, to anyone who names the server by its own name; the path rule |
//! | `web_build.rs` | a build of that page as it is listed, checked and kept: `web.json`, sizes, SHA-256, packed files |
//! | `shared.rs`   | what every request shares; what the server asks of the app (`Owner`); the clock and random bytes |
//!
//! The app keeps one `Listening` while the server is on. The window and the
//! server share one set of instances: the server only looks at them and
//! acts through the `Instances` seam, as the window does.
//!
//! (Java: a small embedded web server, started with a method call and
//! stopped with another, as an embedded Jetty would be.)

mod calls;
mod devices;
mod events;
pub mod grants;
mod guard;
mod hosts;
mod identity;
mod local;
mod missions;
mod names;
mod output;
mod pairing;
mod push;
pub mod qr;
#[cfg(test)]
mod remote_control;
mod routes;
mod sessions;
mod shared;
mod chats;
mod thinks;
mod voice;
mod signals;
pub mod static_files;
mod wake;
pub mod web_build;

pub use devices::{Device, Devices, MemoryDevices, next_id, number_of, with_remote_replaced};
pub use identity::{Identity, lan_address};
pub use names::local_name;
pub use local::Local;
pub use sessions::{Followed, NoSessions, Sessions, Waiting};
pub use shared::{Fixed, Owner};
pub use chats::{Chats, NoChats};
pub use thinks::{NoThinks, Thinks};
pub use voice::{NoVoices, Piece, Voices};
pub use signals::{Hangup, on_stop_signal};

use actix_web::dev::ServerHandle;
use actix_web::web::Data;
use actix_web::HttpServer;
use dry_core::instances::Instances;
use dry_core::remote::{Grant, Invite, Pin};
use rustls::ServerConfig;
use shared::{Shared, random};
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// The most connections open at once. More wait until one closes, so
/// nobody can open so many that the app runs out of the files it may hold
/// open (a program started from the Finder may hold only 256).
pub const MOST_CONNECTIONS: usize = 64;

/// How the server is to run.
#[derive(Clone, Debug)]
pub struct Setup {
    /// Where to listen: `0.0.0.0` for the home network, `127.0.0.1` for
    /// this Mac alone.
    pub listen: IpAddr,
    /// The port; `0` lets the system pick a free one.
    pub port: u16,
    /// The name devices see, such as `Studio Mac`.
    pub name: String,
    pub identity: Identity,
    /// What lets a program on this Mac in without pairing: what is kept of
    /// the token in the host's own file (`local.rs`). `None`: nobody is local.
    pub local: Option<Local>,
    /// The one folder the app's page for a phone's browser is answered
    /// from (`static_files.rs`): every plain file under it goes to anyone
    /// who can reach the server, so it holds nothing but that page. `None`:
    /// no file is served. `Listening::serve_web` gives another later.
    pub web: Option<PathBuf>,
}

/// A server that is listening. Keep it while the server is on; `stop` ends it.
pub struct Listening {
    /// The address a device reaches the server at: the Mac's home-network
    /// address when it listens on all, else the one it listens on.
    pub address: String,
    /// The port it listens on (the one the system picked, when `0` was asked).
    pub port: u16,
    /// The name the home network knows the Mac by, `studio.local`, while
    /// the server listens there and the Mac has one: what a link may name
    /// instead of the address, which changes when the router says so.
    pub name: Option<String>,
    /// The pin of the Mac's key, which invites carry.
    pub pin: Pin,
    shared: Arc<Shared>,
    handle: ServerHandle,
    thread: JoinHandle<()>,
}

/// Start listening, on a thread of the server's own. Returns once the
/// server listens, or with a sentence saying why it cannot (a busy port,
/// a broken identity). `owner` is the app running it: whether a device may
/// start an instance is asked of it each time, and it is told when the
/// pairing code changes by itself. The app has no terminals: every route
/// of a session is refused (`start_with_sessions` is for an app that has).
pub fn start(setup: Setup, instances: Arc<dyn Instances + Send + Sync>, devices: Arc<dyn Devices>, owner: Arc<dyn Owner>) -> Result<Listening, String> {
    start_with_sessions(setup, instances, devices, owner, Arc::new(NoSessions), Arc::new(NoThinks), Arc::new(NoVoices), Arc::new(NoChats))
}

/// As `start`, for an app that runs sessions: `sessions` are its
/// terminals, as the server's clients see them, type into them and open
/// them, each while the person's switch for it is on. `thinks` is what
/// thinks on this machine for its paired devices, and `voices` what listens
/// and speaks; `chats` are the agents and chats its pages keep here.
pub fn start_with_sessions(setup: Setup, instances: Arc<dyn Instances + Send + Sync>, devices: Arc<dyn Devices>, owner: Arc<dyn Owner>, sessions: Arc<dyn Sessions>, thinks: Arc<dyn Thinks>, voices: Arc<dyn Voices>, chats: Arc<dyn Chats>) -> Result<Listening, String> {
    let pin = setup.identity.pin()?;
    let tls = setup.identity.tls()?;
    let address = reached_at(setup.listen);
    // Only a server the home network reaches has a name there: one that
    // listens for this Mac alone is not reached by it.
    let name = if setup.listen.is_unspecified() { local_name() } else { None };
    let shared = Arc::new(Shared::new(&setup.name, instances, devices, owner).reached_locally(setup.local).with_sessions(sessions).with_thinks(thinks).with_voices(voices).with_chats(chats).shown_at(&address, pin).known_as(name.clone()).behind(names::in_front()).serving(setup.web));
    let place = SocketAddr::new(setup.listen, setup.port);
    // The server's thread tells this one how listening went, through a channel.
    let (told, heard) = channel();
    let for_thread = shared.clone();
    // (`move ||`: the new thread's code takes ownership of the values it
    // names, so they live as long as the thread does.)
    let thread = thread::Builder::new()
        .name("dry-server".to_string())
        .spawn(move || serve(place, tls, for_thread, told))
        .map_err(|problem| format!("The server's thread could not start: {problem}"))?;
    let listening = match heard.recv() {
        Ok(listening) => listening,
        Err(_) => Err("The server's thread ended before it listened.".to_string()),
    };
    let (handle, port) = match listening {
        Ok(started) => started,
        Err(why) => {
            // The thread has ended, or is about to; nothing to stop.
            // (`let _ =`: the result is ignored on purpose.)
            let _ = thread.join();
            return Err(why);
        }
    };
    Ok(Listening { address, port, name, pin, shared, handle, thread })
}

impl Listening {
    /// Open a new pairing code (replacing any open one), for 5 minutes, and
    /// give the invite that carries it: its link and QR picture are what
    /// the Mac shows. `now` is in seconds since 1970.
    pub fn open_code(&self, now: u64) -> Result<Invite, String> {
        let letters = random::<6>().map_err(|problem| problem.error)?;
        self.shared.door().open(now, letters);
        self.opened(now)
    }

    /// As `open_code`, for a code that carries a grant: the device that
    /// trades it becomes the Mac's one remote control, with exactly that
    /// grant (`None`: an ordinary pairing). `by_name`: the link names the
    /// Mac by the name the home network knows it by, when it has one.
    pub fn open_code_as(&self, now: u64, grant: Option<Grant>, by_name: bool) -> Result<Invite, String> {
        let letters = random::<6>().map_err(|problem| problem.error)?;
        self.shared.door().open_as(now, letters, grant, by_name);
        self.opened(now)
    }

    /// The invite for the code just opened at `now`.
    fn opened(&self, now: u64) -> Result<Invite, String> {
        self.shared.invite(now).ok_or_else(|| "A code was opened, and none is open: try again.".to_string())
    }

    /// What the code open now gives whoever trades it, and when it runs
    /// out (seconds since 1970). `None` when no code is open.
    pub fn carried(&self, now: u64) -> Option<(Option<Grant>, u64)> {
        self.shared.carried(now)
    }

    /// The invite for the code open now, if one is, and not run out. After
    /// 5 wrong tries the code changes by itself: the Mac reads this again
    /// to show the new one.
    pub fn invite(&self, now: u64) -> Option<Invite> {
        // The same one a program on this machine is given (`GET /v1/pairing`).
        self.shared.invite(now)
    }

    /// No code is open: the Mac's pairing sheet was closed.
    pub fn close_code(&self) {
        self.shared.door().close();
    }

    /// The host looked at its documents: every open stream looks again,
    /// at once, at what its device may see and what there is to say.
    pub fn looked(&self) {
        self.shared.host_looked();
    }

    /// From now on the app's page is answered from this folder; `None`:
    /// no file is served. For a build fetched while the server listens.
    pub fn serve_web(&self, web: Option<PathBuf>) {
        self.shared.serve_web(web);
    }

    /// The folder the app's page is answered from now, if any.
    pub fn web(&self) -> Option<PathBuf> {
        self.shared.web()
    }

    /// Stop listening, end every open stream, and wait for the server's
    /// thread to end.
    pub fn stop(self) {
        // (`stop` sends the command at once and gives back something to
        // wait on, which is dropped: the wait is the `join` below instead.)
        drop(self.handle.stop(false));
        let _ = self.thread.join();
    }
}

/// The server's own thread: listen, tell the starting thread how that
/// went, then serve until stopped.
fn serve(place: SocketAddr, tls: ServerConfig, shared: Arc<Shared>, told: Sender<Result<(ServerHandle, u16), String>>) {
    // (An actix "system" is the event loop its server runs on. The app's
    // window has its own loop, so the server gets one of its own here.)
    let system = actix_web::rt::System::new();
    // (`Data::from`: wraps the `Arc` we already have, not a copy of what is in it.)
    let data = Data::from(shared.clone());
    // (The closure makes the app for each worker thread; there is one.)
    let bound = HttpServer::new(move || routes::app(data.clone()))
        .workers(1)
        .max_connections(MOST_CONNECTIONS)
        // A device that went away is let go after 2 s, not held open.
        .client_disconnect_timeout(Duration::from_secs(2))
        // The app keeps Ctrl-C for itself.
        .disable_signals()
        // Streams of changes never end by themselves, so stopping waits 1 s at most.
        .shutdown_timeout(1)
        .bind_rustls_0_23(place, tls);
    let server = match bound {
        Ok(server) => server,
        Err(problem) => {
            let _ = told.send(Err(cannot_listen(place, &problem)));
            return;
        }
    };
    let port = match server.addrs().first() {
        Some(address) => address.port(),
        None => place.port(),
    };
    // Before the first request is taken: a local one names this port.
    shared.listens_on(port);
    let running = server.run();
    // A send fails only when the starting thread is gone; the server then
    // runs until stopped, as asked.
    let _ = told.send(Ok((running.handle(), port)));
    let _ = system.block_on(running);
}

/// Why the server cannot listen, in a sentence.
fn cannot_listen(place: SocketAddr, problem: &io::Error) -> String {
    let port = place.port();
    match problem.kind() {
        io::ErrorKind::AddrInUse => format!("Port {port} is in use by another program. Pick another port, or stop that program."),
        io::ErrorKind::PermissionDenied => format!("Port {port} needs rights the app does not have. Pick a port above 1024."),
        io::ErrorKind::AddrNotAvailable => format!("{} is not an address of this machine.", place.ip()),
        _ => format!("The server cannot listen on {place}: {problem}"),
    }
}

/// The address a device reaches a server listening on `listen` at.
fn reached_at(listen: IpAddr) -> String {
    if !listen.is_unspecified() {
        return listen.to_string();
    }
    match lan_address() {
        Some(address) => address.to_string(),
        // No home network: only this Mac can reach it.
        None => "127.0.0.1".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dry_core::instances::fixture::{Still, asking};
    use std::net::Ipv4Addr;

    fn setup(port: u16) -> Setup {
        let identity = Identity::make(&[]).unwrap();
        Setup { listen: IpAddr::V4(Ipv4Addr::LOCALHOST), port, name: "Studio Mac".into(), identity, local: None, web: None }
    }

    fn owner() -> Arc<Fixed> {
        Arc::new(Fixed { may_start: false })
    }

    fn instances() -> Arc<Still> {
        Arc::new(Still::new(vec![asking()]))
    }

    #[test]
    fn a_started_server_gives_invites_and_stops() {
        let running = start(setup(0), instances(), Arc::new(MemoryDevices::new()), owner()).unwrap();
        assert_ne!(running.port, 0);
        assert_eq!(running.address, "127.0.0.1");
        assert_eq!(running.invite(100), None);
        let invite = running.open_code(100).unwrap();
        assert_eq!(invite.port, running.port);
        assert_eq!(invite.pin, running.pin);
        assert_eq!(running.invite(100), Some(invite));
        running.close_code();
        assert_eq!(running.invite(100), None);
        running.stop();
    }

    #[test]
    fn a_busy_port_is_a_sentence() {
        let first = start(setup(0), instances(), Arc::new(MemoryDevices::new()), owner()).unwrap();
        let busy = start(setup(first.port), instances(), Arc::new(MemoryDevices::new()), owner());
        let Err(problem) = busy else { panic!("a second server listened on a busy port") };
        assert!(problem.contains("is in use by another program"), "{problem}");
        first.stop();
    }

    #[test]
    fn a_broken_identity_is_a_sentence() {
        let mut broken = setup(0);
        broken.identity = Identity { certificate: vec![1], key: vec![2] };
        let Err(problem) = start(broken, instances(), Arc::new(MemoryDevices::new()), owner()) else { panic!("a broken identity started") };
        assert!(problem.contains("does not read"), "{problem}");
    }
}
