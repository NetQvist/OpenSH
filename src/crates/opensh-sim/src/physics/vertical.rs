//! The submarine's vertical plane: buoyancy, ballast, planes-set pitch and HP air
//! (`documentation/simulation/physics-review-submarine.md` items 1 and 2; `documentation/simulation/physics.md`,
//! "Physics").
//!
//! The hull is six sections ([`hull_sections`]); each carries its share of the buoyancy of
//! the band between the two draughts by its own keel depth ([`band_buoyancy`]) and meets its
//! share of the resistance ([`section_band`]), both at the middle of its immersed part
//! ([`SectionAt`]). The weight (the `.sim`'s mass, the main ballast and the dive tank)
//! acts at the centre of gravity, so a section's buoyancy off it rights the hull; the water
//! in the boat's rooms (the damage's load points) and the trim tanks ([`trim_tanks`]) weigh
//! at their own places, so they trim her too ([`weight_moment`]). The planes' forces
//! ([`plane_force`]), the out-of-trim weight and the hull's own resistance move her; no
//! limit on the path angle or the vertical speed (twoteam/diving_spec_two_team.md 3.1, 3.3,
//! 4.1, 9.4, 9.5 (A), rounds 4 and 6).

use std::f64::consts::PI;

use super::KNOT;
use super::model;
use super::params::SubmarineParams;

const DEG: f64 = PI / 180.0;

/// Sea-water density (kg/m³).
pub const WATER_DENSITY: f64 = 1025.0;
/// Reference depth (m below the surfaced trim) at which the deck goes under and the reserve
/// above water is gone. *Historical*: Type VIIC about 1.3 m from the surfaced waterline to
/// the deck (`documentation/simulation/physics-review-submarine.md` item 1).
pub const AWASH_DEPTH: f64 = 1.3;
/// Reserve buoyancy as a share of the surfaced mass when the class has no submerged mass.
/// *Historical*: Type VIIC 104 t on 769 t.
pub const RESERVE_SHARE: f64 = 0.135;
/// The steepest hull angle the stern planes order, bow down or up, in any depth change
/// (crash dives and blows included): 14° at 20 m or more from the ordered depth, in
/// proportion to the depth error below that ([`ordered_pitch`]; twoteam/diving_spec_two_team.md
/// 3.3 (A)). The hull settles short of it, where the planes' force meets her righting
/// ([`stern_plane_share`], [`righting_moment`]).
pub const ORDERED_PITCH: f64 = 14.0 * DEG;
/// Depth error (m) at which the stern planes order the full [`ORDERED_PITCH`]
/// (twoteam/diving_spec_two_team.md 3.3 (A)).
pub const ORDERED_PITCH_ERROR: f64 = 20.0;
/// The stern planes' order per unit of the angle gap's sine: about 13⅓, so full plane at
/// about 4.3° of gap with the hull still (twoteam/diving_spec_two_team.md 3.3 (A), round 4) ...
pub const STERN_GAP_GAIN: f64 = 40.0 / 3.0;
/// ... eased by the pitch rate (rad/s) times this: a pitch rate counts as about 7½ s of
/// gap (3.3 (A)).
pub const STERN_RATE_GAIN: f64 = 100.0;
/// The bow planes are full over at this depth error (m) with the boat not moving
/// vertically (twoteam/diving_spec_two_team.md 3.2 (A)) ...
pub const BOW_FULL_ERROR: f64 = 4.0;
/// ... and back to level when she sinks or rises at the remaining error over this many
/// seconds (3.2 (A): about a sixteenth of the error per second).
pub const BOW_LEVEL_TIME: f64 = 16.0;

/// The hull angle the stern planes order (rad, + = bow up) for a depth error `error` (m;
/// positive with the ordered depth deeper): [`ORDERED_PITCH`] in proportion to the error, full at
/// [`ORDERED_PITCH_ERROR`] (twoteam/diving_spec_two_team.md 3.3 (A)). The hull settles short
/// of it where the stern planes' moment meets the hull's righting ([`righting_moment`]).
pub fn ordered_pitch(error: f64) -> f64 {
    -ORDERED_PITCH * (error / ORDERED_PITCH_ERROR).clamp(-1.0, 1.0)
}

/// The bow planes' share of full over (−1..1, + = rise) for a depth error `error` (m, + =
/// the ordered depth deeper) at vertical speed `w` (m/s, + = up): full at
/// [`BOW_FULL_ERROR`] with no vertical speed, level when she closes at the error over
/// [`BOW_LEVEL_TIME`] (twoteam/diving_spec_two_team.md 3.2 (A)).
pub fn bow_plane_share(error: f64, w: f64) -> f64 {
    -((error + BOW_LEVEL_TIME * w) / BOW_FULL_ERROR).clamp(-1.0, 1.0)
}

/// The stern planes' share of full over (−1..1, + = rise) holding the hull at `wanted`
/// pitch (rad) at pitch `pitch` turning at `rate` (rad/s, + = bow up): the gap's sine times
/// [`STERN_GAP_GAIN`] less the pitch rate times [`STERN_RATE_GAIN`], within full plane
/// (twoteam/diving_spec_two_team.md 3.3 (A), round 4: the easing is part of the rule). A
/// rise (+) pitches the bow up.
pub fn stern_plane_share(wanted: f64, pitch: f64, rate: f64) -> f64 {
    (STERN_GAP_GAIN * (wanted - pitch).sin() - STERN_RATE_GAIN * rate).clamp(-1.0, 1.0)
}

/// A plane or a hull section out of the water keeps this share of its force or resistance
/// (twoteam/diving_spec_two_team.md 3.1, 9.4 (A): "a small share", about an eight-hundredth).
pub const OUT_OF_WATER_SHARE: f64 = 1.0 / 800.0;
/// The hull is taken as six sections (twoteam/diving_spec_two_team.md 4.1 (A), round 6).
pub const HULL_SECTIONS: usize = 6;
/// The dive (negative) tank's volume as a share of the reserve buoyancy: one tenth, so
/// half full (her trim) she is neutral and full or empty heavy or light by a twentieth of
/// the reserve (stock VIIC about 5.2 t; twoteam/diving_spec_two_team.md 2.1 (A)).
pub const DIVE_TANK_SHARE: f64 = 0.1;
/// The dive tank's vent floods up to this (kg/s, a litre a kilogram) times the sea
/// pressure's share ([`super::dive::flood_share`]) in a fast order: a VIIC's tank from
/// half to full in about 15 s near the surface (twoteam/diving_spec_two_team.md 2.4 (A)).
pub const DIVE_VENT_RATE: f64 = 1000.0;
/// The pumps move this much (kg/s) near the surface, falling in a straight line with the
/// depth to nothing at [`PUMP_DEPTH`], times the pumps' health; they fill and empty the
/// dive tank in an ordinary order (twoteam/diving_spec_two_team.md 2.4, 2.6 (A)).
pub const DIVE_PUMP_RATE: f64 = 25.0;
/// Seconds to flood the main tanks at the full rate where the data gives no ballast
/// rate: the stock VIIC's 104 long tons at 10 000 l/s (twoteam/diving_spec_two_team.md 2.2
/// (A); the boat's own `ManBT_flood_speed` otherwise,
/// [`SubmarineHandling::flood_time`](super::handling::SubmarineHandling::flood_time)).
pub const FLOOD_TIME: f64 = 104.0 * super::params::LONG_TON / 10_000.0;
/// The compressed-air store's full pressure (atm; twoteam/diving_spec_two_team.md 5.3 (A)).
pub const AIR_STORE_PRESSURE: f64 = 205.0;
/// The ordinary blow's supply pressure (atm): the store's, but no more than this
/// (twoteam/diving_spec_two_team.md 5.1 (A)).
pub const ORDINARY_BLOW_PRESSURE: f64 = 12.0;
/// Air blows this many litres a second for each atmosphere by which the supply exceeds the
/// sea pressure, divided by the sea pressure (twoteam/diving_spec_two_team.md 5.1, 5.2 (A):
/// 700 l/s near the surface, 500 at 10 m and 300 at 20 m on the ordinary 12 atm; from a
/// full store about 2 900 l/s at 60 m).
pub const BLOW_RATE_PER_ATM: f64 = 100.0;
/// The ordinary blow uses compressed air only with the keel shallower than this many
/// times the submerged draught (twoteam/diving_spec_two_team.md 5.1 (A?): about 20-25 m for
/// a VIIC-sized hull).
pub const AIR_BLOW_LINE: f64 = 2.5;
/// The diesels' exhaust blows the main ballast with the keel shallower than this (m, two
/// atmospheres; twoteam/diving_spec_two_team.md 5.1 (A), round 4) ...
pub const EXHAUST_DEPTH: f64 = 10.3;
/// ... at this (l/s, kg/s) for each diesel-driven screw at full ordered revolutions, over
/// the sea pressure in atmospheres (5.1 (A): about 1 200 l/s for both near the surface, 600
/// at 10 m) ...
pub const EXHAUST_PER_SCREW: f64 = 600.0;
/// ... and while it gives more than this (kg/s) the compressed air stops
/// (twoteam/diving_spec_two_team.md 5.1 (A)).
pub const EXHAUST_AIR_STOP: f64 = 300.0;
/// An emergency blow's fast blow at the store's full pressure stops once the main ballast
/// passes this share on its way down (twoteam/diving_spec_two_team.md 5.2 (A)).
pub const EMERGENCY_FAST_SHARE: f64 = 0.9;
/// The store is sized so that the whole main ballast blown at this keel depth (m) takes it
/// from [`AIR_STORE_PRESSURE`] down to the sea pressure there (twoteam/diving_spec_two_team.md
/// 5.3 (A), round 4: fixed for every boat, not data).
pub const AIR_COST_DEPTH: f64 = 80.0;
/// Keel depth (m) of one more atmosphere of sea pressure: 10.3 m, about 0.097 atm a metre
/// (twoteam/diving_spec_two_team.md 5.1, 5.3 (A); the vents' [`super::dive::FLOOD_SHARE_DEPTH`]).
pub const SEA_ATM_DEPTH: f64 = 10.3;

/// The sea pressure (atm, absolute) at keel depth `keel` (m): 1 + d / [`SEA_ATM_DEPTH`].
pub fn sea_pressure(keel: f64) -> f64 {
    1.0 + keel.max(0.0) / SEA_ATM_DEPTH
}

/// Atmospheres of the store the whole main ballast costs per atmosphere of sea pressure:
/// (205 − p(80 m)) / p(80 m), about 22.4 (twoteam/diving_spec_two_team.md 5.3 (A): "about
/// 22.5"; whole main ballast about 22 atm at the surface, 44 at 10 m, 196 at 80 m).
pub fn air_cost_factor() -> f64 {
    let p = sea_pressure(AIR_COST_DEPTH);
    (AIR_STORE_PRESSURE - p) / p
}

/// The diesels' exhaust (kg/s) at keel depth `keel` with the diesel-driven screws at
/// `screws` (the sum of their ordered revolution shares, 0..2): [`EXHAUST_PER_SCREW`] each
/// over the sea pressure; none deeper than [`EXHAUST_DEPTH`] (5.1 (A)).
pub fn exhaust_rate(screws: f64, keel: f64) -> f64 {
    if keel >= EXHAUST_DEPTH {
        return 0.0;
    }
    EXHAUST_PER_SCREW * screws.max(0.0) / sea_pressure(keel)
}

/// Litres (kg) a second air at `supply` atm blows against the sea at keel depth `keel`:
/// [`BLOW_RATE_PER_ATM`] × (supply − sea) / sea, none when the supply is below the sea.
pub fn air_blow_rate(supply: f64, keel: f64) -> f64 {
    let sea = sea_pressure(keel);
    (BLOW_RATE_PER_ATM * (supply - sea) / sea).max(0.0)
}

/// The share of the store (0..1) that blowing `kg` of water costs at keel depth `keel` for
/// a boat of reserve `reserve` (kg): its share of the main ballast times
/// [`air_cost_factor`] times the sea pressure, in atmospheres of the store's 205
/// (twoteam/diving_spec_two_team.md 5.3 (A), round 4).
pub fn air_cost(kg: f64, keel: f64, reserve: f64) -> f64 {
    kg / reserve.max(1.0) * air_cost_factor() * sea_pressure(keel) / AIR_STORE_PRESSURE
}

/// Time to recharge the HP air from empty to full (s) for [`AIR_RECHARGE_RESERVE`] of
/// reserve: about 8 h for a stock VIIC; a boat's time is in proportion to her reserve
/// (twoteam/diving_spec_two_team.md 5.4 (A; A? for the 8 h, from the reserve as read)).
pub const AIR_RECHARGE_TIME: f64 = 8.0 * 3600.0;
/// The reserve (kg) [`AIR_RECHARGE_TIME`] is for: the stock VIIC's 865 − 761 long tons.
pub const AIR_RECHARGE_RESERVE: f64 = 104.0 * super::params::LONG_TON;

/// HP-air recharge as a share of the store per second for a boat of reserve `reserve` (kg):
/// the time grows with the reserve ([`AIR_RECHARGE_TIME`]).
pub fn air_recharge(reserve: f64) -> f64 {
    1.0 / (AIR_RECHARGE_TIME * (reserve / AIR_RECHARGE_RESERVE).max(0.05))
}
/// The crew's trim pumping rate at the surface (kg/s; only with the extra
/// `crew_trim_compensation`, [`CrewTrim`]). *Historical*: Type VIIC ballast pump 30-80 m³/h,
/// trim pump 18-21.5 m³/h (`documentation/simulation/physics-review-submarine.md` item 2);
/// about 55 m³/h.
pub const PUMP_RATE: f64 = 15.0;
/// Depth (m) at which the pumps no longer work against the sea pressure (about 180 m,
/// twoteam/behaviour_spec_two_team.md 6.16 (A)).
pub const PUMP_DEPTH: f64 = 180.0;
/// Water the crew's trim and compensating tanks can take in against flood water, as a share
/// of the submerged mass (only with the extra `crew_trim_compensation`; tunable
/// `physics.crew_trim_capacity`). *Guess* (about 13 t on a Type VIIC).
pub const TRIM_CAPACITY: f64 = 0.015;
/// Each trim tank's capacity as a share of the reserve, split by the forward share
/// `fr_ratio`: the fore tank 0.1 × fr of it, the aft tank 0.1 × (1 − fr) (*reference*).
pub const TRIM_TANK_SHARE: f64 = 0.1;
/// Each trim tank's place as a share of the length on its side of the centre of gravity:
/// the fore tank 0.4 × fr × length forward, the aft tank 0.4 × (1 − fr) × length aft
/// (*reference*).
pub const TRIM_TANK_ARM: f64 = 0.4;
/// The trim tanks' fill: both half full, which half of each capacity taken off the dry mass
/// balances, so they add no weight, only the moment of their places (*reference*).
pub const TRIM_TANK_FILL: f64 = 0.5;

/// One trim tank: its capacity (kg) and its place (m forward of the centre of gravity).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrimTank {
    /// Water it holds when full (kg).
    pub capacity: f64,
    /// Its place along the hull (m, + forward of the centre of gravity).
    pub place: f64,
}

/// The fore and aft trim tanks of a boat of reserve `reserve` (kg), forward share `fr`
/// ([`SubmarineParams::forward_share`]) and `length` (m): [fore, aft] by [`TRIM_TANK_SHARE`]
/// and [`TRIM_TANK_ARM`] (*reference*). With fr = 0.5 they balance; otherwise their water
/// leaves a constant moment of 0.02 × reserve × length × (2 fr − 1) (bow heavy for fr above
/// a half).
pub fn trim_tanks(reserve: f64, fr: f64, length: f64) -> [TrimTank; 2] {
    let reserve = reserve.max(0.0);
    [
        TrimTank {
            capacity: TRIM_TANK_SHARE * fr * reserve,
            place: TRIM_TANK_ARM * fr * length,
        },
        TrimTank {
            capacity: TRIM_TANK_SHARE * (1.0 - fr) * reserve,
            place: -TRIM_TANK_ARM * (1.0 - fr) * length,
        },
    ]
}

/// The first moment of the trim tanks' water at their fill [`TRIM_TANK_FILL`] (kg·m, +
/// forward): the half of each capacity taken off the dry mass came off at the centre of
/// gravity, so only their places count.
pub fn trim_tank_moment(reserve: f64, fr: f64, length: f64) -> f64 {
    trim_tanks(reserve, fr, length)
        .iter()
        .map(|t| TRIM_TANK_FILL * t.capacity * t.place)
        .sum()
}

/// The pitch moment (N·m, + bow up) of weights whose first moment along the hull is
/// `first_moment` (kg·m, + forward of the centre of gravity) at the hull angle `pitch`
/// (rad): straight down at their places on the centre of gravity's line, so a weight
/// forward pushes the bow down.
pub fn weight_moment(first_moment: f64, pitch: f64) -> f64 {
    -first_moment * model::G * pitch.cos()
}

/// Rate at which the crew floods its trim water in through the valves (kg/s; only with the
/// extra `crew_trim_compensation`; tunable `physics.crew_trim_flood_rate`). *Guess* (gravity
/// flooding is much quicker than pumping out).
pub const TRIM_FLOOD_RATE: f64 = 100.0;

/// The crew's trim against flood water (the extra `crew_trim_compensation`, off in
/// Faithful): the tunables the trim step reads. Without it the trim tanks stay half full
/// ([`TRIM_TANK_FILL`]) and the pumps serve only the dive tank.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CrewTrim {
    /// The trim water the crew may take in or pump out, as a share of the submerged mass
    /// ([`TRIM_CAPACITY`]).
    pub capacity: f64,
    /// How fast it floods in (kg/s, [`TRIM_FLOOD_RATE`]).
    pub flood_rate: f64,
    /// Rigged for silent running, the crew pumps anyway this far past the ordered depth (m,
    /// [`SILENT_PUMP_SLIP`]).
    pub silent_slip: f64,
}

/// The crew's trim of this run: `Some` with the extra `crew_trim_compensation` on, its
/// values from the run's tunables; `None` in Faithful.
pub fn crew_trim(state: &crate::state::SimState) -> Option<CrewTrim> {
    use crate::fidelity::Switch;
    use crate::tunables::Tunable;
    if !state.fidelity.on(Switch::CrewTrimCompensation) {
        return None;
    }
    let t = &state.tunables;
    Some(CrewTrim {
        capacity: t.get(Tunable::CrewTrimCapacity),
        flood_rate: t.get(Tunable::CrewTrimFloodRate),
        silent_slip: t.get(Tunable::CrewTrimSilentSlip),
    })
}

/// Below this speed (m/s) the planes do nothing.
pub const PLANE_MIN_SPEED: f64 = 0.1;

/// A data set's snorkel rule (`Tuning::snorkel_wind`; OAE, twoteam/diving_spec_two_team.md
/// 6.3 (A)): it takes hold after this long on the snorkel's diesels (s) ...
pub const SNORKEL_RULE_DELAY: f64 = 20.0;
/// ... with the gauge (keel) deeper than this (m) ...
pub const SNORKEL_RULE_DEPTH: f64 = 10.0;
/// ... and holds the telegraph to at most this share of flank in calm weather ...
pub const SNORKEL_RULE_SHARE: f64 = 0.45;
/// ... to this share above the rule's first wind (`Val20`, "slow") ...
pub const SNORKEL_WIND_SHARE: f64 = 0.25;
/// ... and to nothing above its second (`Val21`).
pub const SNORKEL_CLOSED_SHARE: f64 = 0.0;

/// The telegraph cap (share of the snorkel's flank) a data set's snorkel rule sets in
/// `limit`; `None` with no rule (stock, GWX as shipped: the diesels' full power,
/// twoteam/diving_spec_two_team.md 6.2 (A)).
pub fn snorkel_cap(limit: crate::tuning::SnorkelLimit) -> Option<f64> {
    use crate::tuning::SnorkelLimit as L;
    match limit {
        L::Free => None,
        L::Calm => Some(SNORKEL_RULE_SHARE),
        L::Slow => Some(SNORKEL_WIND_SHARE),
        L::Closed => Some(SNORKEL_CLOSED_SHARE),
    }
}

/// A margin below the class's periscope or snorkel depth (m) within which the radio still
/// works (`Depths::radio_depth`), and the snorkel works on a boat whose snorkel head we do
/// not find (`SubmarineParams::snorkel_line`). *Ours* (review item 4; not the rule,
/// twoteam/answers_round9_boat.md confB DIV 6.1 (A)).
pub const SNORKEL_DEPTH_MARGIN: f64 = 1.5;

/// Whether a crash dive may be ordered at keel depth `keel`: not from the data's
/// `CrashDepth`, the crash dive's target, or deeper (the observer, 2026-12-13: "the game
/// won't start a crash dive if she's already deeper"; twoteam/diving_spec_two_team.md 1.2
/// (A): ignored at or below it).
pub fn crash_allowed(depths: &super::params::Depths, keel: f64) -> bool {
    keel < depths.crash
}

/// The keel depth (the depth gauge's datum) a crash dive settles at: the data's
/// `CrashDepth` itself (the observer, 2026-12-13: a stock crash dive goes all the way to the
/// ordered 70 m on the gauge and settles there, slowing as she nears it), no shallower
/// than 10 m below periscope depth (odd data).
pub fn crash_level(depths: &super::params::Depths) -> f64 {
    depths.crash.max(depths.periscope + 10.0).min(depths.max)
}

/// Rigged for silent running, the crew pumps its trim water anyway once the boat sinks this
/// far past the ordered depth (m; only with the extra `crew_trim_compensation`; tunable
/// `physics.crew_trim_silent_slip`). *Guess.*
pub const SILENT_PUMP_SLIP: f64 = 20.0;

/// A data set's silent-running creep (`Tuning::silent_depth_creep`; OAE): rigged for
/// silent running with the keel deeper than `Tuning::silent_creep_depth` the ordered depth
/// itself grows every second, by this much (m/s, *reference*: 9 m an hour) at up to
/// [`CREEP_SLOW_SPEED`] ...
pub const CREEP_SLOW_RATE: f64 = 0.0025;
/// ... by this (m/s, *reference*: 3.6 m an hour) at up to [`CREEP_SPEED`] ...
pub const CREEP_RATE: f64 = 0.001;
/// ... (m/s, 1.8 kt, *reference*) ...
pub const CREEP_SLOW_SPEED: f64 = 1.8 * KNOT;
/// ... (m/s, 3.3 kt, *reference*; faster, nothing) ...
pub const CREEP_SPEED: f64 = 3.3 * KNOT;
/// ... no deeper than this (m, *reference*).
pub const CREEP_MAX_DEPTH: f64 = 300.0;
/// The keel depth (m) below which the creep acts when a profile does not name it
/// (`[DIVING] SilentCreepDepth`; *reference*, OAE's value).
pub const CREEP_DEPTH: f64 = 100.0;

/// The creep's step a second (m/s) at speed `speed` (m/s): [`CREEP_SLOW_RATE`],
/// [`CREEP_RATE`] or nothing.
pub fn creep_rate(speed: f64) -> f64 {
    let u = speed.abs();
    if u <= CREEP_SLOW_SPEED {
        CREEP_SLOW_RATE
    } else if u <= CREEP_SPEED {
        CREEP_RATE
    } else {
        0.0
    }
}

/// The boat's vertical constants.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertical {
    /// Reserve buoyancy (kg).
    pub reserve: f64,
    /// Submerged mass (kg).
    pub mass: f64,
    /// Hull length and beam (m) for the cross-flow drift.
    pub length: f64,
    pub beam: f64,
}

impl Vertical {
    /// From the surfaced and submerged masses (falls back to [`RESERVE_SHARE`]).
    pub fn new(surfaced_mass: f64, submerged_mass: f64, length: f64, beam: f64) -> Self {
        let reserve = if submerged_mass > surfaced_mass {
            submerged_mass - surfaced_mass
        } else {
            surfaced_mass * RESERVE_SHARE
        };
        Self {
            reserve,
            mass: surfaced_mass + reserve,
            length: length.max(1.0),
            beam: beam.max(0.5),
        }
    }

    /// The dive tank's volume (kg; [`DIVE_TANK_SHARE`] of the reserve).
    pub fn dive_tank_volume(&self) -> f64 {
        DIVE_TANK_SHARE * self.reserve
    }

    /// The dive tank's swing (kg): full she is heavy by this, empty light by as much
    /// (half its volume).
    pub fn negative_weight(&self) -> f64 {
        0.5 * self.dive_tank_volume()
    }
}

/// Where a level boat whose `.sim` mass is her surfaced displacement floats with the main
/// tanks `flood` full (m below her surfaced trim, the gauge's datum the surfaced draught):
/// the band's buoyancy carries the ballast's share, `flood · (T_sub − T_surf)`
/// (twoteam/diving_spec_two_team.md 1.5, 4.1 (A), round 6).
pub fn float_depth(flood: f64, surfaced: f64, submerged: f64) -> f64 {
    flood.clamp(0.0, 1.0) * (submerged - surfaced).max(0.0)
}

/// The pumps' rate on the dive tank at keel depth `keel` (kg/s): [`DIVE_PUMP_RATE`]`·max(0,
/// 1 − d/d_pump)` (twoteam/diving_spec_two_team.md 2.6 (A)).
pub fn dive_pump_rate(keel: f64) -> f64 {
    DIVE_PUMP_RATE * (1.0 - keel.max(0.0) / PUMP_DEPTH).max(0.0)
}

/// The crew's trim pumps at reference depth `depth` (kg/s; only with the extra
/// `crew_trim_compensation`): [`PUMP_RATE`]`·max(0, 1 − d/d_pump)`.
pub fn pump_rate(depth: f64) -> f64 {
    PUMP_RATE * (1.0 - depth.max(0.0) / PUMP_DEPTH).max(0.0)
}

/// A screw's blade reach (m) where the boat's model gives none
/// (`SubmarineParams::screw_radius`): about a VIIC's (her screws are about 1.6 m across).
/// *Guess.*
pub const SCREW_COVER: f64 = 1.0;
/// The force across one pair of planes (N, along the plane's normal, + = up on a level
/// plane): the cross-flow `cross` (m/s) times one plus it, times the `.sim`'s plane `drag`
/// times the boat's mass `mass` (kg; twoteam/diving_spec_two_team.md 3.1 (A), round 4).
pub fn plane_force(cross: f64, drag: f64, mass: f64) -> f64 {
    cross * (1.0 + cross.abs()) * drag * mass
}

/// The water's flow across a plane at `angle` (rad, + = rise, leading edge up) on a hull
/// moving ahead at `u` (m/s) with the hull's normal speed `normal` at the plane (m/s, + =
/// up in the hull's frame: her sinking or rising and pitching together): `u·sin δ −
/// v·cos δ` (m/s; + pushes the plane up).
pub fn cross_flow(u: f64, normal: f64, angle: f64) -> f64 {
    u * angle.sin() - normal * angle.cos()
}

/// The hull's resistance at one section to its normal speed `v` (m/s) with the coefficient
/// `coeff` (the `.sim`'s `drag` `UD` line, blended by the section's depth) over a section
/// of `mass` (kg): `−c·m·v·(1 + |v|)` (N; twoteam/diving_spec_two_team.md 9.4 (A)).
pub fn section_resistance(v: f64, coeff: f64, mass: f64) -> f64 {
    -coeff * mass * v * (1.0 + v.abs())
}

/// A hull section's share of its surfaced and submerged values at the section's own keel
/// depth `d` (m) between the surfaced draught `surfaced` and the submerged `submerged`:
/// `(wet, under)`: `wet` rises from [`OUT_OF_WATER_SHARE`] out of the water to 1 at the
/// surfaced draught, `under` from 0 there to 1 at the submerged draught
/// (twoteam/diving_spec_two_team.md 4.1, 9.4 (A), round 4).
pub fn section_band(d: f64, surfaced: f64, submerged: f64) -> (f64, f64) {
    let wet = if surfaced > 0.0 {
        (d / surfaced).clamp(OUT_OF_WATER_SHARE, 1.0)
    } else if d > 0.0 {
        1.0
    } else {
        OUT_OF_WATER_SHARE
    };
    let span = submerged - surfaced;
    let under = if span > 0.0 {
        ((d - surfaced) / span).clamp(0.0, 1.0)
    } else if d > surfaced {
        1.0
    } else {
        0.0
    };
    (wet, under)
}

/// One of the hull's six sections: its place along the hull (m forward of the centre of
/// gravity) and its share of the buoyancy and resistance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullSection {
    pub place: f64,
    pub share: f64,
}

/// The six sections of a hull of `length` (m) whose forward three carry `forward` of the
/// buoyancy and resistance: at a half one at 3/8 of the length forward, two side by side at
/// 1/8 forward, two at 1/8 aft and one at 3/8 aft, each forward one with a third of
/// `forward`, each after one a third of the rest; for another share the forward places are
/// scaled by twice the after share and the after ones by twice the forward share, so the
/// shares balance about the centre of gravity, which lies at `forward` of the length from
/// its aft end: the sections sit a quarter and three quarters of the way from it to each
/// end (twoteam/diving_spec_two_team.md 4.1 (A), rounds 6 and 7; `length` the hull part's
/// box, [`SubmarineParams::section_length`]). The two side by side count alike here (the
/// hull does not roll in this model).
pub fn hull_sections(length: f64, forward: f64) -> [HullSection; HULL_SECTIONS] {
    let f = forward.clamp(0.05, 0.95);
    let a = 1.0 - f;
    let (ahead, astern) = (2.0 * a * length, 2.0 * f * length);
    let fore = |place: f64| HullSection {
        place: place * ahead,
        share: f / 3.0,
    };
    let aft = |place: f64| HullSection {
        place: -place * astern,
        share: a / 3.0,
    };
    [
        fore(0.375),
        fore(0.125),
        fore(0.125),
        aft(0.125),
        aft(0.125),
        aft(0.375),
    ]
}

/// The whole hull's buoyancy (kg) at a keel depth `d` (m) by the band: from nothing out of
/// the water in a straight line to the surfaced displacement `surfaced_disp` at the surfaced
/// draught `surfaced`, then to the submerged displacement `submerged_disp` at the submerged
/// draught `submerged`, and that deeper (twoteam/diving_spec_two_team.md 4.1 (A), round 6).
/// A section carries its share of it at its own keel depth.
pub fn band_buoyancy(
    d: f64,
    surfaced: f64,
    submerged: f64,
    surfaced_disp: f64,
    submerged_disp: f64,
) -> f64 {
    if d <= 0.0 {
        0.0
    } else if d < surfaced {
        surfaced_disp * d / surfaced.max(1e-6)
    } else if d < submerged {
        surfaced_disp + (submerged_disp - surfaced_disp) * (d - surfaced) / (submerged - surfaced)
    } else {
        submerged_disp
    }
}

/// A section as the hull lies now ([`sections_at`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SectionAt {
    pub place: f64,
    pub share: f64,
    /// Its keel depth below the calm sea (m, the gauge's datum).
    pub keel: f64,
    /// [`section_band`]'s `(wet, under)` there.
    pub wet: f64,
    pub under: f64,
    /// Height above the centre of gravity (m, + = up) where its buoyancy and resistance act:
    /// the middle of its immersed part, at most half the submerged draught above the keel
    /// (twoteam/diving_spec_two_team.md 3.3, 4.1, 9.4 (A), round 6).
    pub height: f64,
    /// Its buoyancy (kg-equivalent, up).
    pub buoyancy: f64,
}

/// The centre of gravity's height above the keel (m): the `.sim`'s `gc_height`, else half the
/// surfaced draught.
pub fn gc_height(p: &SubmarineParams) -> f64 {
    if p.ship.gc_height > 0.0 {
        p.ship.gc_height
    } else {
        0.5 * p.surfaced_draught()
    }
}

/// The six sections of boat `p` with her reference point at depth `depth` (m) and pitched
/// `pitch` (rad, + = bow up): each section's keel depth is the centre of gravity's depth
/// (the gauge less `gc_height`) plus `gc_height`·cos θ less its place times sin θ
/// (twoteam/diving_spec_two_team.md 4.1 (A), round 6: one datum for the gauge and the band,
/// the surfaced draught, which the data sets as [`Depths::keel`](super::Depths::keel) too;
/// the sea's own motion is not counted, A?).
pub fn sections_at(p: &SubmarineParams, depth: f64, pitch: f64) -> [SectionAt; HULL_SECTIONS] {
    let (surfaced, submerged) = (p.surfaced_draught(), p.submerged_depth());
    let (sd, md) = (p.surfaced_displacement(), p.submerged_displacement());
    let gc = gc_height(p);
    let cg = depth + surfaced - gc;
    let (sin, cos) = pitch.sin_cos();
    hull_sections(p.section_length(), p.forward_share()).map(|s| {
        let keel = cg + gc * cos - s.place * sin;
        let (wet, under) = section_band(keel, surfaced, submerged);
        SectionAt {
            place: s.place,
            share: s.share,
            keel,
            wet,
            under,
            height: 0.5 * keel.clamp(0.0, submerged) - gc,
            buoyancy: s.share * band_buoyancy(keel, surfaced, submerged, sd, md),
        }
    })
}

/// The hull's share of the submerged resistance ahead (0..1) with her reference point at
/// `depth` (m) and pitched `pitch` (rad): the sections' `under` by their shares
/// (twoteam/diving_spec_two_team.md 4.1 (A)).
pub fn submerged_share(p: &SubmarineParams, depth: f64, pitch: f64) -> f64 {
    sections_at(p, depth, pitch)
        .iter()
        .map(|s| s.share * s.under)
        .sum()
}

/// The coefficients `k` of the resistance ahead `k·u·(1 + u)` (N per (m/s)²), surfaced and
/// submerged: the plant's power over `(V + 1)·V²` (the diesels', the motors'), or where an
/// engine's power or top speed is 0 the `.sim`'s `FR` line times the boat's mass
/// (twoteam/diving_spec_two_team.md 4.1, 9.4 (A), round 6). With neither (hand-built test
/// boats; no set's boat lacks both), the hull that reaches its top speed in about
/// [`model::DEFAULT_T90`] as a ship without power data does (*ours*).
pub fn ahead_coefficients(p: &SubmarineParams) -> [f64; 2] {
    let law = |plant: &super::Propulsion, fr: f64| {
        let (power, top) = (plant.power, plant.max_speed);
        if power > 0.0 && top > 0.0 {
            power / ((top + 1.0) * top * top)
        } else if fr > 0.0 {
            fr * p.ship.mass
        } else {
            model::SpeedDynamics::new(plant, p.ship.mass).kappa * p.ship.mass
        }
    };
    let diesels = super::Propulsion {
        max_speed: p.ship.max_speed(),
        ..p.ship.propulsion
    };
    [
        law(&diesels, p.ship.drag_surfaced.fr),
        law(&p.electric, p.ship.drag_submerged.fr),
    ]
}

/// The power (W) of the plant whose top speed is `top` (m/s) and whose coefficient is `k`
/// ([`ahead_coefficients`]): the data's `power`, or where it is 0 the power that holds `top`
/// against `k` (`k·(1 + top)·top²`; *ours*, for hand-built boats).
pub fn plant_power(power: f64, top: f64, k: f64) -> f64 {
    if power > 0.0 {
        power
    } else {
        k * (1.0 + top) * top * top
    }
}

/// A section's coefficient of the resistance ahead (N per (m/s)²): its share of the surfaced
/// coefficient passing to the submerged one through the band ([`section_band`]).
pub fn section_ahead(s: &SectionAt, k: [f64; 2]) -> f64 {
    (k[0] + (k[1] - k[0]) * s.under) * s.wet * s.share
}

/// A section's resistance (N, against `v`) cut so that within one step `dt` it at most stops
/// the section's own motion `v` (m/s) for its mass `mass` (kg): `min(|f|, m·|v|/dt)`
/// (twoteam/diving_spec_two_team.md 9.4 (A), round 6: no step overshoots).
pub fn no_overshoot(f: f64, v: f64, mass: f64, dt: f64) -> f64 {
    let most = mass * v.abs() / dt;
    f.clamp(-most, most)
}

/// The hull's moving mass (kg): the `.sim`'s mass and all the water in her tanks and flooded
/// compartments, `water` (kg), no added mass of the sea (twoteam/diving_spec_two_team.md 9.5
/// (A), round 6).
pub fn moving_mass(p: &SubmarineParams, water: f64) -> f64 {
    (p.ship.mass + water).max(1.0)
}

/// The pitch inertia (kg·m²) of a hull of `mass` (kg), `length` and submerged draught
/// `draught` (m): `m·(L² + T²) / 12`, a solid block (twoteam/diving_spec_two_team.md 9.5
/// (A), round 6).
pub fn pitch_inertia(mass: f64, length: f64, draught: f64) -> f64 {
    mass * (length * length + draught * draught) / 12.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stock-valued VIIC's hull (`.sim` as read: 761 / 865 long tons, 4.8 / 6.4 m,
    /// `gc_height` 2.4, `fr_ratio` 0.5, `mass` 0; cfg length 67.4).
    fn viic_params() -> SubmarineParams {
        let mut p = SubmarineParams::default();
        p.ship.hull.length = 67.4;
        p.ship.hull.draught = 4.8;
        p.ship.gc_height = 2.4;
        p.ship.mass = 761.0 * super::super::params::LONG_TON;
        p.surfaced_mass = p.ship.mass;
        p.submerged_mass = 865.0 * super::super::params::LONG_TON;
        p.sim_surfaced_draught = 4.8;
        p.submerged_draught = 6.4;
        p.fr_ratio = 0.5;
        p.depths.keel = 4.8;
        p
    }

    /// The trim tanks (*reference*): a tenth of the reserve between them, split by the
    /// forward share, four tenths of each side's length out; balanced at a half, bow heavy
    /// above it; a weight forward pushes the bow down.
    #[test]
    fn trim_tanks_sit_by_the_forward_share() {
        let [fore, aft] = trim_tanks(104_000.0, 0.5, 67.4);
        assert!((fore.capacity - 5_200.0).abs() < 1e-9 && (aft.capacity - 5_200.0).abs() < 1e-9);
        assert!((fore.place - 13.48).abs() < 1e-9 && (aft.place + 13.48).abs() < 1e-9);
        assert!(trim_tank_moment(104_000.0, 0.5, 67.4).abs() < 1e-9);
        let m = trim_tank_moment(104_000.0, 0.55, 67.4);
        assert!((m - 0.02 * 104_000.0 * 67.4 * 0.1).abs() < 1e-6, "{m}");
        assert!(weight_moment(m, 0.0) < 0.0);
        assert!(weight_moment(-m, 0.1) > 0.0);
    }

    #[test]
    fn floats_on_the_band() {
        let p = viic_params();
        let sum =
            |depth: f64| -> f64 { sections_at(&p, depth, 0.0).iter().map(|s| s.buoyancy).sum() };
        // At rest she floats with the gauge at her surfaced draught, the reference point at 0.
        assert!((sum(0.0) - p.ship.mass).abs() < 1.0);
        // The main ballast's share is carried a share of the way down the band.
        for f in [0.25, 0.5, 0.9] {
            let d = float_depth(f, 4.8, 6.4);
            assert!(
                (sum(d) - (p.ship.mass + f * p.reserve())).abs() < 1.0,
                "{f}"
            );
        }
        assert!((sum(10.0) - p.submerged_displacement()).abs() < 1e-6);
        // The sections balance about the centre of gravity, forward and aft alike.
        for fr in [0.5, 0.45, 0.6] {
            let h = hull_sections(67.4, fr);
            let m: f64 = h.iter().map(|s| s.place * s.share).sum();
            let total: f64 = h.iter().map(|s| s.share).sum();
            assert!(m.abs() < 1e-9 && (total - 1.0).abs() < 1e-12, "{fr}");
        }
        assert_eq!(hull_sections(67.4, 0.5)[0].place, 0.375 * 67.4);
        // A stern lifted near the surface loses its share: the moment rights her.
        let lifted = sections_at(&p, 0.5, -5.0 * DEG);
        let moment: f64 = lifted
            .iter()
            .map(|s| s.buoyancy * (s.place * (-5.0 * DEG).cos() - s.height * (-5.0 * DEG).sin()))
            .sum();
        assert!(moment > 0.0, "{moment}");
        // Mass and inertia: 865 long tons, about 380 m² times it.
        let m = moving_mass(&p, p.reserve());
        assert!((m - 878.9e3).abs() < 1.0e3, "{m}");
        assert!((pitch_inertia(m, 67.4, 6.4) / m - 382.0).abs() < 2.0);
        // The resistance ahead: the diesels' power to 17 kt, the motors' to 7.6 kt.
        let mut q = p.clone();
        q.ship.propulsion.power = 3200.0 * super::super::params::HORSEPOWER;
        q.ship.propulsion.max_speed = 17.0 * KNOT;
        q.electric.power = 750.0 * super::super::params::HORSEPOWER;
        q.electric.max_speed = 7.6 * KNOT;
        let [ks, km] = ahead_coefficients(&q);
        let v = 17.0 * KNOT;
        assert!((ks * v * v * (1.0 + v) - q.ship.propulsion.power).abs() < 1.0);
        assert!((km / ks - 2.33).abs() < 0.05, "{}", km / ks);
        assert_eq!(no_overshoot(-500.0, 1.0, 10.0, 0.05), -200.0);
    }

    #[test]
    fn plane_laws() {
        // The bow planes: full dive at 4 m to go with no vertical speed, level sinking at a
        // sixteenth of the error a second, rise when sinking faster (spec 3.2).
        assert_eq!(bow_plane_share(4.0, 0.0), -1.0);
        assert!(bow_plane_share(20.0, -1.25).abs() < 1e-12);
        assert!(bow_plane_share(20.0, -1.5) > 0.0);
        assert_eq!(bow_plane_share(-30.0, 0.0), 1.0);
        // The stern planes: 14° ordered at 20 m or more, in proportion below; full at
        // about 4.3° off with the hull still, eased by the pitch rate (3.3, round 4).
        assert_eq!(ordered_pitch(40.0), -ORDERED_PITCH);
        assert!((ordered_pitch(-10.0) - 0.5 * ORDERED_PITCH).abs() < 1e-12);
        assert_eq!(stern_plane_share(-ORDERED_PITCH, 0.0, 0.0), -1.0);
        assert!(stern_plane_share(-4.0 * DEG, 0.0, 0.0) > -1.0);
        assert_eq!(stern_plane_share(-4.4 * DEG, 0.0, 0.0), -1.0);
        // Turning towards the angle at 1°/s takes off as much as 7½° of gap adds.
        let eased = stern_plane_share(-7.5 * DEG, 0.0, -DEG);
        assert!(eased.abs() < 0.01, "{eased}");
    }

    #[test]
    fn forces_of_planes_and_hull() {
        // A VIIC's pair (`drag` 0.025, mass 761 t) at 30° and 7.6 kt: about 110 kN.
        let u = 7.6 * KNOT;
        let f = plane_force(cross_flow(u, 0.0, 30.0 * DEG), 0.025, 761.0e3);
        assert!((100.0e3..120.0e3).contains(&f), "{f}");
        // Rising at the plane takes off the cross-flow; astern the sense reverses.
        assert!(cross_flow(u, 0.5, 30.0 * DEG) < cross_flow(u, 0.0, 30.0 * DEG));
        assert!(cross_flow(-u, 0.0, 30.0 * DEG) < 0.0);
        // The up-and-down resistance against the motion, `v·(1 + |v|)`.
        assert_eq!(section_resistance(1.0, 0.15, 1000.0), -300.0);
        assert_eq!(section_resistance(-1.0, 0.15, 1000.0), 300.0);
        // The band: out of the water a small share, the surfaced value at the surfaced
        // draught, the submerged one at the submerged draught.
        assert_eq!(section_band(-1.0, 4.8, 6.4), (OUT_OF_WATER_SHARE, 0.0));
        assert_eq!(section_band(4.8, 4.8, 6.4), (1.0, 0.0));
        assert!((section_band(5.6, 4.8, 6.4).1 - 0.5).abs() < 1e-12);
        assert_eq!(section_band(8.0, 4.8, 6.4), (1.0, 1.0));
        let p = viic_params();
        assert!((submerged_share(&p, 0.8, 0.0) - 0.5).abs() < 1e-12);
    }

    #[test]
    fn blowing_by_pressure() {
        // Ordinary 12 atm: about 700 l/s near the surface, 500 at 10 m, 300 at 20 m.
        assert!((air_blow_rate(ORDINARY_BLOW_PRESSURE, 5.0) - 700.0).abs() < 15.0);
        assert!((air_blow_rate(ORDINARY_BLOW_PRESSURE, 10.0) - 500.0).abs() < 15.0);
        assert!((air_blow_rate(ORDINARY_BLOW_PRESSURE, 20.0) - 300.0).abs() < 15.0);
        // A full store at 60 m: about 2 900 l/s; nothing below the sea's pressure.
        let deep = air_blow_rate(AIR_STORE_PRESSURE, 60.0);
        assert!((2800.0..3000.0).contains(&deep), "{deep}");
        assert_eq!(air_blow_rate(5.0, 60.0), 0.0);
        // The whole main ballast: about 196 atm at 80 m, 22 at the surface, 44 at 10 m
        // (5.3, round 4).
        let r = 104.0e3;
        let atm = |keel: f64| air_cost(r, keel, r) * AIR_STORE_PRESSURE;
        assert!((atm(80.0) - 196.0).abs() < 1.0, "{}", atm(80.0));
        assert!((atm(0.0) - 22.4).abs() < 0.5, "{}", atm(0.0));
        assert!((atm(10.0) - 44.0).abs() < 1.0, "{}", atm(10.0));
        // The exhaust: 600 l/s a screw at full over the sea pressure, none from 10.3 m.
        assert!((exhaust_rate(2.0, 0.0) - 1200.0).abs() < 1e-9);
        assert!((exhaust_rate(2.0, 4.0) - 864.0).abs() < 1.0);
        assert_eq!(exhaust_rate(2.0, 10.3), 0.0);
        assert_eq!(exhaust_rate(0.0, 0.0), 0.0);
        // The dive tank: a tenth of the reserve, a twentieth either side of the trim.
        let v = Vertical::new(769.0e3, 873.0e3, 67.1, 6.2);
        assert!((v.negative_weight() - 0.05 * v.reserve).abs() < 1e-9);
    }

    #[test]
    fn creep_by_speed() {
        assert_eq!(creep_rate(1.0 * KNOT), CREEP_SLOW_RATE);
        assert_eq!(creep_rate(3.0 * KNOT), CREEP_RATE);
        assert_eq!(creep_rate(4.0 * KNOT), 0.0);
        // An hour's creep: 9 m at 1.5 kn, 3.6 m at 2.5 kn, astern alike.
        assert!((creep_rate(1.5 * KNOT) * 3600.0 - 9.0).abs() < 1e-9);
        assert!((creep_rate(2.5 * KNOT) * 3600.0 - 3.6).abs() < 1e-9);
        assert!((creep_rate(-1.5 * KNOT) * 3600.0 - 9.0).abs() < 1e-9);
    }
}
