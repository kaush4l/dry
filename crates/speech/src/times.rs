//! Times of day as words: "5:30" to "five thirty" is left to what reads numbers, which drops the colon and
//! what is after it; so the two numbers are parted here, and "5:05" keeps its "oh".

/// The words with each time of day written so that both its numbers are read.
pub fn written_out(words: &str, is_spanish: bool) -> String {
    let mut out = String::with_capacity(words.len());
    let mut rest = words;
    while let Some(colon) = rest.find(':') {
        let (before, after) = (&rest[..colon], &rest[colon + 1..]);
        let hour = before.len() - before.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        let minutes = after.len() - after.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let is_time = (1..=2).contains(&hour) && minutes == 2 && !after[2..].starts_with(':') && !(hour == before.len() && out.ends_with(':'));
        let number = |digits: &str| digits.parse::<u32>().ok();
        match is_time.then(|| (number(&before[before.len() - hour..]), number(&after[..2]))) {
            Some((Some(h), Some(m))) if h < 25 && m < 60 => {
                out.push_str(&before[..before.len() - hour]);
                out.push_str(&said(h, m, is_spanish));
                rest = &after[2..];
            }
            _ => {
                out.push_str(&rest[..=colon]);
                rest = after;
            }
        }
    }
    out + rest
}

fn said(hour: u32, minutes: u32, is_spanish: bool) -> String {
    match (minutes, is_spanish) {
        (0, true) => format!("{hour} en punto"),
        (0, false) => format!("{hour} o'clock"),
        (minutes, true) => format!("{hour} y {minutes}"),
        (minutes @ 1..=9, false) => format!("{hour} oh {minutes}"),
        (minutes, false) => format!("{hour} {minutes}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_of_day_keeps_both_its_numbers() {
        assert_eq!(written_out("Meet me at 5:30, or 17:05.", false), "Meet me at 5 30, or 17 oh 5.");
        assert_eq!(written_out("Son las 9:15 y luego las 10:00.", true), "Son las 9 y 15 y luego las 10 en punto.");
    }

    #[test]
    fn what_is_no_time_stays_as_it_is() {
        for words in ["Note: 5 of them.", "A ratio of 16:9.", "At 1:02:03.", "99:99", ":", "ñ:30"] {
            assert_eq!(written_out(words, false), words);
        }
    }
}
