//! The torpedoes a flotilla has for sale in one stay in base
//! (`documentation/campaign/careers/dockyard.md`, "Torpedo supply").

use crate::rng::{Purpose, Roll};

/// What a [`TorpedoStock`] was drawn for: another stay, flotilla or month draws a new one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StockKey {
    /// The stay: the patrols the captain has finished.
    pub patrols: u32,
    /// The flotilla.
    pub flotilla: usize,
    /// The month (year-month ordinal, `flotilla::year_month`).
    pub month: i32,
}

/// The torpedoes on sale: what a purchase takes from and the torpedo it replaces goes back
/// to. The standard load never draws on it.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct TorpedoStock {
    /// What it was drawn for (`None`: not drawn yet, an older save).
    pub drawn: Option<StockKey>,
    /// Torpedoes left: (type index, count), types without one left out.
    pub left: Vec<(usize, u32)>,
}

impl TorpedoStock {
    /// The stock of `key` from the flotilla's supply row (`T<t>_<f><d>0..1`: type, least,
    /// most; *data*): each type's count an even draw of the career's `seed` from the least to
    /// the most, both included (*ours*: the row's upper number is a count the stock can have).
    pub fn draw(key: StockKey, supply: &[(usize, u32, u32)], seed: u64) -> TorpedoStock {
        let left = supply
            .iter()
            .filter_map(|&(t, min, max)| {
                let roll = Roll::new(
                    seed,
                    Purpose::TorpedoStock,
                    &[
                        u64::from(key.patrols),
                        key.flotilla as u64,
                        key.month as u64,
                        t as u64,
                    ],
                );
                let span = u64::from(max.saturating_sub(min)) + 1;
                let n = min + (roll.u64(0) % span) as u32;
                (n > 0).then_some((t, n))
            })
            .collect();
        TorpedoStock {
            drawn: Some(key),
            left,
        }
    }

    /// The torpedoes of type `t` left.
    pub fn of(&self, t: usize) -> u32 {
        self.left
            .iter()
            .filter(|(k, _)| *k == t)
            .map(|(_, n)| *n)
            .sum()
    }
}
