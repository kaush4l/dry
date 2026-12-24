//! A parameter: one thing a person can set of a source, described as data. A model's file writes it
//! (`## parameter`), a page makes a control from it, and a tool checks what is given with it, so a new
//! one needs no code of its own.
//!
//! ```markdown
//! ## parameter
//! - key: speed
//! - role: speak
//! - name: Speed
//! - about: 1 is the voice's own
//! - kind: number
//! - least: 0.5
//! - most: 2
//! - step: 0.25
//! - default: 1
//! - unit: times
//! ```
//!
//! (The build reads the shipped files with this file too, so it names nothing else of the core.)

use super::file::Role;

/// What a value may be, and so which control sets it.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// From `least` to `most`, `step` at a press.
    Number { least: f32, most: f32, step: f32 },
    OneOf(Vec<String>),
    /// "on" or "off".
    Switch,
    /// One of the voices the source has at the time.
    Voice,
    Words,
}

/// Where a parameter means something: a page's browser and a computer do not have the same ones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Only {
    Page,
    Device,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Parameter {
    pub key: String,
    /// Which of the source's roles it is for, when it has several.
    pub role: Option<Role>,
    pub name: String,
    pub about: String,
    pub kind: Kind,
    /// What it is until a person sets it; empty: the source's own.
    pub default: String,
    pub unit: String,
    pub only: Option<Only>,
    /// Few people need it (`behind: more`): a page shows it after a press.
    pub is_behind: bool,
}

/// A number as a person writes it: `1,5`, `0.3`, or `64K` and `1M` as computers count.
fn number(given: &str) -> Option<f32> {
    let (digits, times) = match given.strip_suffix(['K', 'k']) {
        Some(digits) => (digits, 1_024.),
        None => given.strip_suffix('M').map_or((given, 1.), |digits| (digits, 1_048_576.)),
    };
    digits.trim().replace(',', ".").parse::<f32>().ok().map(|number| number * times)
}

/// The most words may hold.
const LONGEST: usize = 200;

impl Parameter {
    /// The value to keep for what was given, or why it is none. `voices` are those there are now; with
    /// none known, any name is taken.
    pub fn check(&self, given: &str, voices: &[String]) -> Result<String, String> {
        let given = given.trim();
        // Nothing, or the default: what a person takes back.
        if given.is_empty() || given == self.default {
            return Ok(self.default.clone());
        }
        let refused = |what: String| Err(format!("{given}: {} is {what}", self.name.to_lowercase()));
        match &self.kind {
            Kind::Number { least, most, .. } => match number(given) {
                Some(number) if (*least..=*most).contains(&number) => Ok(number.to_string()),
                _ => refused(format!("a number from {least} to {most}")),
            },
            Kind::OneOf(all) => match all.iter().find(|one| one.eq_ignore_ascii_case(given)) {
                Some(one) => Ok(one.clone()),
                None => refused(format!("one of {}", all.join(", "))),
            },
            Kind::Switch => match given.to_lowercase().as_str() {
                "on" | "yes" => Ok("on".into()),
                "off" | "no" => Ok("off".into()),
                _ => refused("on or off".into()),
            },
            Kind::Voice => match voices.iter().find(|one| one.eq_ignore_ascii_case(given)) {
                Some(one) => Ok(one.clone()),
                None if voices.is_empty() => Ok(given.to_string()),
                None => refused(format!("one of {}", voices.join(", "))),
            },
            Kind::Words if given.len() <= LONGEST && !given.contains('\n') => Ok(given.to_string()),
            Kind::Words => refused(format!("one line of at most {LONGEST} letters")),
        }
    }

    /// The number one press up (1) or down (-1) from `now`, held inside its bounds.
    pub fn stepped(&self, now: &str, steps: f32) -> Option<String> {
        let Kind::Number { least, most, step } = &self.kind else { return None };
        let now = now.parse().ok().or_else(|| self.default.parse().ok()).unwrap_or(*least);
        // (Rounded to the thousandth: a sum of steps of 0.1 is not quite one.)
        let next = ((now + steps * step) * 1_000.).round() / 1_000.;
        Some(next.clamp(*least, *most).to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(kind: Kind) -> Parameter {
        Parameter { key: "k".into(), role: None, name: "Speed".into(), about: String::new(), kind, default: "1".into(), unit: String::new(), only: None, is_behind: false }
    }

    #[test]
    fn a_value_is_taken_as_its_kind_says_or_refused_with_what_it_may_be() {
        let number = of(Kind::Number { least: 0.5, most: 2., step: 0.25 });
        assert_eq!(number.check("1,5", &[]).unwrap(), "1.5");
        assert_eq!(of(Kind::Number { least: 1024., most: 4194304., step: 1024. }).check("128K", &[]).unwrap(), "131072");
        assert_eq!(number.check(" ", &[]).unwrap(), "1", "nothing given: the default");
        assert_eq!(number.check("9", &[]).unwrap_err(), "9: speed is a number from 0.5 to 2");
        assert_eq!(of(Kind::OneOf(vec!["low".into(), "high".into()])).check("HIGH", &[]).unwrap(), "high");
        assert_eq!(of(Kind::Switch).check("yes", &[]).unwrap(), "on");
        assert!(of(Kind::Switch).check("maybe", &[]).is_err());
        let voices = ["Heart".to_string()];
        assert_eq!(of(Kind::Voice).check("heart", &voices).unwrap(), "Heart");
        assert!(of(Kind::Voice).check("Nobody", &voices).is_err());
        assert_eq!(of(Kind::Voice).check("Nobody", &[]).unwrap(), "Nobody", "no voices are known yet");
        assert!(of(Kind::Words).check("two\nlines", &[]).is_err());
    }

    #[test]
    fn a_press_moves_a_number_by_its_step_and_never_past_its_bounds() {
        let number = of(Kind::Number { least: 0.5, most: 2., step: 0.1 });
        assert_eq!(number.stepped("1.1", 1.).unwrap(), "1.2");
        assert_eq!(number.stepped("1.95", 1.).unwrap(), "2");
        assert_eq!(number.stepped("", -1.).unwrap(), "0.9");
        assert_eq!(of(Kind::Switch).stepped("on", 1.), None);
    }
}
