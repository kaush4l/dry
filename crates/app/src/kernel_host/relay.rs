//! The relay: a Linux machine's network, carried by the app. A machine
//! runs inside a page, and a page opens no connection of its own, so the
//! guest's lookups and connections are asked of the app, which decides
//! each one (`reach.rs`) and carries the bytes of those it lets through.
//!
//! ```text
//!   the guest: apk add python3
//!     "dl-cdn.alpinelinux.org?" ── Lookup ──► on this machine's list? ──► 198.18.0.1, a stand-in this machine alone is given
//!                                             not on it, or numbers  ──► nothing found; counted under that name
//!     connect 198.18.0.1:443   ── Connect ─► a stand-in given to this machine? port 80 or 443? ──► else closed; counted
//!                                             a thread of its own:
//!                                               resolve the name (the system's resolver)
//!                                               every address public? (`reach::checked`)        ──► else closed; counted
//!                                               connect to one of the addresses just checked
//!     bytes ── Send ──► that thread's writer ──► the host        the host ──► Data ──► the guest
//! ```
//!
//! What a guest can reach, and why no more:
//!
//! - **A name, never an address.** A lookup is answered with a stand-in
//!   address (198.18.0.0/15, which the internet does not route), one for
//!   each name on the list, given out here per machine. A connection is
//!   let through only to a stand-in this machine was given: so every
//!   connection is to a name on its list, and one to any real address, or
//!   to another machine's stand-in, is refused. The guest never learns a
//!   real address.
//! - **Resolved here, checked after.** The name is resolved when the guest
//!   connects, by the system's resolver, and every address it gave is
//!   checked (`reach::checked`): one that is not public refuses the name.
//!   The connection is then made to an address just checked, by number:
//!   nothing is resolved twice, so no second answer can differ.
//! - **Ports 80 and 443, TCP only.** No UDP is carried at all: the page's
//!   backend has no `udp` (`page.html`).
//! - **Off by default.** A machine is let through nothing until `allow`
//!   names it, which only the start of a session whose document says so
//!   does (`sessions.rs`); `forbid` takes it back and drops what is open.
//!
//! The bytes are not read: they are moved as they are (a guest's TLS is
//! end to end), and counted, per machine and per name.
//!
//! Who runs where. `heard` is called on the main thread, where the page's
//! messages arrive, and never waits: a lookup is answered at once (nothing
//! is resolved for it), and a connection gets a thread of its own, which
//! resolves, connects, and then reads what the host sends; a second
//! thread writes what the guest sends. Each is told to the page from its
//! thread (`Page::tell` takes a call from any).
//!
//! Not flooding the page. The host can send faster than a guest takes. A
//! connection's reader stops once `WINDOW` bytes were told to the page and
//! not yet taken by the guest (`Took`), so what waits in between is
//! bounded.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use super::Page;
use super::calls::{Call, FromGuest, ToGuest};
use super::reach::{self, Hosts, Refused};

/// How long a connection may take to open, to each address tried.
const CONNECTS_WITHIN: Duration = Duration::from_secs(15);

/// The most bytes told to the page and not yet taken by the guest, for
/// one connection.
const WINDOW: usize = 1024 * 1024;

/// The most bytes read from a host at once: one message to the page.
const MOST_AT_ONCE: usize = 64 * 1024;

/// The most connections one machine may have open at once.
const MOST_CONNECTIONS: usize = 64;

/// How names become addresses. The app's is the system's resolver, with
/// every address checked (`System`); a test's maps a name to a server of
/// its own.
pub trait Resolve: Send + Sync {
    /// The addresses to connect to for `name`, each one allowed.
    fn addresses(&self, name: &str) -> Result<Vec<IpAddr>, Refused>;
}

/// The system's resolver, and the check that every address is public.
pub struct System;

impl Resolve for System {
    fn addresses(&self, name: &str) -> Result<Vec<IpAddr>, Refused> {
        // (`to_socket_addrs`: the system's own lookup, getaddrinfo. The
        // port is only there because it asks for one.)
        let found: Vec<IpAddr> = (name, 443).to_socket_addrs().map(|found| found.map(|address| address.ip()).collect()).unwrap_or_default();
        reach::checked(found)
    }
}

/// What one machine sent, fetched, and was refused: for the person to see.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counts {
    /// Each name it reached: how many connections, and the bytes each way.
    pub reached: BTreeMap<String, Reached>,
    /// Each name (or address) it was refused: how many times.
    pub refused: BTreeMap<String, u64>,
}

/// What a machine did with one host.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reached {
    pub connections: u64,
    /// Bytes the guest fetched from it.
    pub down: u64,
    /// Bytes the guest sent to it.
    pub up: u64,
}

impl Counts {
    /// All the bytes fetched, from every host.
    pub fn down(&self) -> u64 {
        self.reached.values().map(|reached| reached.down).sum()
    }

    /// All the bytes sent, to every host.
    pub fn up(&self) -> u64 {
        self.reached.values().map(|reached| reached.up).sum()
    }
}

/// A machine whose network is on.
struct Machine {
    hosts: Hosts,
    /// The names it was given a stand-in address for, in order: the first
    /// has 198.18.0.1.
    stand_ins: Vec<String>,
}

/// What the guest sends on a connection, for its writer.
enum Up {
    Bytes(Vec<u8>),
    /// The guest has sent its last: the far side is told (a half-close).
    End,
    /// The connection is over: its writer stops.
    Over,
}

/// One connection that is open, or opening.
struct Connection {
    machine: String,
    page: Arc<dyn Page>,
    /// To its writer.
    up: Mutex<Sender<Up>>,
    /// The bytes told to the page and not yet taken by the guest.
    waiting: Mutex<usize>,
    /// Woken when the guest took some, or the connection is over.
    taken: Condvar,
    /// The guest dropped it, or its machine may reach nothing any more.
    over: AtomicBool,
    /// The socket, once open: to shut it under a reader that waits.
    socket: Mutex<Option<TcpStream>>,
}

impl Connection {
    /// It is over: its reader and writer stop, and the socket is shut.
    fn end(&self) {
        self.over.store(true, Ordering::SeqCst);
        if let Some(socket) = held(&self.socket).as_ref() {
            let _ = socket.shutdown(Shutdown::Both);
        }
        // (Its writer may never have started, or have ended: then nobody hears.)
        let _ = held(&self.up).send(Up::Over);
        self.taken.notify_all();
    }
}

/// The relay of one program: the machines whose network is on, what each
/// has open, and what each did.
pub struct Relay {
    resolver: Arc<dyn Resolve>,
    machines: Mutex<BTreeMap<String, Machine>>,
    connections: Mutex<BTreeMap<u64, Arc<Connection>>>,
    counts: Mutex<BTreeMap<String, Counts>>,
}

/// A lock, taken. (A lock is "poisoned" when a thread stopped while holding
/// it. Each change here puts a whole value in, so it is used as it is.)
fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The app's own relay: one for the whole program, on the system's resolver.
pub fn the() -> Arc<Relay> {
    static RELAY: OnceLock<Arc<Relay>> = OnceLock::new();
    Arc::clone(RELAY.get_or_init(|| Relay::on(Arc::new(System))))
}

/// The stand-in address of the name at this place in a machine's list.
fn stand_in(place: usize) -> Option<String> {
    // 198.18.0.1 to 198.19.255.254: more names than any list holds.
    let number = u32::try_from(place).ok()?.checked_add(1).filter(|number| *number < 0x0001_ffff)?;
    Some(Ipv4Addr::from(u32::from(Ipv4Addr::new(198, 18, 0, 0)) + number).to_string())
}

/// The place in a machine's list a stand-in address names.
fn place_of(address: &str) -> Option<usize> {
    let address: Ipv4Addr = address.parse().ok()?;
    let number = u32::from(address).checked_sub(u32::from(Ipv4Addr::new(198, 18, 0, 0)))?;
    (1..0x0001_ffff).contains(&number).then(|| number as usize - 1)
}

impl Relay {
    /// A relay that resolves names with `resolver`.
    pub fn on(resolver: Arc<dyn Resolve>) -> Arc<Relay> {
        Arc::new(Relay { resolver, machines: Mutex::default(), connections: Mutex::default(), counts: Mutex::default() })
    }

    /// From now on the machine `machine` may reach the hosts of `hosts`.
    /// Called when a machine starts whose session's document says its
    /// network is on, and by nothing a guest or a page can ask for.
    pub fn allow(&self, machine: &str, hosts: Hosts) {
        held(&self.machines).insert(machine.to_string(), Machine { hosts, stand_ins: Vec::new() });
    }

    /// From now on the machine `machine` reaches nothing: what it has open
    /// is dropped. What it did stays counted.
    pub fn forbid(&self, machine: &str) {
        held(&self.machines).remove(machine);
        self.drop_where(|connection| connection.machine == machine);
    }

    /// Whether the machine may reach anything now.
    pub fn allows(&self, machine: &str) -> bool {
        held(&self.machines).contains_key(machine)
    }

    /// `page` is gone, with every machine in it: every connection carried
    /// for it is dropped.
    pub fn lost(&self, page: &Arc<dyn Page>) {
        self.drop_where(|connection| Arc::ptr_eq(&connection.page, page));
    }

    /// What the machine did so far, when it did anything.
    pub fn counts(&self, machine: &str) -> Option<Counts> {
        held(&self.counts).get(machine).cloned()
    }

    /// Nothing is remembered of the machine any more: it is gone for good.
    pub fn forget(&self, machine: &str) {
        self.forbid(machine);
        held(&self.counts).remove(machine);
    }

    /// Drop every connection `which` is true of.
    fn drop_where(&self, which: impl Fn(&Connection) -> bool) {
        let dropped: Vec<Arc<Connection>> = {
            let mut connections = held(&self.connections);
            let numbers: Vec<u64> = connections.iter().filter(|(_, connection)| which(connection)).map(|(number, _)| *number).collect();
            numbers.iter().filter_map(|number| connections.remove(number)).collect()
        };
        // (Ended with the lock let go: shutting a socket may take a moment.)
        for connection in dropped {
            connection.end();
        }
    }

    /// Count one refusal of `machine`, under the name or address asked for.
    fn refuse(&self, machine: &str, asked: &str) {
        // (A guest chooses what it asks for: the name is cut, and the
        // names counted are bounded, so it cannot fill the app's memory.)
        let asked: String = asked.chars().take(80).collect();
        let mut counts = held(&self.counts);
        let refused = &mut counts.entry(machine.to_string()).or_default().refused;
        if refused.len() < 200 || refused.contains_key(&asked) {
            *refused.entry(asked).or_default() += 1;
        }
    }

    /// Count what `machine` did with the host `name`.
    fn count(&self, machine: &str, name: &str, change: impl FnOnce(&mut Reached)) {
        change(held(&self.counts).entry(machine.to_string()).or_default().reached.entry(name.to_string()).or_default());
    }

    /// The page said what a guest wants. Never waits: called on the main
    /// thread, where the page's messages arrive.
    pub fn heard(self: &Arc<Self>, page: &Arc<dyn Page>, said: FromGuest) {
        match said {
            FromGuest::Lookup { machine, asked, name } => {
                let address = self.look_up(&machine, &name);
                if address.is_err() {
                    self.refuse(&machine, &name);
                }
                page.tell(Call::Net(ToGuest::Looked { asked, address: address.ok() }));
            }
            FromGuest::Connect { machine, connection, host, port } => match self.may_connect(&machine, &host, port) {
                Ok(name) => self.open(page, machine, connection, name, port),
                Err(refused) => {
                    // Counted under what the person can read: a name on
                    // the list with the port it was refused on, else the
                    // address as the guest gave it.
                    let asked = match (&refused, self.stood_in(&machine, &host)) {
                        (Refused::Port(port), Some(name)) => format!("{name}:{port}"),
                        _ => host,
                    };
                    self.refuse(&machine, &asked);
                    page.tell(Call::Net(ToGuest::Closed { connection, why: Some(refused.words()) }));
                }
            },
            FromGuest::Send { connection, bytes } => self.pass_up(connection, Up::Bytes(bytes)),
            FromGuest::End { connection } => self.pass_up(connection, Up::End),
            FromGuest::Close { connection } => self.drop_where_numbered(connection),
            FromGuest::Took { connection, count } => {
                let found = held(&self.connections).get(&connection).cloned();
                if let Some(found) = found {
                    let mut waiting = held(&found.waiting);
                    *waiting = waiting.saturating_sub(count);
                    found.taken.notify_all();
                }
            }
        }
    }

    /// The stand-in address `machine` is given for `name`: only for a name
    /// on its list, and only while its network is on. Nothing is resolved.
    fn look_up(&self, machine: &str, name: &str) -> Result<String, Refused> {
        let mut machines = held(&self.machines);
        let machine = machines.get_mut(machine).ok_or(Refused::NoNetwork)?;
        let name = reach::named(&machine.hosts, name)?;
        let place = match machine.stand_ins.iter().position(|given| *given == name) {
            Some(place) => place,
            None => {
                machine.stand_ins.push(name);
                machine.stand_ins.len() - 1
            }
        };
        stand_in(place).ok_or(Refused::NotOnTheList)
    }

    /// The name the stand-in address `host` stands for, for `machine`.
    fn stood_in(&self, machine: &str, host: &str) -> Option<String> {
        let machines = held(&self.machines);
        place_of(host).and_then(|place| machines.get(machine)?.stand_ins.get(place).cloned())
    }

    /// The name `machine` may connect to at `host` and `port`: `host` must
    /// be a stand-in address this machine was given, and the port one of
    /// the web's two. Anything else is refused, a real address first of all.
    fn may_connect(&self, machine: &str, host: &str, port: u16) -> Result<String, Refused> {
        let machines = held(&self.machines);
        let allowed = machines.get(machine).ok_or(Refused::NoNetwork)?;
        let name = place_of(host).and_then(|place| allowed.stand_ins.get(place)).ok_or(Refused::AnAddress)?;
        // (Asked again: the list is the machine's own, so this cannot
        // fail, and it costs nothing to be sure.)
        let name = reach::named(&allowed.hosts, name)?;
        reach::port(port)?;
        Ok(name)
    }

    /// Open the connection `number` of `machine` to `name`, on a thread of
    /// its own.
    fn open(self: &Arc<Self>, page: &Arc<dyn Page>, machine: String, number: u64, name: String, port: u16) {
        let (up, typed) = channel();
        let connection = Arc::new(Connection {
            machine: machine.clone(),
            page: Arc::clone(page),
            up: Mutex::new(up),
            waiting: Mutex::new(0),
            taken: Condvar::new(),
            over: AtomicBool::new(false),
            socket: Mutex::new(None),
        });
        {
            let mut connections = held(&self.connections);
            let open = connections.values().filter(|one| one.machine == machine).count();
            // A number already in use is the page's mistake, and too many
            // at once a guest's: neither is carried.
            if open >= MOST_CONNECTIONS || connections.contains_key(&number) {
                drop(connections);
                return page.tell(Call::Net(ToGuest::Closed { connection: number, why: Some(format!("it has {MOST_CONNECTIONS} connections open already")) }));
            }
            connections.insert(number, Arc::clone(&connection));
        }
        let relay = Arc::clone(self);
        let carried = Arc::clone(&connection);
        // (`move`: the thread takes its handles with it.)
        let started = std::thread::Builder::new().name(format!("relay {name}")).spawn(move || relay.carry(&carried, number, &name, port, typed));
        if let Err(problem) = started {
            self.drop_where_numbered(number);
            page.tell(Call::Net(ToGuest::Closed { connection: number, why: Some(format!("no thread could be started for it: {problem}")) }));
        }
    }

    /// A connection's own thread: resolve, check, connect, then read what
    /// the host sends until it ends. Tells the page how each step went.
    fn carry(self: &Arc<Self>, connection: &Arc<Connection>, number: u64, name: &str, port: u16, typed: Receiver<Up>) {
        let tell = |what: ToGuest| connection.page.tell(Call::Net(what));
        let addresses = match self.resolver.addresses(name) {
            Ok(addresses) => addresses,
            Err(refused) => {
                self.refuse(&connection.machine, name);
                self.drop_where_numbered(number);
                return tell(ToGuest::Closed { connection: number, why: Some(format!("{name}: {}", refused.words())) });
            }
        };
        // Connected by number, to an address just checked: nothing is
        // resolved again.
        let socket = addresses.iter().find_map(|address| TcpStream::connect_timeout(&SocketAddr::new(*address, port), CONNECTS_WITHIN).ok());
        let Some(socket) = socket.filter(|_| !connection.over.load(Ordering::SeqCst)) else {
            self.drop_where_numbered(number);
            return tell(ToGuest::Closed { connection: number, why: Some(format!("{name} could not be reached on port {port}")) });
        };
        let _ = socket.set_nodelay(true);
        let (Ok(shut), Ok(written)) = (socket.try_clone(), socket.try_clone()) else {
            self.drop_where_numbered(number);
            return tell(ToGuest::Closed { connection: number, why: Some("the system gave no second handle on its socket".to_string()) });
        };
        *held(&connection.socket) = Some(shut);
        // Dropped while it opened: the socket is shut now that it is known.
        if connection.over.load(Ordering::SeqCst) {
            return connection.end();
        }
        self.count(&connection.machine, name, |reached| reached.connections += 1);
        tell(ToGuest::Connected { connection: number });
        self.write_what_the_guest_sends(connection, number, name, written, typed);
        let mut socket = socket;
        let mut bytes = vec![0; MOST_AT_ONCE];
        loop {
            // Wait while the guest has not taken what it was given.
            let mut waiting = held(&connection.waiting);
            while *waiting >= WINDOW && !connection.over.load(Ordering::SeqCst) {
                waiting = connection.taken.wait_timeout(waiting, Duration::from_secs(1)).unwrap_or_else(PoisonError::into_inner).0;
            }
            drop(waiting);
            if connection.over.load(Ordering::SeqCst) {
                return;
            }
            match socket.read(&mut bytes) {
                // The host has sent its last. The guest may still send:
                // the connection stays until the guest drops it.
                Ok(0) => return tell(ToGuest::Ended { connection: number }),
                Ok(count) => {
                    *held(&connection.waiting) += count;
                    self.count(&connection.machine, name, |reached| reached.down += count as u64);
                    tell(ToGuest::Data { connection: number, bytes: bytes[..count].to_vec() });
                }
                Err(problem) if problem.kind() == std::io::ErrorKind::Interrupted => {}
                Err(problem) => {
                    // One the guest dropped fails here too, and says nothing.
                    if !connection.over.load(Ordering::SeqCst) {
                        self.drop_where_numbered(number);
                        tell(ToGuest::Closed { connection: number, why: Some(problem.to_string()) });
                    }
                    return;
                }
            }
        }
    }

    /// Start the thread that writes what the guest sends to the host, in
    /// order, until the connection is over.
    fn write_what_the_guest_sends(self: &Arc<Self>, connection: &Arc<Connection>, number: u64, name: &str, mut socket: TcpStream, typed: Receiver<Up>) {
        let (relay, written, name) = (Arc::clone(self), Arc::clone(connection), name.to_string());
        let started = std::thread::Builder::new().name(format!("relay {name} up")).spawn(move || {
            // (`for … in typed`: each thing sent, as it comes.)
            for up in typed {
                let done = match up {
                    Up::Bytes(bytes) => socket.write_all(&bytes).map(|()| {
                        relay.count(&written.machine, &name, |reached| reached.up += bytes.len() as u64);
                        written.page.tell(Call::Net(ToGuest::Sent { connection: number, count: bytes.len() }));
                    }),
                    Up::End => socket.shutdown(Shutdown::Write),
                    Up::Over => return,
                };
                if let Err(problem) = done {
                    if !written.over.load(Ordering::SeqCst) {
                        relay.drop_where_numbered(number);
                        written.page.tell(Call::Net(ToGuest::Closed { connection: number, why: Some(problem.to_string()) }));
                    }
                    return;
                }
            }
        });
        if started.is_err() {
            // With no writer nothing the guest sends would leave: dropped.
            self.drop_where_numbered(number);
            connection.page.tell(Call::Net(ToGuest::Closed { connection: number, why: Some("no thread could be started for it".to_string()) }));
        }
    }

    /// Hand something the guest sent to its connection's writer. One for
    /// a connection that is gone is let go.
    fn pass_up(&self, number: u64, up: Up) {
        let found = held(&self.connections).get(&number).cloned();
        if let Some(found) = found {
            // (The writer may have ended: then nobody needs it.)
            let _ = held(&found.up).send(up);
        }
    }

    /// Drop the connection `number`, when it is there.
    fn drop_where_numbered(&self, number: u64) {
        let dropped = held(&self.connections).remove(&number);
        if let Some(dropped) = dropped {
            dropped.end();
        }
    }

    /// How many connections are open or opening: for a test to wait on.
    #[cfg(test)]
    fn open_now(&self) -> usize {
        held(&self.connections).len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel_host::tests::Scripted;
    use std::net::TcpListener;
    use std::time::Instant;

    /// A resolver for a test: each name goes to the address it was given,
    /// unchecked, so an allowed name can stand for a server of the test's
    /// own on this machine. (The app's, `System`, checks: tried below.)
    struct Mapped(BTreeMap<String, Vec<IpAddr>>);

    impl Resolve for Mapped {
        fn addresses(&self, name: &str) -> Result<Vec<IpAddr>, Refused> {
            self.0.get(name).cloned().ok_or(Refused::NotFound)
        }
    }

    /// A resolver that must never be asked.
    struct Never;

    impl Resolve for Never {
        fn addresses(&self, name: &str) -> Result<Vec<IpAddr>, Refused> {
            panic!("{name} was resolved, and nothing should have been");
        }
    }

    fn hosts() -> Hosts {
        Hosts::read("- packages.example.org\n- other.example.org\n")
    }

    /// An echo server on this machine, standing in for a host: it sends
    /// back what it is sent, and its last when the other side sent its
    /// last. Its port.
    fn echo() -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                std::thread::spawn(move || {
                    let mut bytes = [0; 4096];
                    while let Ok(count) = stream.read(&mut bytes) {
                        if count == 0 || stream.write_all(&bytes[..count]).is_err() {
                            break;
                        }
                    }
                    let _ = stream.shutdown(Shutdown::Write);
                });
            }
        });
        port
    }

    /// What the page was told of the network, in order.
    fn told(scripted: &Scripted) -> Vec<ToGuest> {
        scripted.calls().into_iter().filter_map(|call| if let Call::Net(what) = call { Some(what) } else { None }).collect()
    }

    /// Wait until `done` is true of what the page was told, at most five seconds.
    fn until(scripted: &Scripted, done: impl Fn(&[ToGuest]) -> bool) -> Vec<ToGuest> {
        let began = Instant::now();
        loop {
            let now = told(scripted);
            if done(&now) {
                return now;
            }
            assert!(began.elapsed() < Duration::from_secs(5), "not in time: {now:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// The bytes the page was given for a connection, in order.
    fn data(told: &[ToGuest], number: u64) -> Vec<u8> {
        told.iter().filter_map(|what| if let ToGuest::Data { connection, bytes } = what { (*connection == number).then_some(bytes.clone()) } else { None }).flatten().collect()
    }

    fn lookup(relay: &Arc<Relay>, page: &Arc<dyn Page>, scripted: &Scripted, machine: &str, name: &str) -> Option<String> {
        let asked = told(scripted).len() as u64 + 1000;
        relay.heard(page, FromGuest::Lookup { machine: machine.into(), asked, name: name.into() });
        let found = told(scripted).into_iter().find_map(|what| if let ToGuest::Looked { asked: of, address } = what { (of == asked).then_some(address) } else { None });
        found.expect("a lookup is answered at once")
    }

    #[test]
    fn a_stand_in_address_names_a_place_in_the_list_and_nothing_else_does() {
        assert_eq!(stand_in(0).as_deref(), Some("198.18.0.1"));
        assert_eq!(stand_in(255).as_deref(), Some("198.18.1.0"));
        assert_eq!((place_of("198.18.0.1"), place_of("198.18.1.0"), place_of("198.19.255.254")), (Some(0), Some(255), Some(0x1fffd)));
        for other in ["198.18.0.0", "198.19.255.255", "198.20.0.1", "198.17.255.255", "127.0.0.1", "10.0.2.2", "151.101.2.132", "::1", "packages.example.org", ""] {
            assert_eq!(place_of(other), None, "{other}");
        }
        assert_eq!(stand_in(0x1fffe), None);
    }

    #[test]
    fn a_machine_whose_network_is_off_is_let_through_nothing_and_nothing_is_resolved() {
        let relay = Relay::on(Arc::new(Never));
        let (page, scripted) = Scripted::new();
        // Never allowed: off is how every machine starts.
        assert!(!relay.allows("shell-1"));
        assert_eq!(lookup(&relay, &page, &scripted, "shell-1", "packages.example.org"), None);
        relay.heard(&page, FromGuest::Connect { machine: "shell-1".into(), connection: 1, host: "198.18.0.1".into(), port: 443 });
        assert_eq!(told(&scripted).last(), Some(&ToGuest::Closed { connection: 1, why: Some("its network is switched off".into()) }));
        assert_eq!(relay.open_now(), 0);
        // Another machine's being on does not switch this one on.
        relay.allow("shell-2", hosts());
        assert_eq!(lookup(&relay, &page, &scripted, "shell-1", "packages.example.org"), None);
        // Switched on, then off again: nothing once more.
        relay.allow("shell-1", hosts());
        assert_eq!(lookup(&relay, &page, &scripted, "shell-1", "packages.example.org").as_deref(), Some("198.18.0.1"));
        relay.forbid("shell-1");
        assert_eq!(lookup(&relay, &page, &scripted, "shell-1", "packages.example.org"), None);
        let refused = relay.counts("shell-1").unwrap().refused;
        assert_eq!(refused.get("packages.example.org"), Some(&3));
        assert_eq!(refused.get("198.18.0.1"), Some(&1));
    }

    #[test]
    fn only_a_name_on_the_list_is_found_and_each_refusal_is_counted_under_its_name() {
        let relay = Relay::on(Arc::new(Never));
        let (page, scripted) = Scripted::new();
        relay.allow("shell-1", hosts());
        assert_eq!(lookup(&relay, &page, &scripted, "shell-1", "packages.example.org").as_deref(), Some("198.18.0.1"));
        assert_eq!(lookup(&relay, &page, &scripted, "shell-1", "other.example.org").as_deref(), Some("198.18.0.2"));
        // The same name again has the same stand-in.
        assert_eq!(lookup(&relay, &page, &scripted, "shell-1", "Packages.Example.org.").as_deref(), Some("198.18.0.1"));
        for other in ["example.com", "example.com", "evil.packages.example.org", "192.168.1.1", "localhost"] {
            assert_eq!(lookup(&relay, &page, &scripted, "shell-1", other), None, "{other}");
        }
        let counts = relay.counts("shell-1").unwrap();
        assert_eq!(counts.refused, BTreeMap::from([("example.com".to_string(), 2), ("evil.packages.example.org".to_string(), 1), ("192.168.1.1".to_string(), 1), ("localhost".to_string(), 1)]));
        assert!(counts.reached.is_empty());
    }

    #[test]
    fn a_connection_to_anything_but_a_stand_in_of_its_own_or_on_another_port_is_refused() {
        let relay = Relay::on(Arc::new(Never));
        let (page, scripted) = Scripted::new();
        relay.allow("shell-1", hosts());
        relay.allow("shell-2", hosts());
        assert_eq!(lookup(&relay, &page, &scripted, "shell-1", "packages.example.org").as_deref(), Some("198.18.0.1"));
        let connect = |connection: u64, machine: &str, host: &str, port: u16| {
            relay.heard(&page, FromGuest::Connect { machine: machine.into(), connection, host: host.into(), port });
            match told(&scripted).last() {
                Some(ToGuest::Closed { connection: of, why: Some(why) }) if *of == connection => why.clone(),
                other => panic!("{host}:{port} was not refused: {other:?}"),
            }
        };
        // A real address, this Mac, the home network, the gateway, a name: each is "numbers", or no stand-in.
        for (number, host) in ["151.101.2.132", "127.0.0.1", "192.168.1.1", "10.0.2.2", "169.254.169.254", "::1", "packages.example.org", "198.18.0.2", "198.18.0.0"].into_iter().enumerate() {
            assert!(connect(number as u64 + 1, "shell-1", host, 443).contains("never let through"), "{host}");
        }
        // Another machine's stand-in is not this machine's.
        assert!(connect(20, "shell-2", "198.18.0.1", 443).contains("never let through"));
        // Its own stand-in, on a port that is not the web's.
        assert_eq!(connect(21, "shell-1", "198.18.0.1", 22), "port 22 is not let through, only 80 and 443");
        assert_eq!(connect(22, "shell-1", "198.18.0.1", 8080), "port 8080 is not let through, only 80 and 443");
        assert_eq!(relay.open_now(), 0);
        // Each is counted under what was asked for: an address as it was
        // given, a name on the list with the port it was refused on.
        let refused = relay.counts("shell-1").unwrap().refused;
        assert_eq!((refused.get("127.0.0.1"), refused.get("packages.example.org:22"), refused.get("packages.example.org:8080")), (Some(&1), Some(&1), Some(&1)));
        assert_eq!(relay.counts("shell-2").unwrap().refused.get("198.18.0.1"), Some(&1));
    }

    #[test]
    fn the_apps_own_resolver_refuses_a_name_that_resolves_to_this_machine() {
        // `localhost` is resolved by the system with no network, to 127.0.0.1 and ::1.
        assert!(matches!(System.addresses("localhost"), Err(Refused::NotPublic(address)) if address.is_loopback()));
    }

    #[test]
    fn a_name_on_the_list_that_resolves_to_a_private_address_is_refused_when_it_connects() {
        // A resolver that answers as a poisoned one would, through the same check the app's makes.
        struct Poisoned;
        impl Resolve for Poisoned {
            fn addresses(&self, _name: &str) -> Result<Vec<IpAddr>, Refused> {
                reach::checked(vec!["151.101.2.132".parse().unwrap(), "192.168.1.10".parse().unwrap()])
            }
        }
        let relay = Relay::on(Arc::new(Poisoned));
        let (page, scripted) = Scripted::new();
        relay.allow("shell-1", hosts());
        assert_eq!(lookup(&relay, &page, &scripted, "shell-1", "packages.example.org").as_deref(), Some("198.18.0.1"));
        relay.heard(&page, FromGuest::Connect { machine: "shell-1".into(), connection: 1, host: "198.18.0.1".into(), port: 443 });
        let now = until(&scripted, |told| told.iter().any(|what| matches!(what, ToGuest::Closed { connection: 1, .. })));
        assert_eq!(now.last(), Some(&ToGuest::Closed { connection: 1, why: Some("packages.example.org: it resolved to 192.168.1.10, which is not a public address".into()) }));
        assert!(!now.iter().any(|what| matches!(what, ToGuest::Connected { .. })));
        assert_eq!(relay.counts("shell-1").unwrap().refused.get("packages.example.org"), Some(&1));
        assert_eq!(relay.open_now(), 0);
    }

    #[test]
    fn bytes_are_carried_both_ways_to_an_allowed_name_and_counted() {
        let port = echo();
        // The echo server has a port of its own, which is not the web's:
        // so what a guest's connect is checked by is asked here
        // (`may_connect`, with 443), and the connection then opened as
        // `heard` opens it (`open`), to the port the server has.
        let relay = Relay::on(Arc::new(Mapped(BTreeMap::from([("packages.example.org".to_string(), vec![IpAddr::V4(Ipv4Addr::LOCALHOST)])]))));
        let (page, scripted) = Scripted::new();
        relay.allow("shell-1", hosts());
        assert_eq!(lookup(&relay, &page, &scripted, "shell-1", "packages.example.org").as_deref(), Some("198.18.0.1"));
        assert_eq!(relay.may_connect("shell-1", "198.18.0.1", 443), Ok("packages.example.org".to_string()));
        relay.open(&page, "shell-1".into(), 7, "packages.example.org".into(), port);
        until(&scripted, |told| told.contains(&ToGuest::Connected { connection: 7 }));

        relay.heard(&page, FromGuest::Send { connection: 7, bytes: b"hello ".to_vec() });
        relay.heard(&page, FromGuest::Send { connection: 7, bytes: b"there".to_vec() });
        let now = until(&scripted, |told| data(told, 7).len() == 11);
        assert_eq!(data(&now, 7), b"hello there");
        assert!(now.contains(&ToGuest::Sent { connection: 7, count: 6 }) && now.contains(&ToGuest::Sent { connection: 7, count: 5 }));

        // The guest sends its last: the far side does too, and says so.
        relay.heard(&page, FromGuest::End { connection: 7 });
        until(&scripted, |told| told.contains(&ToGuest::Ended { connection: 7 }));
        // It stays until the guest drops it.
        assert_eq!(relay.open_now(), 1);
        relay.heard(&page, FromGuest::Close { connection: 7 });
        assert_eq!(relay.open_now(), 0);

        let counts = relay.counts("shell-1").unwrap();
        assert_eq!(counts.reached.get("packages.example.org"), Some(&Reached { connections: 1, down: 11, up: 11 }));
        assert_eq!((counts.down(), counts.up()), (11, 11));
        assert!(counts.refused.is_empty());
    }

    #[test]
    fn the_host_is_read_no_faster_than_the_guest_takes() {
        // A server that sends far more than the window, at once.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        const SENT: usize = 4 * WINDOW;
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.write_all(&vec![7; SENT]);
        });
        let relay = Relay::on(Arc::new(Mapped(BTreeMap::from([("packages.example.org".to_string(), vec![IpAddr::V4(Ipv4Addr::LOCALHOST)])]))));
        let (page, scripted) = Scripted::new();
        relay.allow("shell-1", hosts());
        relay.open(&page, "shell-1".into(), 9, "packages.example.org".into(), port);
        // With nothing taken, at most a window and one read more is told.
        until(&scripted, |told| data(told, 9).len() >= WINDOW);
        std::thread::sleep(Duration::from_millis(150));
        let held_back = data(&told(&scripted), 9).len();
        assert!(held_back < WINDOW + MOST_AT_ONCE, "{held_back} bytes were told with none taken");
        // As the guest takes, the rest comes: all of it, in the end.
        let began = Instant::now();
        let mut taken = 0;
        while taken < SENT {
            assert!(began.elapsed() < Duration::from_secs(10), "{taken} of {SENT} bytes came");
            let got = data(&told(&scripted), 9).len();
            if got > taken {
                relay.heard(&page, FromGuest::Took { connection: 9, count: got - taken });
                taken = got;
            } else {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        until(&scripted, |told| told.contains(&ToGuest::Ended { connection: 9 }));
        assert_eq!(relay.counts("shell-1").unwrap().down(), SENT as u64);
    }

    #[test]
    fn switching_a_machines_network_off_drops_what_it_has_open() {
        let port = echo();
        let relay = Relay::on(Arc::new(Mapped(BTreeMap::from([("packages.example.org".to_string(), vec![IpAddr::V4(Ipv4Addr::LOCALHOST)])]))));
        let (page, scripted) = Scripted::new();
        relay.allow("shell-1", hosts());
        relay.allow("shell-2", hosts());
        relay.open(&page, "shell-1".into(), 1, "packages.example.org".into(), port);
        relay.open(&page, "shell-2".into(), 2, "packages.example.org".into(), port);
        until(&scripted, |told| told.contains(&ToGuest::Connected { connection: 1 }) && told.contains(&ToGuest::Connected { connection: 2 }));
        relay.forbid("shell-1");
        assert_eq!(relay.open_now(), 1);
        // What it sends now goes nowhere; the other machine's still echoes.
        relay.heard(&page, FromGuest::Send { connection: 1, bytes: b"lost".to_vec() });
        relay.heard(&page, FromGuest::Send { connection: 2, bytes: b"kept".to_vec() });
        let now = until(&scripted, |told| data(told, 2) == b"kept");
        assert!(data(&now, 1).is_empty());
        // A page that is gone takes its connections with it.
        relay.lost(&page);
        assert_eq!(relay.open_now(), 0);
    }

    #[test]
    fn a_host_that_does_not_answer_is_said_and_nothing_stays_open() {
        // A port nothing listens on: bound, then let go of.
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let relay = Relay::on(Arc::new(Mapped(BTreeMap::from([("packages.example.org".to_string(), vec![IpAddr::V4(Ipv4Addr::LOCALHOST)])]))));
        let (page, scripted) = Scripted::new();
        relay.allow("shell-1", hosts());
        relay.open(&page, "shell-1".into(), 3, "packages.example.org".into(), port);
        let now = until(&scripted, |told| told.iter().any(|what| matches!(what, ToGuest::Closed { connection: 3, .. })));
        assert_eq!(now.last(), Some(&ToGuest::Closed { connection: 3, why: Some(format!("packages.example.org could not be reached on port {port}")) }));
        assert_eq!(relay.open_now(), 0);
    }
}
