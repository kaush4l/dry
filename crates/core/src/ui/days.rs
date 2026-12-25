//! A value the app counts itself, anew each day: how many days it is until a
//! day another value holds, or since it.
//!
//! ```text
//!   - watered: date, optional
//!   - every: number
//!   - water-in: days until watered + every      3, then 2, 1, 0, -1 when a day late
//! ```
//!
//! It is read like any value: shown (`{water-in}`), sorted by (`- order:
//! water-in`), picked out and counted. It is never asked for and never kept.

use super::outline::is_name;

/// What is counted, by the names of the values it is counted from.
#[derive(Clone, Debug, PartialEq)]
pub struct Days {
    /// Days gone by since that day; else the days left until it.
    is_since: bool,
    pub date: String,
    /// How many days after the date it is: the number under this name.
    pub plus: Option<String>,
}

impl Days {
    /// `days until due`, `days since watered`, `days until watered + every`.
    pub fn read(written: &str) -> Option<Days> {
        let rest = written.strip_prefix("days ")?;
        let (is_since, rest) = rest.strip_prefix("since ").map(|rest| (true, rest)).or_else(|| rest.strip_prefix("until ").map(|rest| (false, rest)))?;
        let (date, plus) = rest.split_once('+').map_or((rest, None), |(date, plus)| (date, Some(plus.trim().to_string())));
        let date = date.trim().to_string();
        (is_name(&date) && plus.as_deref().is_none_or(is_name)).then_some(Days { is_since, date, plus })
    }

    pub fn written(&self) -> String {
        let plus = self.plus.as_ref().map(|plus| format!(" + {plus}")).unwrap_or_default();
        format!("days {} {}{plus}", if self.is_since { "since" } else { "until" }, self.date)
    }

    /// How many it is on the day `today` for a record that `says` these values; none while one it is counted
    /// from is blank.
    pub fn count(&self, says: impl Fn(&str) -> String, today: &str) -> Option<i64> {
        let plus = match &self.plus {
            Some(name) => says(name).trim().parse::<f64>().ok().filter(|number| number.is_finite())?.round() as i64,
            None => 0,
        };
        let left = number(says(&self.date).trim())?.checked_add(plus)?.checked_sub(number(today)?)?;
        Some(if self.is_since { -left } else { left })
    }
}

/// A day, `2026-05-01`, as a number one higher each day. None when there is no such day.
fn number(day: &str) -> Option<i64> {
    let (year, month, day) = super::check::day(day)?;
    // March first, so that the day a leap year adds is the last of its year.
    let (year, month) = if month < 3 { (i64::from(year) - 1, i64::from(month) + 9) } else { (i64::from(year), i64::from(month) - 3) };
    Some(year * 365 + year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400) + (month * 153 + 2) / 5 + i64::from(day))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_counts_the_days_over_months_and_leap_years() {
        let of = |written: &str, today: &str| {
            let values = [("watered", "2024-02-27"), ("every", "3"), ("blank", "")];
            let says = |name: &str| values.iter().find(|(known, _)| *known == name).map_or("", |(_, words)| words).to_string();
            Days::read(written).unwrap().count(says, today)
        };
        assert_eq!(of("days since watered", "2024-03-01"), Some(3), "2024 has a 29 February");
        assert_eq!(of("days since watered", "2025-02-27"), Some(366));
        assert_eq!(of("days until watered", "2024-01-01"), Some(57));
        assert_eq!(of("days until watered + every", "2024-02-28"), Some(2));
        assert_eq!(of("days until watered + every", "2024-03-01"), Some(0));
        assert_eq!(of("days until watered + every", "2024-03-03"), Some(-2), "two days late");
        assert_eq!((of("days until blank", "2024-03-03"), of("days until watered + blank", "2024-03-03")), (None, None));
    }

    #[test]
    fn it_is_written_as_it_is_read_and_nothing_else_is_one() {
        for written in ["days until due", "days since watered", "days until watered + every"] {
            assert_eq!(Days::read(written).unwrap().written(), written);
        }
        for no in ["days", "days until", "days after due", "days until due +", "days until due + 7", "days until a b"] {
            assert_eq!(Days::read(no), None, "{no}");
        }
    }
}
