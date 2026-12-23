//! A server to try by hand, with one fixed instance and no app around it.
//!
//! ```text
//!   cargo run -p dry-server --example serve -- 8443              all addresses (the home network)
//!   cargo run -p dry-server --example serve -- 8443 127.0.0.1    this Mac alone
//! ```
//!
//! It prints the address, the pin (in the form `curl --pinnedpubkey`
//! takes) and a pairing code. Then it reads lines:
//!
//! | line        | does                                   |
//! |-------------|----------------------------------------|
//! | `pair`      | opens a new code, and prints it        |
//! | `devices`   | prints the paired devices              |
//! | `forget d1` | removes a device: its stream gets `bye` |
//! | `quit`      | stops the server                       |
//!
//! The one instance, `i1`, asks whether `shell` may run `ls`, as the call
//! `call-1`. Its run never moves: an action only grows its version, and a
//! yes or no to `call-1` also clears the question, so a second answer is
//! refused as stale.

use dry_core::instances::fixture::{Still, asking};
use dry_server::{Devices, Fixed, Identity, MemoryDevices, Setup, lan_address, start};
use std::io::BufRead;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    if let Err(problem) = serve() {
        eprintln!("{problem}");
        std::process::exit(1);
    }
}

fn serve() -> Result<(), String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let port = match arguments.first() {
        Some(port) => port.parse::<u16>().map_err(|_| format!("{port} is not a port. Give one such as 8443."))?,
        None => 8443,
    };
    let listen = match arguments.get(1) {
        Some(address) => address.parse::<IpAddr>().map_err(|_| format!("{address} is not an address. Give one such as 127.0.0.1."))?,
        None => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
    };
    let lan: Vec<IpAddr> = lan_address().into_iter().map(IpAddr::V4).collect();
    let identity = Identity::make(&lan)?;
    let devices = Arc::new(MemoryDevices::new());
    let instances = Arc::new(Still::new(vec![asking()]));
    let setup = Setup { listen, port, name: "Studio Mac".to_string(), identity, local: None, web: None };
    let running = start(setup, instances, devices.clone(), Arc::new(Fixed { may_start: false }))?;
    println!("listening https://{}:{}", running.address, running.port);
    println!("pin {}", running.pin.to_curl());
    let invite = running.open_code(now())?;
    println!("code {}", invite.code);
    println!("link {}", invite.link());
    println!("check {}", running.pin.short());
    println!("type: pair, devices, forget <id>, quit");
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            ["pair"] => println!("code {}", running.open_code(now())?.code),
            ["devices"] => {
                for device in devices.list() {
                    println!("{} {} paired {} seen {}", device.id, device.name, device.paired, device.seen);
                }
            }
            ["forget", id] => match devices.forget(id) {
                Ok(()) => println!("forgot {id}"),
                Err(problem) => println!("{problem}"),
            },
            ["quit"] => break,
            [] => {}
            _ => println!("type: pair, devices, forget <id>, quit"),
        }
    }
    running.stop();
    println!("stopped");
    Ok(())
}

/// The time now, in seconds since 1970.
fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|since| since.as_secs()).unwrap_or(0)
}
