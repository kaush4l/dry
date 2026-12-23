//! A clock: the moment a host says it is, and how the model reads it.
//!
//! ```text
//!   Clock { unix: 1_795_356_330, offset: 19_800 } ──► 2026-11-22 Sunday 19:35 UTC+05:30
//! ```
//!
//! The core has no clock and no list of time zones, so a host gives both
//! numbers: the seconds since 1970, and how far its wall clock is from UTC.
//! The text always names the zone, so a UTC clock is never taken for the
//! person's own time.

use serde::{Deserialize, Serialize};

/// A moment on a wall clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clock {
    /// Seconds since 1970-01-01 00:00 UTC.
    pub unix: i64,
    /// How far the wall clock is east of UTC, in seconds: `-18000` is
    /// UTC-05:00. A host that does not know is on UTC: 0.
    pub offset: i32,
}

/// The days of the week, from the one 1970-01-01 was.
const WEEKDAYS: [&str; 7] = ["Thursday", "Friday", "Saturday", "Sunday", "Monday", "Tuesday", "Wednesday"];

/// The seconds in a day.
const DAY: i64 = 86_400;

impl Clock {
    /// The seconds since 1970 as this wall clock counts them.
    fn local(self) -> i64 {
        self.unix + i64::from(self.offset)
    }

    /// Days since 1970-01-01 on this clock.
    // (`div_euclid`: division that rounds down for a moment before 1970
    // too, where plain `/` would round toward zero.)
    fn day(self) -> i64 {
        self.local().div_euclid(DAY)
    }

    /// Minutes since midnight on this clock.
    fn minute(self) -> i64 {
        self.local().rem_euclid(DAY) / 60
    }
}

/// The year, month and day of a day counted from 1970-01-01. (Howard
/// Hinnant's `civil_from_days`: it counts in 400-year eras from a March 1,
/// so a leap day is the last day of its year and needs no special case.)
fn date_of(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted - era * 146_097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 { month_from_march + 3 } else { month_from_march - 9 };
    (year_of_era + era * 400 + i64::from(month <= 2), month, day)
}

// (`Display`: what `to_string()` and `{}` in `format!` write.)
impl std::fmt::Display for Clock {
    /// `2026-11-22 Sunday 14:05 UTC`, or with its zone: `UTC+05:30`.
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (year, month, day) = date_of(self.day());
        let minute = self.minute();
        let weekday = WEEKDAYS[self.day().rem_euclid(7) as usize];
        write!(out, "{year:04}-{month:02}-{day:02} {weekday} {:02}:{:02} UTC", minute / 60, minute % 60)?;
        if self.offset != 0 {
            let (sign, away) = (if self.offset < 0 { '-' } else { '+' }, self.offset.abs());
            write!(out, "{sign}{:02}:{:02}", away / 3600, away % 3600 / 60)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-11-22 14:05:30 UTC, a Sunday.
    const SUNDAY: i64 = 1_795_356_330;

    #[test]
    fn a_clock_reads_as_a_date_a_weekday_a_time_and_its_zone() {
        assert_eq!(Clock { unix: SUNDAY, offset: 0 }.to_string(), "2026-11-22 Sunday 14:05 UTC");
        assert_eq!(Clock { unix: SUNDAY, offset: -5 * 3600 }.to_string(), "2026-11-22 Sunday 09:05 UTC-05:00");
        assert_eq!(Clock { unix: SUNDAY, offset: 5 * 3600 + 1800 }.to_string(), "2026-11-22 Sunday 19:35 UTC+05:30");
        // A zone far enough east is already in the next day.
        assert_eq!(Clock { unix: SUNDAY, offset: 11 * 3600 }.to_string(), "2026-11-23 Monday 01:05 UTC+11:00");
    }

    #[test]
    fn dates_are_right_at_the_start_before_it_and_on_a_leap_day() {
        assert_eq!(Clock { unix: 0, offset: 0 }.to_string(), "1970-01-01 Thursday 00:00 UTC");
        assert_eq!(Clock { unix: -60, offset: 0 }.to_string(), "1969-12-31 Wednesday 23:59 UTC");
        // 2028-02-29 12:00 UTC.
        assert_eq!(Clock { unix: 1_835_438_400, offset: 0 }.to_string(), "2028-02-29 Tuesday 12:00 UTC");
        assert_eq!(Clock { unix: 1_835_438_400 + DAY, offset: 0 }.to_string(), "2028-03-01 Wednesday 12:00 UTC");
    }
}
