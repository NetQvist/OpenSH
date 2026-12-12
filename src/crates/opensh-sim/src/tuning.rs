//! Per-data-set tuning: values and switches the data cannot express but a data set expects
//! of its engine (ADR 0019, step 3; `documentation/simulation.md`, "Tuning").
//!
//! The simulation never asks which data set runs. The executable resolves each value (the
//! data first, then the profile's settings, `opensh-app/profiles/<id>.ini`) and hands the
//! result over with [`crate::SimState::set_tuning`]. [`Tuning::default`] is the stock
//! behaviour: every default equals the constant it replaces, so a state without tuning runs
//! exactly as before.

use crate::attention;
use crate::damage::repair;
use crate::sensors::acoustic;

/// Largest time compression per attention situation (`attention::AttentionReason`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttentionCaps {
    /// A contact on an enemy unit.
    pub enemy_detected: u32,
    /// The player's boat damaged or in a collision.
    pub damaged: u32,
    /// An explosion or a torpedo launch near the boat.
    pub under_attack: u32,
    /// One of the player's torpedoes hits.
    pub torpedo_impact: u32,
    /// The boat or a contact sinks.
    pub sunk: u32,
    /// An ordered depth is reached.
    pub order_completed: u32,
}

impl Default for AttentionCaps {
    fn default() -> Self {
        AttentionCaps {
            enemy_detected: attention::ENEMY_DETECTED,
            damaged: attention::DAMAGED,
            under_attack: attention::UNDER_ATTACK,
            torpedo_impact: attention::TORPEDO_IMPACT,
            sunk: attention::SUNK,
            order_completed: attention::ORDER_COMPLETED,
        }
    }
}

/// One period of a data set's own torpedo failure rates: from `from` (`YYYYMMDD`,
/// inclusive) on, until the next period.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FailurePeriod {
    /// First day (`YYYYMMDD`).
    pub from: u32,
    /// Chance that the impact pistol fails on a hit (replaces the history's rate).
    pub impact_dud: f64,
    /// Chance that the magnetic pistol fails to sense a hull (replaces the history's rate).
    pub magnetic_failure: f64,
}

/// Torpedo failure settings (used only with the realism switch `DudTorpedoes`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TorpedoTuning {
    /// The data set's own failure rates by period, oldest first; empty: OpenSH's
    /// historical table (`weapons::reliability`).
    pub failure_periods: Vec<FailurePeriod>,
    /// Shallow runs fail in a seaway: a torpedo set shallower than `0.4 × wind` (m, wind in
    /// m/s) may run deep; see [`TorpedoTuning::wave_failure_chance`].
    pub wave_depth_failure: bool,
}

/// Wave-depth failure: at or above this set depth (as a share of the wind speed in m/s,
/// metres) a torpedo is safe from the waves. Mod-pack documentation (clean-room rewrite,
/// `oae/hsie-patch-v16b1`; the OAE manual gives the same rule of thumb).
pub const WAVE_SAFE_DEPTH_PER_WIND: f64 = 0.4;
/// Wave-depth failure: at or above this set depth (share of the wind speed) and below the
/// safe depth the chance falls linearly; shallower it is [`WAVE_FAILURE_MAX`]. Same source.
pub const WAVE_SHALLOW_DEPTH_PER_WIND: f64 = 0.25;
/// Wave-depth failure chance of the shallowest settings. Same source.
pub const WAVE_FAILURE_MAX: f64 = 0.98;
/// Depth a torpedo that failed in the waves runs at (m). Same source.
pub const WAVE_FAILURE_DEPTH: f64 = 25.0;

impl TorpedoTuning {
    /// The data set's failure rates on `date` (`YYYYMMDD`), if it has its own table.
    pub fn period(&self, date: u32) -> Option<&FailurePeriod> {
        self.failure_periods.iter().rev().find(|p| date >= p.from)
    }

    /// Chance that a torpedo set to run at `depth` (m) fails in a seaway of `wind` (m/s)
    /// and runs at [`WAVE_FAILURE_DEPTH`]: [`WAVE_FAILURE_MAX`] at or above the shallow
    /// limit (`wind / 4`), falling linearly to `base` at the safe depth (`0.4 × wind`),
    /// `base` deeper. 0 when the switch is off.
    pub fn wave_failure_chance(&self, depth: f64, wind: f64, base: f64) -> f64 {
        if !self.wave_depth_failure || wind <= 0.0 {
            return 0.0;
        }
        let shallow = WAVE_SHALLOW_DEPTH_PER_WIND * wind;
        let safe = WAVE_SAFE_DEPTH_PER_WIND * wind;
        if depth <= shallow {
            WAVE_FAILURE_MAX
        } else if depth >= safe {
            base
        } else {
            let t = (depth - shallow) / (safe - shallow);
            WAVE_FAILURE_MAX + t * (base - WAVE_FAILURE_MAX)
        }
    }
}

/// Reloading tubes in heavy weather.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StormReload {
    /// Wind speed (m/s) from which a reload near the surface stops.
    pub wind: f64,
    /// Keel depth (m) below which the reload goes on in that wind.
    pub depth: f64,
}

/// Water seeping into a boat rigged for silent running deep down, while its pumps are off
/// (OAE: mod-pack documentation, clean-room rewrite, `oae/stiebler-4c-patch` and
/// `oae/oae-edition-manual`: below about 100 m the boat slowly grows heavier and sinks
/// when too slow for the planes to hold her). Stock has none.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SilentSeepage {
    /// Keel depth (m) below which water seeps in.
    pub depth: f64,
    /// Inflow at that depth for the whole boat (m³/s); it grows with √(keel / depth).
    pub rate: f64,
}

impl SilentSeepage {
    /// Inflow (m³/s) at `keel` depth (m): 0 at or above [`SilentSeepage::depth`].
    pub fn inflow(&self, keel: f64) -> f64 {
        if keel <= self.depth || self.depth <= 0.0 {
            0.0
        } else {
            self.rate.max(0.0) * (keel / self.depth).sqrt()
        }
    }
}

/// Everything a data set may tune (module docs). `Default` is stock.
#[derive(Debug, Clone, PartialEq)]
pub struct Tuning {
    /// Time-compression caps of the attention events.
    pub attention: AttentionCaps,
    /// How long a depth-charge explosion disturbs hydrophone and sonar (s).
    pub disturbance_time: f64,
    /// Equipment repair times × this (flooding and leak work unchanged).
    pub equipment_repair_factor: f64,
    /// Repair times × this with the realism switch `RealisticRepairTime`.
    pub realistic_repair_factor: f64,
    /// Torpedo failures.
    pub torpedo: TorpedoTuning,
    /// The player's hydrophone hears nothing while the diesels run on the snorkel.
    pub hydrophone_deaf_on_snorkel: bool,
    /// Tube reloads stop near the surface in heavy weather (`None`: never).
    pub storm_reload: Option<StormReload>,
    /// Water seeps in while rigged for silent running deep (`None`: never, stock).
    pub silent_seepage: Option<SilentSeepage>,
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning {
            attention: AttentionCaps::default(),
            disturbance_time: acoustic::DISTURBANCE_TIME,
            equipment_repair_factor: 1.0,
            realistic_repair_factor: repair::REALISTIC_REPAIR,
            torpedo: TorpedoTuning::default(),
            hydrophone_deaf_on_snorkel: false,
            storm_reload: None,
            silent_seepage: None,
        }
    }
}

impl StormReload {
    /// Reloading may go on at `keel` depth (m) in `wind` (m/s).
    pub fn allows(&self, wind: f64, keel: f64) -> bool {
        wind < self.wind || keel >= self.depth
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_stock() {
        let t = Tuning::default();
        assert_eq!(t.attention.enemy_detected, attention::ENEMY_DETECTED);
        assert_eq!(t.disturbance_time, acoustic::DISTURBANCE_TIME);
        assert_eq!(t.equipment_repair_factor, 1.0);
        assert!(t.torpedo.failure_periods.is_empty() && !t.torpedo.wave_depth_failure);
        assert_eq!(t.torpedo.wave_failure_chance(1.0, 15.0, 0.1), 0.0);
        assert!(t.storm_reload.is_none() && t.silent_seepage.is_none());
    }

    #[test]
    fn seepage_grows_with_depth() {
        let s = SilentSeepage {
            depth: 100.0,
            rate: 0.001,
        };
        assert_eq!(s.inflow(80.0), 0.0);
        assert_eq!(s.inflow(100.0), 0.0);
        assert!((s.inflow(400.0) - 0.002).abs() < 1e-12);
    }

    #[test]
    fn wave_failure_curve() {
        let t = TorpedoTuning {
            wave_depth_failure: true,
            ..TorpedoTuning::default()
        };
        // Wind 10 m/s: shallow limit 2.5 m, safe at 4 m.
        assert_eq!(t.wave_failure_chance(2.0, 10.0, 0.05), WAVE_FAILURE_MAX);
        assert_eq!(t.wave_failure_chance(5.0, 10.0, 0.05), 0.05);
        let mid = t.wave_failure_chance(3.25, 10.0, 0.05);
        assert!((mid - (WAVE_FAILURE_MAX + 0.05) / 2.0).abs() < 1e-12);
        assert_eq!(t.wave_failure_chance(1.0, 0.0, 0.05), 0.0);
    }

    #[test]
    fn periods_and_storm() {
        let t = TorpedoTuning {
            failure_periods: vec![
                FailurePeriod {
                    from: 0,
                    impact_dud: 0.25,
                    magnetic_failure: 0.15,
                },
                FailurePeriod {
                    from: 19400701,
                    impact_dud: 0.1,
                    magnetic_failure: 0.1,
                },
            ],
            wave_depth_failure: false,
        };
        assert_eq!(t.period(19391001).unwrap().impact_dud, 0.25);
        assert_eq!(t.period(19400701).unwrap().impact_dud, 0.1);
        let s = StormReload {
            wind: 15.0,
            depth: 16.0,
        };
        assert!(s.allows(10.0, 0.0) && !s.allows(15.0, 5.0) && s.allows(15.0, 16.0));
    }
}
