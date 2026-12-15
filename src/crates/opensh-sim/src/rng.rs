//! The simulation's shared deterministic draws (ADR 0016): every random decision is a hash
//! of the scenario seed, the tick, a unit and a salt, so results never depend on call order
//! or thread count.
//!
//! A salt starts from a named [`Stream`] (one per kind of decision) plus the caller's own
//! small offsets (mount index, draw number). The stream values are fixed: changing one
//! changes every scenario's outcomes. Some systems separate their draws by the seed instead
//! ([`seed_key`]). The weather and the torpedo rolls have their own hashes (`weather::roll`,
//! `weapons::roll`).

use opensh_core::rng::{splitmix64, unit_f64};

use crate::state::UnitId;
use crate::time::Tick;

/// The named salt bases of [`unit_random`]. Values are the hex salts the systems always
/// used (several spell ASCII tags). Some are offsets passed to a salt-taking function that
/// adds its own base (noted per variant). Known shared values, kept for unchanged results:
/// [`Stream::KeelBreak`] = [`Stream::FuelHeatIgnition`], [`Stream::BoatAimPoint`] =
/// [`Stream::MountHitPick`], [`Stream::CargoFire`] = [`Stream::ExplosionHits`],
/// [`Stream::ConvoyJump`] = [`Stream::CollisionHit`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stream {
    /// An aircraft's route jump taken (`air`).
    AircraftJump,
    /// A bomb run's aiming errors (`air`).
    BombRun,
    /// A depth charge dropped by an aircraft (offset into [`Stream::ChargeDepth`]).
    AircraftCharge,
    /// A homing weapon's hit (offset into [`Stream::CollisionHit`]).
    HomingHit,
    /// The escort AI's rolls (`asw::roll`).
    AswAi,
    /// A depth charge's effect between its minimum and maximum (offset into
    /// [`Stream::AswAi`]).
    ChargeEffect,
    /// A depth charge's depth error (`asw`).
    ChargeDepth,
    /// A convoy's route jump taken.
    ConvoyJump,
    /// Diesel overload: whether a diesel fails.
    DieselOverload,
    /// Diesel overload: which diesel fails.
    DieselOverloadPick,
    /// A shell hit on a boat (combined with the hit position's bits).
    BoatShellHit,
    /// A blast breaking the source's keel (`damage::explode`).
    KeelBreak,
    /// A hit breaking a keel (`damage::apply_hit`).
    HitKeel,
    /// The hits of an explosion on other hulls (offset into [`Stream::HitKeel`]).
    ExplosionHits,
    /// A collision's hit (offset into [`Stream::HitKeel`]).
    CollisionHit,
    /// A ship's loss: how she goes down (three draws).
    Loss,
    /// Burning oil: whether a man on deck is burnt.
    OilBurn,
    /// Burning oil: which man.
    OilBurnPick,
    /// A fire's spread rolls (`fire::check`).
    FireSpread,
    /// A fire check after heat build-up (offset into [`Stream::FireSpread`]).
    FireHeatCheck,
    /// Whether a hit lights the cargo.
    CargoFire,
    /// Heat lighting a fuel zone.
    FuelHeatIgnition,
    /// A fire burning a man in a compartment.
    FireCrewBurn,
    /// Which man a fire burns.
    FireCrewPick,
    /// A gun's laying error, first axis (ship target).
    GunLayX,
    /// A gun's laying error, second axis (ship target).
    GunLayY,
    /// A gun's laying error, first axis (shore target).
    ShoreLayX,
    /// A gun's laying error, second axis (shore target).
    ShoreLayY,
    /// A shot's eight draws (ship target).
    GunShot,
    /// The gun AI's two draws per shot.
    GunAi,
    /// AI guns' aim point on a surfaced boat, per volley.
    BoatAimPoint,
    /// A shot's seven draws (shore target).
    ShoreShot,
    /// Whether a hit disables a gun mount.
    MountHit,
    /// Which mount a hit disables.
    MountHitPick,
    /// Whether a hit wounds a gun crew man.
    Wound,
    /// Which man a hit wounds.
    WoundPick,
    /// A coastal battery's shot draws (multiplied by 8 with the draw number).
    BatteryShot,
    /// A coastal battery's aim point on a surfaced boat, per volley.
    BatteryBoatAim,
    /// A mine's contact roll (seed keyed by the mine).
    MineContact,
    /// An anti-submarine net's hit (offset into [`Stream::CollisionHit`]).
    NetHit,
    /// A grounding's hit (offset into [`Stream::CollisionHit`]).
    GroundingHit,
    /// An active sonar ping's range error.
    PingRange,
    /// Whether a decoy fools an observer.
    DecoyFool,
    /// The thermal layer's depth draw.
    ThermalLayer,
    /// A radar warning receiver's range error (combined with the emitter id by xor).
    Intercept,
    /// Whether a radar beam paints a target (combined with the set's unit id by xor).
    RadarBeam,
    /// A man collapsing in bad air (combined with his index by xor).
    Collapse,
}

impl Stream {
    /// Every stream (for the collision check).
    #[cfg(test)]
    const ALL: [Stream; 47] = [
        Stream::AircraftJump,
        Stream::BombRun,
        Stream::AircraftCharge,
        Stream::HomingHit,
        Stream::AswAi,
        Stream::ChargeEffect,
        Stream::ChargeDepth,
        Stream::ConvoyJump,
        Stream::DieselOverload,
        Stream::DieselOverloadPick,
        Stream::BoatShellHit,
        Stream::KeelBreak,
        Stream::HitKeel,
        Stream::ExplosionHits,
        Stream::CollisionHit,
        Stream::Loss,
        Stream::OilBurn,
        Stream::OilBurnPick,
        Stream::FireSpread,
        Stream::FireHeatCheck,
        Stream::CargoFire,
        Stream::FuelHeatIgnition,
        Stream::FireCrewBurn,
        Stream::FireCrewPick,
        Stream::GunLayX,
        Stream::GunLayY,
        Stream::ShoreLayX,
        Stream::ShoreLayY,
        Stream::GunShot,
        Stream::GunAi,
        Stream::BoatAimPoint,
        Stream::ShoreShot,
        Stream::MountHit,
        Stream::MountHitPick,
        Stream::Wound,
        Stream::WoundPick,
        Stream::BatteryShot,
        Stream::BatteryBoatAim,
        Stream::MineContact,
        Stream::NetHit,
        Stream::GroundingHit,
        Stream::PingRange,
        Stream::DecoyFool,
        Stream::ThermalLayer,
        Stream::Intercept,
        Stream::RadarBeam,
        Stream::Collapse,
    ];

    /// The stream's salt base.
    pub(crate) const fn salt(self) -> u64 {
        match self {
            Stream::AircraftJump => 0xA1_0000,
            Stream::BombRun => 0xA2_0000,
            Stream::AircraftCharge => 0xA3_0000,
            Stream::HomingHit => 0x40_0000,
            Stream::AswAi => 0xA5_0000_0000,
            Stream::ChargeEffect => 0xDC00,
            Stream::ChargeDepth => 0xDC_0000,
            Stream::ConvoyJump => 0xC0_0000,
            Stream::DieselOverload => 0xD1E5_0001,
            Stream::DieselOverloadPick => 0xD1E5_0002,
            Stream::BoatShellHit => 0x5E_0000,
            Stream::KeelBreak => 0xF4_0000,
            Stream::HitKeel => 0xDA_0000,
            Stream::ExplosionHits => 0xF1_0000,
            Stream::CollisionHit => 0xC0_0000,
            Stream::Loss => 0x51_0000,
            Stream::OilBurn => 0xF5_0000,
            Stream::OilBurnPick => 0xF5_0001,
            Stream::FireSpread => 0xF0_0000,
            Stream::FireHeatCheck => 0x5EED,
            Stream::CargoFire => 0xF1_0000,
            Stream::FuelHeatIgnition => 0xF4_0000,
            Stream::FireCrewBurn => 0xF2_0000,
            Stream::FireCrewPick => 0xF3_0000,
            Stream::GunLayX => 0x6A_0000,
            Stream::GunLayY => 0x6B_0000,
            Stream::ShoreLayX => 0x6A_8000,
            Stream::ShoreLayY => 0x6B_8000,
            Stream::GunShot => 0x6C_0000,
            Stream::GunAi => 0x6F_0000,
            Stream::BoatAimPoint => 0x71_0000,
            Stream::ShoreShot => 0x72_0000,
            Stream::MountHit => 0x70_0000,
            Stream::MountHitPick => 0x71_0000,
            Stream::Wound => 0x6D_0000,
            Stream::WoundPick => 0x6E_0000,
            Stream::BatteryShot => 0x1A_0000_0000,
            Stream::BatteryBoatAim => 0x1B_0000_0000,
            Stream::MineContact => 0x4D_494E,
            Stream::NetHit => 0x4E_4554,
            Stream::GroundingHit => 0x5EA_000,
            Stream::PingRange => 0x5_0A12,
            Stream::DecoyFool => 0x4445_434f_5900_0000,
            Stream::ThermalLayer => 0x5448_4552_4d00_0000,
            Stream::Intercept => 0x494E_5445_5200_0000,
            Stream::RadarBeam => 0x5241_4441_0000_0000,
            Stream::Collapse => 0xA1F0_0000,
        }
    }
}

/// Keys xored into the scenario seed by systems that separate their draws that way.
pub(crate) mod seed_key {
    /// Minefield layout (`hazards::field`).
    pub(crate) const MINEFIELD: u64 = 0x4D49_4E45;
    /// Survivors after a sinking (`hazards::survivors`).
    pub(crate) const SURVIVORS: u64 = 0x5355_5256;
    /// Random start and waypoint radii of a mission (`mission::placement`).
    pub(crate) const PLACEMENT: u64 = 0x504C_4143;
}

/// A deterministic 64-bit hash of the seed, tick, unit and a salt (SplitMix64).
fn mix(seed: u64, tick: Tick, unit: UnitId, salt: u64) -> u64 {
    splitmix64(seed ^ splitmix64(tick.0 ^ splitmix64(u64::from(unit.0) ^ splitmix64(salt))))
}

/// A deterministic number in [0, 1) for `seed`, `tick`, `unit` and `salt` (a [`Stream`]'s
/// salt plus the caller's offsets).
pub(crate) fn unit_random(seed: u64, tick: Tick, unit: UnitId, salt: u64) -> f64 {
    unit_f64(mix(seed, tick, unit, salt))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic() {
        let a = unit_random(7, Tick(10), UnitId(3), 1);
        assert_eq!(a, unit_random(7, Tick(10), UnitId(3), 1));
        assert_ne!(a, unit_random(7, Tick(11), UnitId(3), 1));
        assert!((0.0..1.0).contains(&a));
    }

    /// Streams share a value only where they always did (see [`Stream`]).
    #[test]
    fn streams_distinct_but_known_pairs() {
        let shared = [
            (Stream::KeelBreak, Stream::FuelHeatIgnition),
            (Stream::BoatAimPoint, Stream::MountHitPick),
            (Stream::CargoFire, Stream::ExplosionHits),
            (Stream::ConvoyJump, Stream::CollisionHit),
        ];
        for (i, a) in Stream::ALL.iter().enumerate() {
            for b in &Stream::ALL[i + 1..] {
                if a != b && a.salt() == b.salt() {
                    assert!(
                        shared.contains(&(*a, *b)) || shared.contains(&(*b, *a)),
                        "{a:?} and {b:?} share a salt"
                    );
                }
            }
        }
    }
}
