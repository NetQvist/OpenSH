//! Damage tuning constants and the depth-charge damage laws (part of [`super`]; numbers and
//! what is a guess: `documentation/simulation/damage.md`).

use super::*;

/// Flooded share of the reserve buoyancy above which a boat rigged for silent running
/// pumps anyway (the crew would rather be heard than sink). *Guess.*
pub const SILENT_PUMP_LIMIT: f64 = 0.25;
/// Seepage into a whole boat rigged for silent running at the seepage depth (m³/s), for
/// data sets that have it (`tuning::SilentSeepage`; OAE's profile). *Guess*: the documents
/// only say the boat sinks "very slowly".
pub const SILENT_SEEPAGE_RATE: f64 = 0.0002;
/// Charge of the stock torpedo warhead (`amun_Torpedo.Detonating.impulse`, `.sim`); the
/// reference for all damage constants below.
pub const REFERENCE_CHARGE: f64 = 2000.0;
/// The data's damage scale against the damage model's charge: the torpedo's effect on the
/// `AmmoDamageInfo` scale (*data*, `Torpedo.zon`) is one [`REFERENCE_CHARGE`]. Shells,
/// mines and depth charges come in as effects and are converted with it; read per data
/// set at load (`keel::equip_units`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EffectScale {
    /// The torpedo's mean effect (stock and OAE 150, GWX 134.5).
    pub torpedo_effect: f64,
    /// The torpedo record's reach (*data*, `Torpedo.zon` `AmmoDamageInfo` `MinRadius`,
    /// `MaxRadius`, `AP`): how a warhead's blast reaches a boat's rooms ([`boat_blast`]).
    pub torpedo_reach: flotation::Reach,
}

impl Default for EffectScale {
    /// The stock torpedo record ([`crate::guns::data::TORPEDO_EFFECT`],
    /// [`flotation::Reach::default`]).
    fn default() -> Self {
        Self {
            torpedo_effect: crate::guns::data::TORPEDO_EFFECT,
            torpedo_reach: flotation::Reach::default(),
        }
    }
}

impl EffectScale {
    /// Reads the set's torpedo record; the stock value without one (logged).
    pub fn load(vfs: &opensh_vfs::Vfs) -> Self {
        let torpedo_reach = flotation::Reach::load(vfs);
        match crate::guns::data::load_torpedo_effect(vfs) {
            Some(e) if e.is_finite() && e > 0.0 => Self {
                torpedo_effect: e,
                torpedo_reach,
            },
            _ => {
                tracing::warn!("no torpedo damage record; the stock torpedo effect used");
                Self {
                    torpedo_reach,
                    ..Self::default()
                }
            }
        }
    }

    /// An effect as a charge (damage-model units).
    pub fn charge(&self, effect: f64) -> f64 {
        effect * REFERENCE_CHARGE / self.torpedo_effect
    }

    /// A charge as an effect (`AmmoDamageInfo` units).
    pub fn effect(&self, charge: f64) -> f64 {
        charge * self.torpedo_effect / REFERENCE_CHARGE
    }
}

/// Charge for a `TorpedoHit` with neither a matching `Explosion` event in the same tick nor
/// a torpedo class impulse.
pub const DEFAULT_TORPEDO_CHARGE: f64 = REFERENCE_CHARGE;
/// Within this distance of the hull an explosion acts with full strength (metres).
pub const CONTACT_RADIUS: f64 = 5.0;
/// Effective charges below this do nothing (absorbed by plating and frames).
pub const MIN_EFFECT: f64 = 20.0;
/// Structural hit points (charge units, [`super::ship_points`] turns them into hull points)
/// of surface ships whose data has no hull record, per (displacement in tonnes)^(2/3),
/// i.e. per hull surface. Guess calibrated to history (`notes/history/sinking.md`: about
/// half of the ships hit once sank, nearly all hit twice did): one reference charge spends
/// ships up to about 6100 t, two up to about 17 000 t (a loaded 6000–8000 GRT freighter),
/// three up to about 32 000 t. A ship with a `.zon` hull record has its `Hit_Points` × 4.
pub(super) const HIT_POINTS_PER_SURFACE: f64 = 6.0;
/// Armoured hulls (cruisers, carriers, battleships: `UnitType` 6–11) have this many times
/// the hit points. *Guess* (history: battleships took three to five torpedoes and capsized
/// rather than broke, `documentation/simulation/physics-review-ships.md`).
pub(super) const ARMOUR_FACTOR: f64 = 2.0;
/// The same for submarines whose data gives no hull record (guess, calibrated to history:
/// a Type VIIC has about 1000, so one depth charge within about 5 m breaks it, as only
/// charges exploding within about 3–6 m did (`notes/history/asw.md`)). A boat whose data is
/// loaded takes her `.zon` `Hit_Points` × [`HULL_POINT_HIT_POINTS`].
pub(super) const HIT_POINTS_PER_SURFACE_SUBMARINE: f64 = 12.0;
/// Length of a ship's hull a contact explosion opens, per cube root of the charge (m).
pub(super) const BREACH_LENGTH_PER_CBRT: f64 = 1.6;
/// Breaches only from explosions below this height above the sea (m).
pub(super) const BREACH_MAX_HEIGHT: f64 = 1.0;
/// Share of a surface hull compartment's volume that water can fill (boats: each room's
/// `Flotability` share of the reserve, [`boat_capacities`]).
pub(super) const PERMEABILITY: f64 = 0.85;
/// A lost boat whose flood water is at least this share of her reserve went down "by
/// flooding" ([`DamageState::lost_by_flooding`]); short of it the hull alone was lost.
/// *Ours*: the water as heavy as half the main ballast.
pub const FLOOD_LOSS_SHARE: f64 = 0.5;
/// Chance that a contact hit sets off a magazine, boiler or cargo and breaks the hull for a
/// unit whose data has no critical zone (`Zones.cfg` `Critical Chance`: 0.05 on the keels,
/// engine rooms, fuel and ammunition bunkers of the stock set); a unit with such zones
/// takes the chance of the one the hit struck ([`critical_chance`]).
pub const CRITICAL_CHANCE: f64 = 0.05;

/// The chance that a hit at the mission-frame `position` on `unit` breaks her hull
/// (a critical hit: magazine, boiler, keel): the `Critical Chance` of the `Critical=Yes`
/// zones (*data*, `Zones.cfg`) within [`CONTACT_RADIUS`] of it, 0 if it struck none; a
/// unit whose data has no critical zone keeps [`CRITICAL_CHANCE`].
pub fn critical_chance(state: &SimState, unit: UnitId, position: DVec3) -> f64 {
    crate::fire::critical_chance_near(state, unit, position, CONTACT_RADIUS)
        .unwrap_or(CRITICAL_CHANCE)
}
/// A broken boat hull fills each compartment in this time (s; guess).
pub(super) const BROKEN_FILL_TIME: f64 = 180.0;
/// Sea water density (t/m³).
pub(super) const SEA_WATER: f64 = 1.025;
/// Founder phase: base and per-tonne duration (s), clamped to [60, 600] s.
pub(super) const FOUNDER_BASE: f64 = 60.0;
pub(super) const FOUNDER_PER_TONNE: f64 = 0.02;
/// A ship broken without hull halves (`Sinking::broken`): she settles to deck awash in
/// [`BREAK_BASE`] + [`BREAK_SPREAD`] × a seeded share seconds (s; guess, history: one to five
/// minutes for a broken hull to go under), trimmed by her heavier end to
/// [`BREAK_TRIM`].0 + .1 × a seeded share degrees (guess).
pub(super) const BREAK_BASE: f64 = 30.0;
/// See [`BREAK_BASE`].
pub(super) const BREAK_SPREAD: f64 = 30.0;
/// See [`BREAK_BASE`] (degrees).
pub(super) const BREAK_TRIM: (f64, f64) = (25.0, 20.0);
/// Plunge: vertical acceleration (m/s²) and terminal sinking speed (m/s).
pub(super) const PLUNGE_ACCELERATION: f64 = 0.15;
pub(super) const PLUNGE_SPEED: f64 = 3.0;
/// Depth where a wreck comes to rest where the sea floor is unknown (no `seabed` source,
/// or none under the wreck) (m): where a sunk ship stops and is gone. With a known floor
/// the wreck rests with its keel on it. twoteam/behaviour_spec_two_team.md 7.6 (A): 500 m.
pub const WRECK_REST_DEPTH: f64 = 500.0;
/// Time constant of a wreck losing its way (s).
pub(super) const WRECK_SPEED_DECAY: f64 = 30.0;

/// Charge units per zone hit point (`Zones.cfg` `HitPoints`) of a boat compartment or
/// system. *Guess*: a compartment (200) is destroyed by 500, one depth charge within about
/// 7 m of it.
pub const ZONE_HP_SCALE: f64 = 2.5;
/// Damage the player's boat takes × this with the realism switch `RealisticVulnerability`
/// (string 2344: "Damage taken by the submarine will be more severe") when the OpenSH extra
/// `realistic_damage_factors` is on ([`vulnerability`]; the default of the tunable
/// `damage.realistic_vulnerability`). In Faithful the switch only counts toward the realism
/// percentage. *Guess*: the data gives no amount (`open-values.md`).
pub const REALISTIC_VULNERABILITY: f64 = 1.5;
/// Time constant in which the crew stops a leak (s), at Normal damage-control efficiency
/// (divided by the repair rate: the team's `crew::efficiency(.., Repair)`, at least
/// [`LOCAL_REPAIR`]; 0 while rigged for silent running): the repair pace, "leaks shrink at
/// the same pace" (twoteam/behaviour_spec_two_team.md 6.15 (A)).
pub const LEAK_REPAIR_TIME: f64 = 150.0;
/// Repair rate of the local crew without a damage-control team, relative to a team at
/// Normal efficiency (manual: crew present repair minor damage on their own). *Guess.*
pub const LOCAL_REPAIR: f64 = 0.5;
/// Leak inflow (m³/s at 50 m) below which the leak counts as stopped (`LeakStopped`).
pub const LEAK_STOPPED: f64 = 1e-5;
/// Ballast pumping rate of an undamaged boat at the surface (m³/s, shown on the damage
/// page; it falls with depth, [`repair::pump_capacity`]): about 25 litres a second,
/// twoteam/diving_spec_two_team.md 2.6 (A).
pub const PUMP_RATE: f64 = 0.025;
/// OpenSH hull hit points per point of the data's damage scale (a weapon's damage effect,
/// a hull's `Hit_Points`). The stock Type VIIC's hull is 250 points (*data*:
/// `ColisionableObject` `Hit_Points`; the observer, 2026-12-12: "a hull of about 250") and
/// OpenSH's size rule gives it about 1000 hit points, so 4. A boat whose data is loaded
/// gets `Hit_Points` × 4 ([`DamageState::set_hull_armour`]; OAE and GWX VIIC 500 → 2000).
pub const HULL_POINT_HIT_POINTS: f64 = 4.0;
/// Hull damage (hit points) a depth charge (or mine) of `effect` (rolled within the record's
/// `MinEF`..`MaxEF`) with the record `damage` does to a boat `distance` m from its hull:
/// `effect` × [`HULL_POINT_HIT_POINTS`] × the blast fall-off [`hull_blast_fall`]
/// (twoteam/diving_spec_two_team.md 8.2 (A), round 4: the whole drawn damage after the
/// fall-off of behaviour_spec_two_team.md 6.5, nothing subtracted; the hull's armour is a bar,
/// [`hull_bar`]). The impulse plays no part (the observer, 2026-12-12: it is only the jolt).
pub fn boat_depth_charge_damage(
    effect: f64,
    damage: &crate::guns::data::AmmoDamage,
    distance: f64,
) -> f64 {
    effect.max(0.0) * HULL_POINT_HIT_POINTS * hull_blast_fall(damage, distance)
}

/// The stretched distance of the blast fall-off at the outer radius: s runs in a straight
/// line from 1 at `MinRadius` to this at `MaxRadius`, so the share there is 1 / 4² = a
/// sixteenth (twoteam/behaviour_spec_two_team.md 6.5 (A), round 5).
pub const BLAST_FALL_STRETCH: f64 = 4.0;

/// Share of a blast's damage at `distance` m from a hull or zone by the record `damage`
/// (twoteam/behaviour_spec_two_team.md 6.5 (A), round 5, "The fall-off curve"): whole within
/// `MinRadius`; between the radii 1 / s², s = 1 + ([`BLAST_FALL_STRETCH`] − 1) × (distance −
/// `MinRadius`) / (`MaxRadius` − `MinRadius`); nothing past `MaxRadius`. The same shape for
/// every record, scaled only by its two radii (stock charge 4.5 / 40 m: 0.92 at 5 m, 0.60 at
/// 8 m, 0.42 at 11 m, 0.19 at 20 m, a sixteenth at 40 m).
pub fn hull_blast_fall(damage: &crate::guns::data::AmmoDamage, distance: f64) -> f64 {
    blast_fall(damage.min_radius, damage.max_radius, distance)
}

/// The blast fall-off of [`hull_blast_fall`] for an inner radius `r0` and an outer radius `r1`
/// (m): whole within `r0`, 1 / s² between them, nothing past `r1`.
pub fn blast_fall(r0: f64, r1: f64, distance: f64) -> f64 {
    let r0 = r0.max(0.0);
    if distance <= r0 {
        return 1.0;
    }
    if r1 <= r0 || distance > r1 {
        return 0.0;
    }
    let s = 1.0 + (BLAST_FALL_STRETCH - 1.0) * (distance - r0) / (r1 - r0);
    1.0 / (s * s)
}

/// Inner radius (m) of the small blast a collision lands as on each hull: whole within it
/// (twoteam/behaviour_spec_two_team.md 6.18 (A; A? the radii: about 1 m and 5 m)).
pub const COLLISION_BLAST_INNER: f64 = 1.0;
/// Outer radius (m) of a collision's small blast: nothing reaches past it (6.18 (A?)).
pub const COLLISION_BLAST_OUTER: f64 = 5.0;

/// The armour piercing value of a cargo blast (`AP`; twoteam/behaviour_spec_two_team.md 6.8
/// (A), round 5: fixed, not from any data file, drawn within the `Penetration Threshold` as
/// any weapon's: 80–120): against a hull of armour below 80 the bar ([`hull_bar`]) is
/// nothing.
pub const CARGO_BLAST_PIERCING: f64 = 100.0;

/// The hull's armour bar (on the data's damage scale) against a blow of armour piercing
/// `piercing` (the weapon's `AP`), with `u` a uniform draw in 0..1: (the hull's armour level
/// − `piercing` × a factor between 1 − and 1 + the `Penetration Threshold`) × `Armor Level
/// Factor` (twoteam/diving_spec_two_team.md 8.2 (A), behaviour_spec_two_team.md 6.5 (A), round
/// 4; `Zones.cfg` `[Global Params]` 4 and 0.2 in all three sets). A blow below it does no
/// hull damage; one that reaches it does its whole damage (a bar, never a subtraction).
pub fn hull_bar(level: f64, piercing: f64, rule: &equipment::Penetration, u: f64) -> f64 {
    let spread = 1.0 + rule.threshold * (2.0 * u.clamp(0.0, 1.0) - 1.0);
    (level - piercing.max(0.0) * spread) * rule.factor
}

/// Charge (damage-model units) a mine's blast of `effect` does to a ship `distance` m from
/// its hull: the effect on the torpedo scale ([`EffectScale::charge`], as
/// shells) with the explosion falloff, nothing beyond `range` (the
/// record's `MaxRadius`, *data*). Depth charges use [`ship_depth_charge_damage`].
pub fn ship_depth_charge_effect(
    scale: &EffectScale,
    effect: f64,
    distance: f64,
    range: f64,
) -> f64 {
    let charge = scale.charge(effect.max(0.0));
    depth_charge_effect(charge, distance, range)
}

/// Charge (damage-model units) a depth charge of `effect` with the record `damage` does to
/// a ship `distance` m from her hull: the effect on the torpedo scale (as
/// [`ship_depth_charge_effect`]) × the blast fall-off [`hull_blast_fall`], the same share as
/// any hull's (twoteam/behaviour_spec_two_team.md 6.5 (A), round 7, "Depth charges on ships":
/// no lesser share, no exception for the ship that dropped it). The hull's armour bar is met
/// by the caller ([`ship_charge_clears`]).
pub fn ship_depth_charge_damage(
    scale: &EffectScale,
    effect: f64,
    damage: &crate::guns::data::AmmoDamage,
    distance: f64,
) -> f64 {
    scale.charge(effect.max(0.0)) * hull_blast_fall(damage, distance)
}

/// Whether a depth charge's blow `effect` × the fall-off at `distance` m clears a ship's hull
/// armour bar (twoteam/behaviour_spec_two_team.md 6.5 (A), round 7): (her hull's `ArmorLevel`
/// − the charge's `AP` × the drawn factor, `u`) × `Armor Level Factor` ([`hull_bar`]); a
/// blow below it does nothing to her hull. `armour` is the row's level × factor (0: no
/// armour data, every blow lands). Stock: a charge 16 m under an `ArmorLevel` 15 hull
/// (bar 60) does 44–59, nothing.
pub fn ship_charge_clears(
    armour: f64,
    rule: &equipment::Penetration,
    effect: f64,
    damage: &crate::guns::data::AmmoDamage,
    distance: f64,
    u: f64,
) -> bool {
    if armour <= 0.0 {
        return true;
    }
    let level = armour / rule.factor.max(1e-9);
    effect.max(0.0) * hull_blast_fall(damage, distance)
        >= hull_bar(level, damage.penetration, rule, u)
}

/// Depth (m) the effective crush depth of a deeper hull never falls below: it is this plus
/// the rest of the hull's own crush depth times the hull's remaining strength
/// (twoteam/diving_spec_two_team.md 8.2 (A); [`crush_limit`]).
pub const CRUSH_FLOOR_DEPTH: f64 = 10.0;

/// The effective crush depth (m) of a hull whose own crush depth is `depth` (`.zon`
/// `CrashDepth`) with `share` (0..1) of its hit points left (*reference*): 10 m plus `share`
/// of the rest, or `share` × `depth` for a hull of 10 m or less. Default 300 m: 210 m from
/// where wear starts at full strength, 108.5 m at half ([`CRUSH_START`]).
pub fn crush_limit(depth: f64, share: f64) -> f64 {
    let share = share.clamp(0.0, 1.0);
    if depth <= CRUSH_FLOOR_DEPTH {
        share * depth.max(0.0)
    } else {
        CRUSH_FLOOR_DEPTH + share * (depth - CRUSH_FLOOR_DEPTH)
    }
}

/// A hull's crush wear (hit points of the data's scale a second) at `depth` (m, its centre
/// of mass) past the start of its effective crush depth `limit` ([`crush_limit`]):
/// `speed` (`.zon` `CrashSpeed`) × (depth − 0.7 × limit) / (0.3 × limit), growing in a
/// straight line with no cap (*reference*); 0 above the start or for a limit of 0.
pub fn crush_wear(speed: f64, limit: f64, depth: f64) -> f64 {
    let start = CRUSH_START * limit;
    if limit <= 0.0 || depth <= start {
        return 0.0;
    }
    speed.max(0.0) * (depth - start) / ((1.0 - CRUSH_START) * limit)
}

/// Share of a zone's crush depth at which it starts to fail (*reference*, [`zone_crush`]).
pub const ZONE_CRUSH_START: f64 = 0.8;

/// A ship zone's crush (share of the zone a second, added to its wreck and to its hole) at
/// `depth` (m, the zone's centre under the sea): with `share` of the hull's hit points left
/// the zone's limit is a = `share` × `crash_depth` (`Zones.cfg` `Crash Depth`, m); past
/// 0.8 a it takes `speed` (the hull's `CrashSpeed`) / the zone's `hit_points` × (depth −
/// 0.8 a) / (0.2 a), growing with no cap (*reference*). 0 for a zone without a crush depth.
pub fn zone_crush(crash_depth: f64, share: f64, speed: f64, hit_points: f64, depth: f64) -> f64 {
    let a = share.clamp(0.0, 1.0) * crash_depth;
    let start = ZONE_CRUSH_START * a;
    if crash_depth <= 0.0 || a <= 0.0 || hit_points <= 0.0 || depth <= start {
        return 0.0;
    }
    speed.max(0.0) / hit_points * (depth - start) / ((1.0 - ZONE_CRUSH_START) * a)
}
/// Share of the effective crush depth at which the hull starts to lose strength, measured at
/// the boat's centre of mass (spec 8.3 (A; A? for the point measured: half the surfaced
/// draught above the keel, *our reading*; the keel instead changes the observed times by
/// about 2 s)).
pub const CRUSH_START: f64 = 0.7;
/// Hull wear at the effective crush depth where the class's `.zon` has no `CrashSpeed`: a
/// share of the hull's hit points a second: the stock VIIC's `CrashSpeed` 2 over her hull
/// object's 250 `Hit_Points` (*data*, standing in).
pub const CRUSH_SPEED_SHARE: f64 = 0.008;
/// Interval of the crush-depth warning event (s).
pub(super) const CRUSH_WARNING_INTERVAL: f64 = 10.0;
