//! Low power: the person's own setting, on top of what the system says. In
//! low power what moves by itself is drawn less often, or rests; what the
//! person does is answered as ever.

use crate::ui::{Word, word};

/// When the app saves power.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LowPower {
    #[default]
    System,
    On,
    Off,
}

impl LowPower {
    /// Each with its name, and what it means.
    pub const ALL: [(&str, LowPower, Word); 3] = [
        ("system", LowPower::System, word::PICKS_POWER_SYSTEM),
        ("on", LowPower::On, word::PICKS_POWER_ON),
        ("off", LowPower::Off, word::PICKS_POWER_OFF),
    ];

    /// The one of this name, or what there is.
    pub fn named(name: &str) -> Result<LowPower, String> {
        let found = LowPower::ALL.iter().find(|(word, ..)| *word == name).map(|(_, one, _)| *one);
        found.ok_or_else(|| format!("{name}: not a way to save power ({})", LowPower::ALL.map(|(word, ..)| word).join(", ")))
    }

    pub fn name(self) -> &'static str {
        LowPower::ALL.iter().find(|(_, one, _)| *one == self).map_or("system", |(word, ..)| word)
    }

    /// Whether to save now; `system`: the system does.
    pub fn saves(self, system: bool) -> bool {
        match self {
            LowPower::System => system,
            LowPower::On => true,
            LowPower::Off => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_persons_word_comes_before_the_systems() {
        assert_eq!([true, false].map(|system| LowPower::System.saves(system)), [true, false]);
        assert!(LowPower::On.saves(false) && !LowPower::Off.saves(true));
        assert_eq!(LowPower::named("on"), Ok(LowPower::On));
        assert_eq!(LowPower::named("low"), Err("low: not a way to save power (system, on, off)".to_string()));
    }
}
