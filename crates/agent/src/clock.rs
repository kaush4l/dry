//! The time on this computer, for an engine's clock artifact.
//!
//! ```text
//!   the system's clock ──► seconds since 1970 ─┐
//!   `date +%z` (once)  ──► +0530 ──► 19800 ────┴─► Clock ──► 2026-12-17 Thursday 14:05 UTC+05:30
//! ```
//!
//! The core has no clock (`dry_core::engine::Clock` says why), so a host
//! gives it one. The seconds come from the standard library. How far this
//! computer's clock is from UTC does not: the standard library does not
//! know the time zone, so the `date` program is asked, once, the first
//! time a clock is read. When that fails, the clock is on UTC, and says
//! so: the text a model reads always names its zone.
//!
//! The distance is kept for as long as the program runs. If the zone
//! changes meanwhile (a summer-time change), the time shown is still true:
//! it is the time in the zone it names.

use dry_core::engine::Clock;
use std::process::Command;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

/// The time now, on this computer's own clock.
pub fn now() -> Clock {
    // (A system clock set before 1970 reads as 1970: `map_or(0, ..)`.)
    let unix = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs() as i64);
    Clock { unix, offset: offset() }
}

/// How far this computer's clock is east of UTC, in seconds. Asked once.
// (`OnceLock`: a value set the first time it is needed, then only read;
// safe from any thread.)
fn offset() -> i32 {
    static OFFSET: OnceLock<i32> = OnceLock::new();
    *OFFSET.get_or_init(|| {
        let said = Command::new("date").arg("+%z").output();
        said.ok().and_then(|output| offset_of(&String::from_utf8_lossy(&output.stdout))).unwrap_or(0)
    })
}

/// The seconds east of UTC that `date +%z` wrote: `+0530` is 19800,
/// `-0500` is -18000. `None` for anything else.
fn offset_of(written: &str) -> Option<i32> {
    let written = written.trim();
    let sign = match written.chars().next()? {
        '+' => 1,
        '-' => -1,
        _ => return None,
    };
    let digits = &written[1..];
    if digits.len() != 4 || !digits.chars().all(|digit| digit.is_ascii_digit()) {
        return None;
    }
    let (hours, minutes): (i32, i32) = (digits[..2].parse().ok()?, digits[2..].parse().ok()?);
    Some(sign * (hours * 3600 + minutes * 60))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_distance_from_utc_is_read_from_what_date_writes() {
        assert_eq!(offset_of("+0530\n"), Some(19_800));
        assert_eq!(offset_of("-0500"), Some(-18_000));
        assert_eq!(offset_of("+0000"), Some(0));
        for odd in ["", "0530", "+05:30", "+530", "UTC", "+05300"] {
            assert_eq!(offset_of(odd), None, "{odd}");
        }
    }

    #[test]
    fn the_time_now_is_after_this_was_written_and_names_a_zone() {
        let now = now();
        // 2026-12-17 00:00 UTC.
        assert!(now.unix > 1_797_465_600, "{now:?}");
        // No zone is further than 14 hours from UTC.
        assert!(now.offset.abs() <= 14 * 3600, "{now:?}");
        assert!(now.to_string().contains(" UTC"), "{now}");
    }
}
