//! `dry --check-installs`: one real Linux machine inside this program, with
//! no window, whose network is on: it fetches a package from Alpine's own
//! mirror, is stopped, is started again, and still has the package. It is
//! how the relay and the disk are tried for real: their tests beside them
//! use a server on this Mac and a page that is a list.
//!
//! ```text
//!   the main thread: the system's main loop, with no window and no Dock icon
//!   a thread of its own:
//!     a machine with a network and a disk ──► apk add python3 ──► python3 says 42
//!     a host that is not on the list, this Mac, an address ──► each refused, and counted
//!     stopped ──► started again with NO network, on the same disk ──► python3 still says 42
//!     its disk deleted ──► the page keeps none by that name
//! ```
//!
//! It needs the network, and fetches about 12 MB from
//! `dl-cdn.alpinelinux.org` into the machine (nothing onto this Mac but
//! the machine's own disk, which is deleted at the end).
//!
//! `dry --check-installs <file>` instead runs each line of the file as one
//! command in such a machine, as the machine's user (who has `sudo`), and
//! says what each wrote and how long it took: how a set of packages is
//! tried by hand. Its disk, `dry-installs-by-hand`, is kept from one run
//! to the next, so what was installed stays; `--fresh` after the file
//! deletes it first. A line that starts with `#` is said, not run. The
//! machine may reach the hosts of the shipped list; `--hosts <list>` after
//! the file gives a list file of the person's own instead (as
//! `machines/hosts.md` is in the app's state), to try a host before it is
//! put on the list. `--delete` deletes its disk at the end.
//!
//! | exit code | means |
//! |-----------|-------|
//! | 0         | every step did what it should (with a file: every line was run) |
//! | 1         | a step did not, and which is said |

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::calls::Call;
use super::reach::{Hosts, SHIPPED};
use super::{in_the_app, kernels, relay};

/// How long one command may take: a large package set is fetched and
/// unpacked by an emulated machine, which takes minutes.
const AT_MOST: Duration = Duration::from_secs(40 * 60);

/// Run the check, and never come back: the main thread runs the system's
/// main loop, and the steps' thread ends the program with the exit code.
pub fn from_terminal(arguments: &[String]) -> i32 {
    super::begin();
    let arguments = arguments.to_vec();
    let steps = std::thread::Builder::new().name("check".into()).spawn(move || {
        let done = match arguments.first() {
            None => proof(),
            Some(file) => {
                let fresh = arguments[1..].iter().any(|flag| flag == "--fresh");
                // (`position`: where the flag is; the list file comes after it.)
                let hosts = arguments.iter().position(|flag| flag == "--hosts").and_then(|at| arguments.get(at + 1));
                let delete = arguments[1..].iter().any(|flag| flag == "--delete");
                by_hand(file, fresh, delete, hosts.map(String::as_str))
            }
        };
        let code = match done {
            Ok(()) => 0,
            Err(what) => {
                println!("NOT DONE: {what}");
                1
            }
        };
        std::process::exit(code);
    });
    if let Err(problem) = steps {
        println!("NOT DONE: no thread could be started for the check: {problem}");
        return 1;
    }
    super::check::main_loop();
    println!("NOT DONE: the system's main loop could not be run");
    1
}

/// A machine for the check: its id, the disk it is on, and the hosts it
/// may reach while its network is on.
struct Machine {
    id: &'static str,
    disk: String,
    hosts: Hosts,
}

impl Machine {
    /// Say how the machine is equipped when it is next made, and tell the
    /// relay whether it may reach anything: as a session's start does from
    /// its document (`sessions.rs`).
    fn equip(&self, network: bool) -> Result<(), String> {
        match network {
            true => relay::the().allow(self.id, self.hosts.clone()),
            false => relay::the().forbid(self.id),
        }
        kernels::ask_and_wait(&in_the_app(), "equip", vec![self.id.to_string(), network.to_string(), self.disk.clone()], AT_MOST).map(|_| ())
    }

    /// Run one command in it, as its user, in its work folder. What it
    /// wrote, whether it failed, and how long it took.
    fn run(&self, command: &str) -> Result<(String, bool, Duration), String> {
        let began = Instant::now();
        let came = super::run(self.id, "{}", "run-command", &json!({ "command": command }).to_string(), AT_MOST)?;
        let came: Value = serde_json::from_str(&came).map_err(|problem| format!("what the machine gave back could not be read: {problem}"))?;
        Ok((came["words"].as_str().unwrap_or_default().to_string(), came["failed"].as_bool().unwrap_or(true), began.elapsed()))
    }

    /// Run a command that must go well, say it, and give what it wrote.
    fn must(&self, command: &str) -> Result<String, String> {
        let (wrote, failed, took) = self.run(command)?;
        println!("$ {command}    ({:.1} s)\n{}", took.as_secs_f32(), indented(&wrote));
        match failed {
            false => Ok(wrote),
            true => Err(format!("`{command}` failed")),
        }
    }

    /// Stop it, and wait until it has stopped: by then what it held is
    /// written to its disk. How long that took.
    fn stop(&self) -> Result<Duration, String> {
        let began = Instant::now();
        relay::the().forbid(self.id);
        in_the_app().tell(Call::Stop { id: self.id.to_string() });
        // (The page answers once no machine is stopping. The last
        // machine's stop also lets the page go, which answers for it.)
        let _ = kernels::ask_and_wait(&in_the_app(), "settled", Vec::new(), Duration::from_secs(60));
        Ok(began.elapsed())
    }

    /// What the page says the machine uses: its memory, its disk, its JIT.
    fn stats(&self) -> Result<String, String> {
        kernels::ask_and_wait(&in_the_app(), "stats", vec![self.id.to_string()], AT_MOST)
    }

    /// Delete its disk, and wait until the page keeps none by its name.
    fn delete_disk(&self) -> Result<(), String> {
        kernels::ask_and_wait(&in_the_app(), "forget", vec![self.id.to_string(), self.disk.clone()], AT_MOST)?;
        let kept = kernels::disks(&in_the_app(), AT_MOST)?;
        match kept.contains(&format!("\"{}\"", self.disk)) {
            true => Err(format!("the disk {} was deleted, and the page still keeps it: {kept}", self.disk)),
            false => Ok(()),
        }
    }
}

/// What the relay counted for a machine, as lines.
fn counted(id: &str) -> String {
    let Some(counts) = relay::the().counts(id) else { return "    nothing reached, nothing refused".to_string() };
    let reached = counts.reached.iter().map(|(name, reached)| format!("    reached {name}: {} connections, {:.1} MB fetched, {:.2} MB sent", reached.connections, reached.down as f64 / 1e6, reached.up as f64 / 1e6));
    let refused = counts.refused.iter().map(|(name, times)| format!("    refused {name}: {times} times"));
    reached.chain(refused).collect::<Vec<_>>().join("\n")
}

/// The proof: fetch, stop, start, still there.
fn proof() -> Result<(), String> {
    println!("dry --check-installs: a Linux machine that installs software, with no window (process {})", std::process::id());
    in_the_app().ready()?;
    swept()?;
    let machine = Machine { id: "installs-1", disk: format!("dry-check-installs-{}", std::process::id()), hosts: Hosts::read(SHIPPED) };
    let done = steps(&machine);
    if done.is_err() {
        // Whatever went wrong, its disk is not left on this Mac.
        let _ = machine.stop();
        let _ = machine.delete_disk();
    }
    done
}

/// Delete the disks an earlier check left when it was cut off: those of
/// this check, and of `dry --check-kernel`'s three sessions.
fn swept() -> Result<(), String> {
    let kept: Vec<Value> = serde_json::from_str(&kernels::disks(&in_the_app(), AT_MOST)?).unwrap_or_default();
    for disk in kept.iter().filter_map(|one| one["disk"].as_str()) {
        if ["dry-check-installs-", "dry-t-1-", "dry-t-2-", "dry-t-3-"].iter().any(|ours| disk.starts_with(ours)) {
            kernels::ask_and_wait(&in_the_app(), "forget", vec![String::new(), disk.to_string()], AT_MOST)?;
            println!("(a disk an earlier check left, {disk}, is deleted)");
        }
    }
    Ok(())
}

/// The proof's steps, on the machine `machine`.
fn steps(machine: &Machine) -> Result<(), String> {

    // With its network on, and a disk.
    machine.equip(true)?;
    let began = Instant::now();
    machine.must("uname -srm; df -h / | tail -1")?;
    println!("its machine is up, on a new disk, {:.2} s after it was asked for", began.elapsed().as_secs_f32());
    machine.must("sudo apk add python3 2>&1 | tail -3")?;
    let said = machine.must("python3 -c 'print(6*7)'")?;
    expect(said.starts_with("42\n"), || format!("python3 said {said:?}, not 42"))?;

    // What it may not reach: a host off the list, this Mac, an address.
    // (wget's exit code says each failed; the relay's counts say each was refused.)
    let said = machine.must("for at in http://example.com/ http://10.0.2.2/ http://127.0.0.1:80/ http://192.168.1.1/ https://1.1.1.1/ http://dl-cdn.alpinelinux.org:8080/; do wget -q -T 5 -O /dev/null $at 2>/dev/null; echo \"$at exit $?\"; done")?;
    expect(!said.contains(" exit 0"), || format!("something off the list was reached: {said}"))?;
    println!("what the relay counted:\n{}", counted(machine.id));
    let counts = relay::the().counts(machine.id).unwrap_or_default();
    expect(counts.reached.keys().map(String::as_str).collect::<Vec<_>>() == ["dl-cdn.alpinelinux.org"], || format!("it reached {:?}, not only Alpine's mirror", counts.reached.keys()))?;
    for refused in ["example.com", "192.168.1.1", "1.1.1.1", "dl-cdn.alpinelinux.org:8080"] {
        expect(counts.refused.contains_key(refused), || format!("{refused} was not counted as refused: {:?}", counts.refused))?;
    }
    // A model's tool call cannot switch a network on: the machine's tools are two, and this is neither.
    let came = super::run(machine.id, "{}", "allow_machine_network", &json!({ "id": machine.id, "answer": "yes" }).to_string(), AT_MOST)?;
    println!("a model calls allow_machine_network in its machine: {came}");
    expect(came.contains("This host has no tool named allow_machine_network") && came.contains(r#""failed":true"#), || format!("the machine's tools answered {came}"))?;
    println!("stats: {}", machine.stats()?);

    // Stopped, and started again with no network at all, on the same disk.
    println!("stopped, in {:.2} s", machine.stop()?.as_secs_f32());
    machine.equip(false)?;
    let began = Instant::now();
    let said = machine.must("python3 -c 'print(6*7)'; ls /sys/class/net")?;
    println!("started again on its disk, and python3 answered, {:.2} s after it was asked for", began.elapsed().as_secs_f32());
    expect(said.starts_with("42\n"), || format!("after a stop and a start, python3 said {said:?}, not 42"))?;
    expect(!said.contains("eth0"), || format!("with its network off it still has a network card: {said}"))?;
    // With its network off it asks the app for nothing: what the relay counted is as it was.
    let said = machine.must("wget -q -T 5 -O /dev/null https://dl-cdn.alpinelinux.org/alpine/v3.24/main/aarch64/APKINDEX.tar.gz 2>&1; echo \"wget ended with $?\"")?;
    expect(!said.contains("wget ended with 0"), || format!("with its network off it fetched from Alpine's mirror: {said}"))?;
    expect(relay::the().counts(machine.id).unwrap_or_default() == counts, || "with its network off, the relay was asked for something".to_string())?;
    println!("with its network off it reached nothing, and the app was asked for nothing");
    println!("stats: {}", machine.stats()?);

    machine.stop()?;
    machine.delete_disk()?;
    println!("its disk is deleted");
    println!("DONE: every step did what it should");
    Ok(())
}

/// Each line of `file`, run as one command in a machine whose network is on.
fn by_hand(file: &str, fresh: bool, delete: bool, hosts: Option<&str>) -> Result<(), String> {
    let script = std::fs::read_to_string(file).map_err(|problem| format!("{file}: {problem}"))?;
    let hosts = match hosts {
        Some(list) => Hosts::read(&std::fs::read_to_string(list).map_err(|problem| format!("{list}: {problem}"))?),
        None => Hosts::read(SHIPPED),
    };
    in_the_app().ready()?;
    let machine = Machine { id: "installs-by-hand", disk: "dry-installs-by-hand".to_string(), hosts };
    if fresh {
        machine.delete_disk()?;
        println!("its disk was deleted first: a fresh machine");
    }
    machine.equip(true)?;
    for line in script.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if let Some(said) = line.strip_prefix('#') {
            println!("#{said}");
            continue;
        }
        match machine.run(line) {
            Ok((wrote, _, took)) => println!("$ {line}    ({:.1} s)\n{}", took.as_secs_f32(), indented(&wrote)),
            Err(problem) => println!("$ {line}\n    NO ANSWER: {problem}"),
        }
    }
    println!("stats: {}", machine.stats().unwrap_or_else(|problem| problem));
    println!("what the relay counted:\n{}", counted(machine.id));
    println!("stopped, in {:.2} s", machine.stop()?.as_secs_f32());
    if delete {
        machine.delete_disk()?;
        println!("its disk is deleted");
    }
    println!("DONE: every line was run");
    Ok(())
}

/// A wrong step, when `right` is false.
fn expect(right: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    match right {
        true => Ok(()),
        false => Err(what()),
    }
}

/// What a command wrote, set in from the edge so it reads as a quote.
fn indented(text: &str) -> String {
    text.lines().map(|line| format!("    | {line}")).collect::<Vec<_>>().join("\n")
}
