//! Names: what the home network calls this machine. A Mac answers to
//! `<its local host name>.local` on its network (Bonjour), whatever
//! address the router gave it today, so a link that names it that way
//! still works after the address changed.
//!
//! ```text
//!   /usr/sbin/scutil --get LocalHostName ──► "Studio-Mac" ──► as_local ──► "Studio-Mac.local"
//!                                            nothing, or odd letters   ──► None: the link names the address
//! ```
//!
//! Only a Mac is asked: the command is the system's own way to read the
//! name (System Settings, General, Sharing, "Local hostname"). Elsewhere
//! the person names it in `DRY_NAME`; without that there is no name, and
//! the address is used, as it always was.

/// The longest a name between two dots may be.
const MOST_LABEL: usize = 63;

/// This machine's name on the home network, `Studio-Mac.local`, when it
/// has one. Asked of the system each time: the person can change it.
#[cfg(target_os = "macos")]
pub fn local_name() -> Option<String> {
    // (The whole path: the program run is the system's, not whichever
    // `scutil` is first on the path.)
    let asked = std::process::Command::new("/usr/sbin/scutil").args(["--get", "LocalHostName"]).stdin(std::process::Stdio::null()).output().ok()?;
    if !asked.status.success() {
        return None;
    }
    as_local(&String::from_utf8_lossy(&asked.stdout))
}

/// On other systems the name is the one the person gives it, in the
/// environment variable `DRY_NAME`: `den.local`, or its whole name on
/// their own private network (`den.example.net`).
#[cfg(not(target_os = "macos"))]
pub fn local_name() -> Option<String> {
    as_whole(&std::env::var("DRY_NAME").ok()?)
}

/// The name under which something in front of this server passes requests on
/// to it from port 443, with a certificate that browsers know: `DRY_FRONT`,
/// as `den.example.ts.net` for `tailscale serve`. A phone puts a page on
/// its home screen, and takes notices for it, only from such an address.
pub fn in_front() -> Option<String> {
    as_whole(&std::env::var("DRY_FRONT").ok()?)
}

/// A name of several labels, each held to the rule of `as_local`.
fn as_whole(said: &str) -> Option<String> {
    let name = said.trim();
    let fits = name.contains('.') && name.len() <= 253 && name.parse::<std::net::IpAddr>().is_err() && name.split('.').all(|label| as_local(label).is_some());
    fits.then(|| name.to_string())
}

/// What the system said, as the name a link carries: `Studio-Mac` is
/// `Studio-Mac.local`. `None` unless it is one word of `a-z`, `A-Z`, `0-9`
/// and `-`, as a host's name is: anything else would change where a link leads.
pub fn as_local(said: &str) -> Option<String> {
    let name = said.trim();
    let fits = |letter: char| letter.is_ascii_alphanumeric() || letter == '-';
    if name.is_empty() || name.len() > MOST_LABEL || !name.chars().all(fits) || name.starts_with('-') || name.ends_with('-') {
        return None;
    }
    Some(format!("{name}.local"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_the_person_gives_is_a_whole_host_name_and_nothing_else() {
        assert_eq!(as_whole(" den.example.net\n"), Some("den.example.net".to_string()));
        for odd in ["", "den", "den..net", "den.net/x", "den.net:80", "203.0.113.2", ".net"] {
            assert_eq!(as_whole(odd), None, "{odd}");
        }
    }

    #[test]
    fn the_systems_name_becomes_a_local_name() {
        assert_eq!(as_local("Studio-Mac\n"), Some("Studio-Mac.local".to_string()));
        assert_eq!(as_local("  annas-macbook-pro  "), Some("annas-macbook-pro.local".to_string()));
    }

    #[test]
    fn nothing_or_what_is_no_host_name_gives_none() {
        for odd in ["", "\n", "two words", "a.b", "name:8443", "evil.example/#", "a@b", "-dash", "dash-", &"x".repeat(MOST_LABEL + 1), "näme"] {
            assert_eq!(as_local(odd), None, "{odd:?}");
        }
    }

    #[test]
    fn a_name_made_is_one_an_invite_may_carry() {
        let name = as_local("Studio-Mac").unwrap();
        assert_eq!(dry_core::remote::address_checked(&name), Ok(name.as_str()));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_mac_that_has_a_name_says_it_ending_in_local() {
        // A Mac may have none set; when it has, it ends in `.local`.
        if let Some(name) = local_name() {
            assert!(name.ends_with(".local") && name.len() > ".local".len(), "{name}");
        }
    }
}
