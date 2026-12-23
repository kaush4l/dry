//! Where a Linux machine may reach, decided: the list of official hosts,
//! the ports, and which addresses are public. Plain values in and out, so
//! every rule is tried by itself; `relay.rs` asks here before it opens
//! anything, and opens nothing this file refused.
//!
//! ```text
//!   the guest asks for a name ──► named(list, "dl-cdn.alpinelinux.org") ──► Ok: it is on the list
//!                                 named(list, "example.com")            ──► NotOnTheList
//!                                 named(list, "192.168.1.1")            ──► AnAddress
//!   it connects, on a port     ──► port(443) Ok · port(22) ──► Port(22)
//!   the name is resolved       ──► checked([151.101.2.132, …])          ──► Ok: every one is public
//!                                 checked([151.101.2.132, 10.0.0.5])    ──► NotPublic(10.0.0.5)
//! ```
//!
//! The order matters. The name is checked first, so nothing is resolved
//! for a host that is not on the list. The addresses are checked after
//! resolving, and all of them: a name on the list that answers with one
//! private address among public ones is refused whole, since whoever
//! answered for it is not to be trusted with the rest. The relay then
//! connects to the addresses checked here, and never resolves again.
//!
//! | not public, so refused | which |
//! |---|---|
//! | this Mac | 127.0.0.0/8, ::1, 0.0.0.0/8, :: |
//! | the home network | 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16 |
//! | link-local | 169.254.0.0/16, fe80::/10 |
//! | unique-local | fc00::/7 |
//! | shared, reserved, for tests and papers, to many at once | 100.64.0.0/10, 192.0.0.0/24, 192.0.2.0/24, 198.18.0.0/15, 198.51.100.0/24, 203.0.113.0/24, 224.0.0.0/3 |
//! | IPv6 that is not plain global unicast | everything outside 2000::/3, and inside it 2001::/23 (Teredo and other protocols), 2001:db8::/32, 2002::/16 (6to4, which carries an IPv4 address) |
//!
//! An IPv4 address written inside an IPv6 one (`::ffff:10.0.0.5`) is
//! checked as the IPv4 address it is.

use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use crate::store::Store;

/// The list the app ships with.
pub const SHIPPED: &str = include_str!("hosts.md");

/// Where the person keeps a list of their own, in the app's state: it
/// takes the shipped one's place, whole.
pub const FILE: &str = "machines/hosts.md";

/// The only ports a machine may connect to: the web's two.
pub const PORTS: [u16; 2] = [80, 443];

/// The hosts a machine may fetch from, by their exact names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hosts(BTreeSet<String>);

impl Hosts {
    /// The list a text names: every line `- a.host.name`, with or without
    /// words after a colon. Anything else is words for the reader. A line
    /// whose name is no host name (an address, a wildcard, a path) names
    /// nothing: it is left out, never widened.
    pub fn read(text: &str) -> Hosts {
        let host = |line: &str| {
            let named = line.trim().strip_prefix("- ")?;
            let named = named.split_once(':').map_or(named, |(named, _)| named);
            name(named)
        };
        Hosts(text.lines().filter_map(host).collect())
    }

    /// The list a machine started now may use: the person's own, when they
    /// keep one in `store`, else the shipped one.
    pub fn kept(store: &dyn Store) -> Hosts {
        let own = store.read_bytes(FILE).ok().flatten().map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
        Hosts::read(own.as_deref().unwrap_or(SHIPPED))
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.contains(name)
    }

    /// The names, in order: for a test to read.
    #[cfg(test)]
    pub fn names(&self) -> Vec<String> {
        self.0.iter().cloned().collect()
    }
}

/// Why a machine was not let through. Each is answered to the guest as a
/// name that does not exist or a connection that failed, and counted.
#[derive(Clone, Debug, PartialEq)]
pub enum Refused {
    /// Its network is switched off, or it has no machine here.
    NoNetwork,
    /// Numbers where a name belongs: no address is ever on the list.
    AnAddress,
    /// A name that is not on the list.
    NotOnTheList,
    /// A port other than the web's two.
    Port(u16),
    /// The name resolved to nothing.
    NotFound,
    /// The name resolved to an address that is not public.
    NotPublic(IpAddr),
}

impl Refused {
    /// Why, in words for the person.
    pub fn words(&self) -> String {
        match self {
            Refused::NoNetwork => "its network is switched off".to_string(),
            Refused::AnAddress => "an address given as numbers is never let through, only a name on your list".to_string(),
            Refused::NotOnTheList => "it is not on your list of hosts".to_string(),
            Refused::Port(port) => format!("port {port} is not let through, only 80 and 443"),
            Refused::NotFound => "no address was found for it".to_string(),
            Refused::NotPublic(address) => format!("it resolved to {address}, which is not a public address"),
        }
    }
}

/// A host name as the list keeps it: lower case, no dot at its end. `None`
/// for what is no host name: an address, a name with no dot, a wildcard,
/// anything with a letter a host name does not have.
pub fn name(text: &str) -> Option<String> {
    let name = text.trim().trim_end_matches('.').to_ascii_lowercase();
    let label = |label: &str| !label.is_empty() && label.len() <= 63 && !label.starts_with('-') && !label.ends_with('-') && label.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    let labels: Vec<&str> = name.split('.').collect();
    // (A last part of digits only is an address, or reads as one somewhere.)
    let numbers = labels.last().is_some_and(|last| last.bytes().all(|byte| byte.is_ascii_digit()));
    (name.len() <= 253 && labels.len() >= 2 && labels.iter().all(|one| label(one)) && !numbers).then_some(name)
}

/// The name a guest asked for, when it may be reached at all: a host name
/// on `hosts`. An address is refused as one, whatever it is.
pub fn named(hosts: &Hosts, asked: &str) -> Result<String, Refused> {
    let asked = asked.trim().trim_end_matches('.');
    if asked.parse::<IpAddr>().is_ok() || asked.trim_matches(|letter| letter == '[' || letter == ']').parse::<Ipv6Addr>().is_ok() {
        return Err(Refused::AnAddress);
    }
    name(asked).filter(|name| hosts.has(name)).ok_or(Refused::NotOnTheList)
}

/// Whether a machine may connect to this port.
pub fn port(port: u16) -> Result<(), Refused> {
    match PORTS.contains(&port) {
        true => Ok(()),
        false => Err(Refused::Port(port)),
    }
}

/// The addresses a name resolved to, when every one of them is public.
pub fn checked(found: Vec<IpAddr>) -> Result<Vec<IpAddr>, Refused> {
    if let Some(private) = found.iter().find(|address| !public(**address)) {
        return Err(Refused::NotPublic(*private));
    }
    match found.is_empty() {
        true => Err(Refused::NotFound),
        false => Ok(found),
    }
}

/// Whether an address is one of the public internet's: not this Mac, not
/// the home network, nothing link-local, unique-local, shared or reserved.
pub fn public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => public_v4(address),
        // (`to_ipv4_mapped`: the IPv4 address inside `::ffff:a.b.c.d`.)
        IpAddr::V6(address) => match address.to_ipv4_mapped() {
            Some(inside) => public_v4(inside),
            None => public_v6(address),
        },
    }
}

fn public_v4(address: Ipv4Addr) -> bool {
    let [a, b, c, _] = address.octets();
    let not_public = a == 0                                  // "this network"
        || a == 10                                           // private
        || (a == 100 && (64..=127).contains(&b))             // shared between a provider and its customers
        || a == 127                                          // this machine
        || (a == 169 && b == 254)                            // link-local
        || (a == 172 && (16..=31).contains(&b))              // private
        || (a == 192 && b == 0 && c == 0)                    // kept for protocols
        || (a == 192 && b == 0 && c == 2)                    // for papers
        || (a == 192 && b == 168)                            // private
        || (a == 198 && (18..=19).contains(&b))              // for measuring
        || (a == 198 && b == 51 && c == 100)                 // for papers
        || (a == 203 && b == 0 && c == 113)                  // for papers
        || a >= 224; // to many at once, reserved, and to everybody
    !not_public
}

fn public_v6(address: Ipv6Addr) -> bool {
    let [first, second, ..] = address.segments();
    let global = first & 0xe000 == 0x2000; // 2000::/3
    let protocols = first == 0x2001 && second < 0x0200; // 2001::/23: Teredo and others
    let papers = first == 0x2001 && second == 0x0db8;
    let six_to_four = first == 0x2002;
    global && !protocols && !papers && !six_to_four
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v4(text: &str) -> IpAddr {
        IpAddr::V4(text.parse().unwrap())
    }

    fn v6(text: &str) -> IpAddr {
        IpAddr::V6(text.parse().unwrap())
    }

    #[test]
    fn the_shipped_list_names_the_official_hosts_and_nothing_else() {
        let hosts = Hosts::read(SHIPPED);
        assert_eq!(
            hosts.names(),
            ["deb.debian.org", "dl-cdn.alpinelinux.org", "files.pythonhosted.org", "pypi.org", "registry.npmjs.org", "repo.maven.apache.org", "repo1.maven.org", "security.debian.org"]
        );
    }

    #[test]
    fn a_list_is_its_dash_lines_and_a_line_that_names_no_host_names_nothing() {
        let hosts = Hosts::read("# Mine\nwords example.org\n- Example.COM: mine\n-  mirror.example.net.\n- *.example.com\n- 10.0.0.1\n- localhost\n- http://x.example.com/\n- a b.example.com\n");
        assert_eq!(hosts.names(), ["example.com", "mirror.example.net"]);
        assert!(Hosts::read("").names().is_empty());
    }

    #[test]
    fn the_persons_own_list_takes_the_shipped_ones_place_whole() {
        let store = crate::store::Database::in_memory();
        assert_eq!(Hosts::kept(&store), Hosts::read(SHIPPED));
        store.write_bytes(FILE, b"- mirror.example.net\n").unwrap();
        assert_eq!(Hosts::kept(&store).names(), ["mirror.example.net"]);
        // An own list that names nothing lets nothing through.
        store.write_bytes(FILE, b"nothing here\n").unwrap();
        assert!(Hosts::kept(&store).names().is_empty());
    }

    #[test]
    fn a_name_on_the_list_is_let_through_by_its_exact_name_only() {
        let hosts = Hosts::read(SHIPPED);
        assert_eq!(named(&hosts, "dl-cdn.alpinelinux.org"), Ok("dl-cdn.alpinelinux.org".to_string()));
        assert_eq!(named(&hosts, "DL-CDN.alpinelinux.org."), Ok("dl-cdn.alpinelinux.org".to_string()));
        for other in ["example.com", "alpinelinux.org", "evil.dl-cdn.alpinelinux.org", "dl-cdn.alpinelinux.org.evil.example", "pypi.org@evil.example", "pypi.org/x", "localhost", ""] {
            assert_eq!(named(&hosts, other), Err(Refused::NotOnTheList), "{other}");
        }
    }

    #[test]
    fn an_address_given_as_numbers_is_refused_whatever_it_is() {
        let hosts = Hosts::read("- 1.1.1.1\n- example.com\n");
        for address in ["127.0.0.1", "192.168.1.1", "1.1.1.1", "151.101.2.132", "::1", "[::1]", "2606:4700::1111", "::ffff:10.0.0.1"] {
            assert_eq!(named(&hosts, address), Err(Refused::AnAddress), "{address}");
        }
        // Numbers that only look like a name are no name either.
        for odd in ["2130706433", "0x7f.1", "127.1", "1.2.3.4.5"] {
            assert!(named(&hosts, odd).is_err(), "{odd}");
        }
    }

    #[test]
    fn only_the_webs_two_ports_are_let_through() {
        assert_eq!((port(80), port(443)), (Ok(()), Ok(())));
        for other in [0, 22, 25, 53, 8080, 8443, 3000, 65535] {
            assert_eq!(port(other), Err(Refused::Port(other)));
        }
    }

    #[test]
    fn this_machine_is_not_public() {
        for address in [v4("127.0.0.1"), v4("127.255.255.254"), v4("0.0.0.0"), v4("0.1.2.3"), v6("::1"), v6("::")] {
            assert!(!public(address), "{address}");
        }
    }

    #[test]
    fn the_home_network_is_not_public() {
        for address in [v4("10.0.0.1"), v4("10.255.255.255"), v4("172.16.0.1"), v4("172.31.255.255"), v4("192.168.0.1"), v4("192.168.255.255")] {
            assert!(!public(address), "{address}");
        }
        // Just outside each range is public.
        for address in [v4("9.255.255.255"), v4("11.0.0.0"), v4("172.15.255.255"), v4("172.32.0.0"), v4("192.167.255.255"), v4("192.169.0.0")] {
            assert!(public(address), "{address}");
        }
    }

    #[test]
    fn link_local_is_not_public() {
        for address in [v4("169.254.0.1"), v4("169.254.169.254"), v6("fe80::1"), v6("febf::1")] {
            assert!(!public(address), "{address}");
        }
    }

    #[test]
    fn unique_local_is_not_public() {
        for address in [v6("fc00::1"), v6("fd12:3456:789a::1"), v6("fdff::1")] {
            assert!(!public(address), "{address}");
        }
    }

    #[test]
    fn shared_reserved_and_many_at_once_are_not_public() {
        for address in [
            v4("100.64.0.1"),
            v4("100.127.255.255"),
            v4("192.0.0.1"),
            v4("192.0.2.1"),
            v4("198.18.0.1"),
            v4("198.19.255.255"),
            v4("198.51.100.1"),
            v4("203.0.113.1"),
            v4("224.0.0.1"),
            v4("239.255.255.255"),
            v4("240.0.0.1"),
            v4("255.255.255.255"),
            v6("ff02::1"),
            v6("2001:db8::1"),
            v6("2001::1"),
            v6("2002:0a00:0001::1"),
            v6("64:ff9b::a00:1"),
            v6("100::1"),
            v6("4000::1"),
        ] {
            assert!(!public(address), "{address}");
        }
    }

    #[test]
    fn an_ipv4_address_inside_an_ipv6_one_is_checked_as_what_it_is() {
        assert!(!public(v6("::ffff:127.0.0.1")));
        assert!(!public(v6("::ffff:192.168.1.1")));
        assert!(public(v6("::ffff:151.101.2.132")));
    }

    #[test]
    fn the_internets_own_addresses_are_public() {
        for address in [v4("151.101.2.132"), v4("1.1.1.1"), v4("8.8.8.8"), v4("100.63.255.255"), v4("100.128.0.0"), v4("223.255.255.255"), v6("2606:4700::1111"), v6("2a04:4e42::644"), v6("2001:4860:4860::8888")] {
            assert!(public(address), "{address}");
        }
    }

    #[test]
    fn a_name_that_resolves_to_a_private_address_is_refused() {
        assert_eq!(checked(vec![v4("192.168.1.10")]), Err(Refused::NotPublic(v4("192.168.1.10"))));
        assert_eq!(checked(vec![v4("127.0.0.1")]), Err(Refused::NotPublic(v4("127.0.0.1"))));
        assert_eq!(checked(vec![v6("::1")]), Err(Refused::NotPublic(v6("::1"))));
    }

    #[test]
    fn a_name_with_one_private_address_among_public_ones_is_refused_whole() {
        let mixed = vec![v4("151.101.2.132"), v4("10.0.0.5"), v4("151.101.66.132")];
        assert_eq!(checked(mixed), Err(Refused::NotPublic(v4("10.0.0.5"))));
        let last = vec![v6("2a04:4e42::644"), v4("151.101.2.132"), v6("fe80::1")];
        assert_eq!(checked(last), Err(Refused::NotPublic(v6("fe80::1"))));
    }

    #[test]
    fn a_name_that_resolves_to_public_addresses_keeps_them_all_and_one_with_none_is_not_found() {
        let found = vec![v4("151.101.2.132"), v6("2a04:4e42::644")];
        assert_eq!(checked(found.clone()), Ok(found));
        assert_eq!(checked(Vec::new()), Err(Refused::NotFound));
    }

    #[test]
    fn every_refusal_says_why_in_words() {
        assert_eq!(Refused::NotOnTheList.words(), "it is not on your list of hosts");
        assert_eq!(Refused::Port(22).words(), "port 22 is not let through, only 80 and 443");
        assert_eq!(Refused::NotPublic(v4("10.0.0.5")).words(), "it resolved to 10.0.0.5, which is not a public address");
        assert!(Refused::AnAddress.words().contains("never let through"));
        assert!(Refused::NoNetwork.words().contains("switched off"));
        assert!(Refused::NotFound.words().contains("no address"));
    }
}
