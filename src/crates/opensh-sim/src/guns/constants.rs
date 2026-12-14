//! Gun tuning constants and small pure aiming helpers (part of [`super`]; numbers and
//! sources: `documentation/simulation/guns.md`).

use super::*;

/// A volley is never more than this many rounds, however many the ready-use load holds; a
/// long flak magazine fires in bursts of it with the crew's pause between (the observer,
/// 2026-12-13: "about 10 shots").
pub const VOLLEY_MAX: u32 = 10;

/// A mount at or below this health is badly damaged: it fires what is in its ready-use
/// load and falls silent, reloading no more (the observer, 2026-12-13; the threshold is the
/// equipment's "not working" level, `damage`'s 30 %).
pub const MOUNT_DISABLED: f64 = 0.3;

/// Chance that a shell striking a ship's hull hits one of its gun mounts (*guess*: the
/// mounts are a small share of the hull's side).
pub const MOUNT_HIT_CHANCE: f64 = 0.15;

/// Charge (damage-model units) that wrecks a ship's gun mount (*guess*: about two 4-inch
/// HE hits, the hull's `REFERENCE_CHARGE` 2000 being one torpedo).
pub const MOUNT_HIT_POINTS: f64 = 500.0;

/// The health of a unit's mount 0..1: a boat's deck gun or flak takes the lowest health of
/// its station's equipment (`damage` items located at the deck gun or the flak), other
/// units the mount's own ([`Mount::health`]).
pub fn mount_health(state: &SimState, id: UnitId, mi: usize) -> f64 {
    let Some(m) = state.guns.mounts(id).get(mi) else {
        return 1.0;
    };
    if state.units[id.index()].kind != UnitKind::Submarine {
        return m.health;
    }
    let c = m.station.compartment();
    state
        .damage
        .equipment(id)
        .iter()
        .filter(|e| e.location == c)
        .map(|e| state.damage.equipment_health(id, e.slot))
        .fold(1.0, f64::min)
}

/// Time for the deck-gun crew to secure the gun and get below before a dive (s;
/// *guess*: historical crash dives took 25–40 s, longer with men on deck).
pub const DECK_CLEAR: f64 = 15.0;
/// Time for the flak crews (s). *Guess.*
pub const FLAK_CLEAR: f64 = 8.0;
/// Both stations manned (s). *Guess.*
pub const BOTH_CLEAR: f64 = 20.0;
/// Rough-sea limit for manning the guns when the boat's storm limit or the wind is not
/// known ([`guns_too_rough`]): at or above this WMO sea state (the crew rule's
/// `crew::model::ROUGH_SEA_STATE`; manual: guns only in good weather).
pub const GUN_SEA_LIMIT: f64 = crate::crew::model::ROUGH_SEA_STATE;
/// Range at which a boat's deck gun opens fire at will (m). *Guess* (historical gun
/// actions were fought at 1–5 km).
pub const DECK_OPEN_FIRE: f64 = 5000.0;
/// Range at which the player's flak opens fire on aircraft at will (m). *Guess* (20 mm
/// effective about 2 km). AI ships' flak opens fire at `[AI AA guns] Max fire range`
/// instead (the observer, 2026-12-13, `notes/observed/combat/flak.md`).
pub const FLAK_OPEN_FIRE: f64 = 2500.0;
/// Laying time on a new target, on top of training the mount (s). *Guess.*
pub const LAY_TIME: f64 = 5.0;
/// First-round range error as a share of the range (σ; the range estimated by eye or
/// rangefinder), halved by each round's fall of shot. *Guess.*
pub const RANGE_ESTIMATE_ERROR: f64 = 0.05;
/// Height above the waterline aimed at (m; gunners aimed at the waterline). *Guess.*
pub const AIM_HEIGHT: f64 = 0.5;
/// Error in elevation of an AI gun's laying (σ, radians, × the crew factor
/// [`skill_error_factor`]): the vertical spread at the target is this × the range (about
/// 1.4 m at 900 m). *Guess* (a layer's error of about a mil); the range error alone gives
/// almost none on a flat trajectory.
pub const AI_ELEVATION_ERROR: f64 = 0.0015;
/// AI gunners find the range on a new target by the fall of shot: the first volley's
/// bearing and elevation errors ([`AI_ELEVATION_ERROR`], the data's `Max error angle`) are
/// this many times the settled ones, falling linearly to them over
/// [`AI_RANGING_VOLLEYS`] volleys ([`ranging_factor`]). *Guess*, fitted to the observation
/// (an agent playing the original stock game; `notes/observed/crew/repair.md`) of a stock
/// merchant shelling a surfaced boat at 900 m: the first damage only after 3–6 minutes,
/// then bursts every minute or two. Counted in volleys, so a gun that fires faster (the
/// data's round time and `Max fire wait`) finds the range sooner. Surface guns only: light
/// flak walks its tracer onto the target within a burst (*our choice*).
pub const AI_RANGING_START: f64 = 10.0;
/// Volleys at one target after which an AI gun's errors are settled ([`AI_RANGING_START`]).
/// *Guess* (about 3½ minutes of the stock 4.7-inch merchant gun).
pub const AI_RANGING_VOLLEYS: u32 = 40;

/// The factor on an AI gun's bearing and elevation errors after `volleys` volleys at its
/// current target: [`AI_RANGING_START`] at the first, falling linearly to 1 at
/// [`AI_RANGING_VOLLEYS`].
pub fn ranging_factor(volleys: u32) -> f64 {
    let left = 1.0 - f64::from(volleys) / f64::from(AI_RANGING_VOLLEYS.max(1));
    1.0 + (AI_RANGING_START - 1.0) * left.max(0.0)
}

/// The skill of the default `CrewRating` 3 ([`crate::asw::Skill::from_rating`]): the crew the fitted
/// [`AI_ELEVATION_ERROR`] is for (the rating scales it in proportion to
/// [`skill_error_factor`]: green 4 ×, elite none).
pub const DEFAULT_SKILL: f64 = 0.8;
/// Hits down to this depth below the waterline count (m): the low end of the spread
/// strikes at or just below the waterline, a round falling well short splashes (the
/// observer, 2026-12-13). *Guess* (was 1 m, unsupported).
pub const UNDERWATER_HIT: f64 = 0.2;
/// Height of a boat's casing above the waterline (m; *historical*: VIIC deck 1.3 m).
pub const BOAT_DECK: f64 = 1.3;
/// Half length of the tower seen from the side (m). *Guess.*
pub const TOWER_HALF: f64 = 4.0;
/// Half the tower's width seen from ahead (m). *Guess.*
pub const TOWER_BEAM_HALF: f64 = 1.0;

/// Where a gunner lays on a surfaced boat for one volley (the observer, 2026-12-13): a
/// random point on the part of her above the water, the conning tower with its platforms
/// (2 × [`TOWER_HALF`] long, from the casing at [`BOAT_DECK`] to `tower_height`) or the
/// deck casing and the strip of upper hull (her `length`, from the waterline to the
/// casing), each by its area seen from the side. `u`, `v`, `w` uniform in 0..1. Returns
/// the point's place along the hull (m forward of midships) and its height above the
/// waterline (m).
pub fn silhouette_aim(length: f64, tower_height: f64, u: f64, v: f64, w: f64) -> (f64, f64) {
    let rise = (tower_height - BOAT_DECK).max(0.0);
    let hull = length * BOAT_DECK;
    let tower = 2.0 * TOWER_HALF * rise;
    if u * (hull + tower) < tower {
        ((2.0 * v - 1.0) * TOWER_HALF, BOAT_DECK + w * rise)
    } else {
        ((2.0 * v - 1.0) * 0.5 * length, w * BOAT_DECK)
    }
}

/// Half the span across the line of fire that the tower covers (m); `k` is the boat's
/// heading vector dotted with the unit vector across the line of fire (1 broadside, 0
/// bow-on).
pub fn tower_half_span(k: f64) -> f64 {
    TOWER_HALF * k.abs() + TOWER_BEAM_HALF
}
/// Visible share of a ship's highest point that shells can hit (as `sensors`' silhouette).
pub const SHIP_TARGET_HEIGHT: f64 = 0.4;
/// The engagement ranges of the stock manual's officer orders (m): deck gun short / medium /
/// long (`notes/manual/officer-orders.md`).
pub const DECK_ENGAGE_RANGES: [f64; 3] = [1000.0, 3000.0, 8000.0];
/// The same for the flak: short / medium / long (m; the manual).
pub const FLAK_ENGAGE_RANGES: [f64; 3] = [500.0, 1000.0, 2000.0];
/// The command-deck aim point as a share of a ship's hull height. *Guess*: it must stay
/// below the share shells can hit ([`SHIP_TARGET_HEIGHT`], 0.4) so the round can still
/// strike the hull.
pub const COMMAND_DECK_AIM: f64 = 0.3;
/// Factor on [`MOUNT_HIT_CHANCE`] for a deck gun ordered to aim for the weapons. *Guess.*
pub const WEAPONS_AIM_MOUNT_FACTOR: f64 = 3.0;

/// Height above the waterline a player's deck-gun round is laid at on a ship of `hull_height`
/// (m) for the station's aim point (*our choice*).
pub fn aim_height(aim: AimPoint, hull_height: f64) -> f64 {
    match aim {
        AimPoint::Hull | AimPoint::Weapons => AIM_HEIGHT,
        AimPoint::Waterline => 0.0,
        AimPoint::CommandDeck => COMMAND_DECK_AIM * hull_height,
    }
}

/// Muzzle height of a boat's or ship's gun above the sea (m). *Guess.*
pub const MUZZLE_HEIGHT: f64 = 3.0;
/// Hole diameter as a share of the round's `MinRadius` ×2 (the full-effect radius; reading
/// *guess*), for rounds whose gun names no calibre.
pub const HOLE_DIAMETER_SHARE: f64 = 0.5;
/// Hole of a solid (AP) round, in calibres: it punches through about its own bore.
/// *Guess* (history: a 20 mm round holes about 0.0003 m² of plating).
pub const SOLID_HOLE_CALIBRES: f64 = 1.0;
/// Hole of a bursting round (HE, AA, star) in plating, in calibres. *Guess* (a burst
/// tears plating a few calibres wide).
pub const BURST_HOLE_CALIBRES: f64 = 3.0;

/// Diameter (m) of the hole a round makes: from the gun's calibre (*data*: the library
/// name) × [`SOLID_HOLE_CALIBRES`] for AP, × [`BURST_HOLE_CALIBRES`] otherwise; without a
/// calibre [`HOLE_DIAMETER_SHARE`] × 2 `MinRadius`. 8.8 cm AP 0.006 m², HE 0.055 m²;
/// 20 mm AP 0.0003 m²; 5-inch AP 0.013 m².
pub fn hole_diameter(calibre: Option<f64>, ammo: AmmoKind, damage: &AmmoDamage) -> f64 {
    match calibre {
        Some(c) if ammo == AmmoKind::ArmourPiercing => SOLID_HOLE_CALIBRES * c,
        Some(c) => BURST_HOLE_CALIBRES * c,
        None => HOLE_DIAMETER_SHARE * 2.0 * damage.min_radius,
    }
}
/// Dispersion of aircraft guns against surface targets as a multiple of a steady mount's.
/// *Guess* (a few per cent of strafing rounds hit a boat).
pub const AIRCRAFT_GUN_SPREAD: f64 = 10.0;
/// Chance per hit on a surfaced boat's tower to wound a man on deck (bridge, guns) at the
/// reference effect 5 (20 mm), scaled with the effect up to [`WOUND_CHANCE_MAX`]. *Guess.*
pub const WOUND_CHANCE: f64 = 0.15;
/// Largest chance of a wound per tower hit. *Guess* (most splinters miss the few men on
/// the bridge).
pub const WOUND_CHANCE_MAX: f64 = 0.5;
/// Hit points a wound costs. *Guess.*
pub const WOUND_DAMAGE: f64 = 40.0;
