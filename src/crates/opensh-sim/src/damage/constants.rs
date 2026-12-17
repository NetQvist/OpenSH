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
}

impl Default for EffectScale {
    /// The stock torpedo record ([`crate::guns::data::TORPEDO_EFFECT`]).
    fn default() -> Self {
        Self {
            torpedo_effect: crate::guns::data::TORPEDO_EFFECT,
        }
    }
}

impl EffectScale {
    /// Reads the set's torpedo record; the stock value without one (logged).
    pub fn load(vfs: &opensh_vfs::Vfs) -> Self {
        match crate::guns::data::load_torpedo_effect(vfs) {
            Some(e) if e.is_finite() && e > 0.0 => Self { torpedo_effect: e },
            _ => {
                tracing::warn!("no torpedo damage record; the stock torpedo effect used");
                Self::default()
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
/// Structural hit points of surface ships per (displacement in tonnes)^(2/3), i.e. per
/// hull surface. Guess calibrated to history (`notes/history/sinking.md`: about half of
/// the ships hit once sank, nearly all hit twice did): one reference charge breaks ships
/// up to about 6100 t, two up to about 17 000 t (a loaded 6000–8000 GRT freighter), three
/// up to about 32 000 t.
pub(super) const HIT_POINTS_PER_SURFACE: f64 = 6.0;
/// Armoured hulls (cruisers, carriers, battleships: `UnitType` 6–11) have this many times
/// the hit points. *Guess* (history: battleships took three to five torpedoes and capsized
/// rather than broke, `documentation/simulation/physics-review-ships.md`).
pub(super) const ARMOUR_FACTOR: f64 = 2.0;
/// The same for submarines (guess, calibrated to history: a Type VIIC has about 1000, so
/// one depth charge within about 5 m breaks it, as only charges exploding within about
/// 3–6 m did (`notes/history/asw.md`); one torpedo breaks it).
pub(super) const HIT_POINTS_PER_SURFACE_SUBMARINE: f64 = 12.0;
/// Inflow through the breach of one reference charge into a submarine (m³/s), summed over
/// its compartments (*guess*; ships use [`ship::REFERENCE_HOLE`] and Torricelli's law).
pub(super) const REFERENCE_INFLOW: f64 = 6.0;
/// Length of hull a contact explosion opens, per cube root of the charge (m).
pub(super) const BREACH_LENGTH_PER_CBRT: f64 = 1.6;
/// Breaches only from explosions below this height above the sea (m).
pub(super) const BREACH_MAX_HEIGHT: f64 = 1.0;
/// Share of a surface hull compartment's volume that water can fill (boats:
/// [`LOST_COMPARTMENTS`]).
pub(super) const PERMEABILITY: f64 = 0.85;
/// A boat's floodable compartments together hold this many times half her reserve
/// buoyancy: with that many average compartments full she is lost. *Fitted* to the observer,
/// 2026-12-13 (`notes/observed/combat/hazards.md`: lost for good only with two compartments
/// fully flooded; one part-flooded compartment surfaces heavy). Each compartment's share
/// follows its `Flotability` (data).
pub(super) const LOST_COMPARTMENTS: f64 = 2.0;
/// Reserve buoyancy of a surfaced submarine as a share of its displacement.
pub(super) const RESERVE_SUBMARINE: f64 = 0.12;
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
/// Plunge: vertical acceleration (m/s²) and terminal sinking speed (m/s).
pub(super) const PLUNGE_ACCELERATION: f64 = 0.15;
pub(super) const PLUNGE_SPEED: f64 = 3.0;
/// Depth where a wreck comes to rest where the sea floor is unknown (no `seabed` source,
/// or none under the wreck) (m). With a known floor the wreck rests with its keel on it.
pub const WRECK_REST_DEPTH: f64 = 150.0;
/// Time constant of a wreck losing its way (s).
pub(super) const WRECK_SPEED_DECAY: f64 = 30.0;

/// Charge units per zone hit point (`Zones.cfg` `HitPoints`) of a boat compartment or
/// system. *Guess*: a compartment (200) is destroyed by 500, one depth charge within about
/// 7 m of it.
pub const ZONE_HP_SCALE: f64 = 2.5;
/// Damage the player's boat takes × this with the realism switch `RealisticVulnerability`
/// (string 2344: "Damage taken by the submarine will be more severe"; [`vulnerability`]).
/// Off (the Easy and Normal presets) the damage is the one fitted to the observed play at
/// the Normal preset (the shelling runs at 29 %, `notes/observed/crew/repair.md`). *Guess*:
/// the data gives no amount (`open-values.md`).
pub const REALISTIC_VULNERABILITY: f64 = 1.5;
/// Share of a shock's effect (the record's `MinEF`..`MaxEF` × falloff) a compartment takes
/// against its `Zones.cfg` `HitPoints`. *Fitted* to the observer, 2026-12-13
/// (`notes/observed/combat/hazards.md`: the compartment nearest a stock charge at 4–5 m is
/// badly holed, about 170–230 of its 200 points, and floods at nearly the full rate): the
/// stock charge's 170–230 hole it 0.72–0.98, short of destruction, so the team can still
/// stop it; a second close charge wrecks it. No data key relates the two scales.
pub const SHOCK_ZONE_SHARE: f64 = 0.85;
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
/// page; it falls with depth, [`repair::pump_capacity`]). *Guess.*
pub const PUMP_RATE: f64 = 0.05;
/// OpenSH hull hit points per point of the data's damage scale (a weapon's damage effect,
/// a hull's `Hit_Points`). The stock Type VIIC's hull is 250 points (*data*:
/// `ColisionableObject` `Hit_Points`; the observer, 2026-12-12: "a hull of about 250") and
/// OpenSH's size rule gives it about 1000 hit points, so 4. A boat whose data is loaded
/// gets `Hit_Points` × 4 ([`DamageState::set_hull_armour`]; OAE and GWX VIIC 500 → 2000).
pub const HULL_POINT_HIT_POINTS: f64 = 4.0;
/// Where a depth charge's damage on a boat ends, as a share of the way from its
/// full-effect radius (`MinRadius`) to its outer radius (`MaxRadius`): the effect falls
/// linearly from the one to the hull-damage edge `MinRadius + share × (MaxRadius −
/// MinRadius)`. Fitted to the observer, 2026-12-12, on the stock charge (4.5 m and 40 m): at
/// about 8–10 m it barely gets through the plating (two at 8 m leave the boat alive, three
/// finish it), beyond about 11 m nothing (a dozen at 20 m leave it untouched); the same at
/// any depth. This gives 11.0 m on stock; the packs follow from their own radii (OAE
/// `MinRadius` 6–8, `MaxRadius` 40–50: 12.2–15.7 m). Past the edge, out to the outer
/// radius and the charge's `explosion_range`, the blast only jolts the boat
/// (`asw::Detonation`).
pub const DC_DAMAGE_EDGE: f64 = 0.183;

/// Distance (m) beyond which a depth charge with the record `damage` no longer damages a
/// boat's hull ([`DC_DAMAGE_EDGE`]).
pub fn dc_damage_edge(damage: &crate::guns::data::AmmoDamage) -> f64 {
    let r0 = damage.min_radius.max(0.0);
    r0 + DC_DAMAGE_EDGE * (damage.max_radius - r0).max(0.0)
}

/// Hull damage (hit points) a depth charge of `effect` (rolled within the record's
/// `MinEF`..`MaxEF`) with the record `damage` does to a boat `distance` m from its hull:
/// `effect` × [`HULL_POINT_HIT_POINTS`] within `MinRadius`, falling linearly to nothing at
/// [`dc_damage_edge`]. The impulse plays no part (the observer, 2026-12-12: it is only the
/// jolt).
pub fn boat_depth_charge_damage(
    effect: f64,
    damage: &crate::guns::data::AmmoDamage,
    distance: f64,
) -> f64 {
    effect.max(0.0) * HULL_POINT_HIT_POINTS * depth_charge_fall(damage, distance)
}

/// Share of a depth charge's (or mine's) effect at `distance` m: 1 within `MinRadius`,
/// falling linearly to nothing at [`dc_damage_edge`] (the same taper for the hull and each
/// compartment).
pub fn depth_charge_fall(damage: &crate::guns::data::AmmoDamage, distance: f64) -> f64 {
    let r0 = damage.min_radius.max(0.0);
    let edge = dc_damage_edge(damage);
    if distance <= r0 {
        1.0
    } else if edge > r0 {
        ((edge - distance) / (edge - r0)).clamp(0.0, 1.0)
    } else {
        0.0
    }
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
/// [`ship_depth_charge_effect`]) × the record's taper [`depth_charge_fall`], the same law
/// as on a boat (full within `MinRadius`, nothing past [`dc_damage_edge`]: 11.0 m on the
/// stock charge). *Our reading*: the record is the charge's only damage data and names no
/// kind of hull. The torpedo falloff out to `explosion_range` it replaced reached 40 m
/// (a stock charge 12 m off did about 80 % of a corvette's hit points), so an escort
/// running over her own shallow pattern broke herself; under the record she clears it at
/// attack speed, as escorts do in the original.
pub fn ship_depth_charge_damage(
    scale: &EffectScale,
    effect: f64,
    damage: &crate::guns::data::AmmoDamage,
    distance: f64,
) -> f64 {
    scale.charge(effect.max(0.0)) * depth_charge_fall(damage, distance)
}

/// Share of the class's `MaxDepth` (*data*) at which the sea starts to hurt a healthy hull.
/// The observer, 2026-12-12 (stock Type VIIC, `MaxDepth` 300 m: no pressure damage until
/// about 240 m).
pub const CRUSH_ONSET: f64 = 0.8;
/// Share of `MaxDepth` the onset falls with a fully damaged hull structure (linear in the
/// damage). Fitted to the observer, 2026-12-12 (VIIC: at about 80 % hull it starts at about
/// 195 m, at half hull about 125 m; this gives 194 and 125 m).
pub const CRUSH_LOSS: f64 = 0.77;
/// The onset never comes shallower than this share of `MaxDepth`, however damaged the hull
/// (stock VIIC 75 m), so the wear below it no longer lowers the onset further. *Guess*
/// after the observer, 2026-12-13: a boat left with about a fifth of her hull by one close
/// charge may keep sinking slowly at 60 m until the damage-control team catches up (the
/// straight line through the observed points would put the onset at about 55 m and the
/// wear would feed on itself until the hull broke). The observed points (240, 195, 125 m)
/// lie above it.
pub const CRUSH_FLOOR: f64 = 0.25;
/// Hull wear below the onset: share of the hull's hit points per second at an excess of one
/// whole `MaxDepth`, × (excess / `MaxDepth`)^[`CRUSH_EXPONENT`]. With the onset rising as
/// the hull wears down to [`CRUSH_FLOOR`], fitted to the observer, 2026-12-12 (a healthy VIIC
/// holding 300 m lasts 3½–4 min, at 350 m about 2 min; this gives 225 s and 119 s).
pub const CRUSH_WEAR: f64 = 0.0178;
/// Exponent of the excess depth in [`CRUSH_WEAR`] (fitted with it).
pub const CRUSH_EXPONENT: f64 = 1.7;
/// Interval of the crush-depth warning event (s).
pub(super) const CRUSH_WARNING_INTERVAL: f64 = 10.0;
