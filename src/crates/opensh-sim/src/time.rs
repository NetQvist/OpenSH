//! Simulation time (ADR 0013 rule 2, ADR 0016): integer ticks of a fixed length.

/// Ticks per simulated second.
pub const TICKS_PER_SECOND: u32 = 20;
/// Length of one tick in seconds.
pub const DT: f64 = 1.0 / TICKS_PER_SECOND as f64;

/// A point in simulation time, counted in ticks since the start of the scenario.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct Tick(pub u64);

impl Tick {
    /// Seconds since the start (exact for any realistic run length).
    pub fn seconds(self) -> f64 {
        self.0 as f64 * DT
    }

    /// The tick `seconds` after the start, rounded down.
    pub fn from_seconds(seconds: f64) -> Self {
        Self((seconds.max(0.0) * TICKS_PER_SECOND as f64) as u64)
    }

    /// The next tick.
    pub fn next(self) -> Self {
        Self(self.0 + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_and_seconds() {
        assert_eq!(Tick(40).seconds(), 2.0);
        assert_eq!(Tick::from_seconds(2.0), Tick(40));
        assert_eq!(Tick(1).next(), Tick(2));
    }
}
